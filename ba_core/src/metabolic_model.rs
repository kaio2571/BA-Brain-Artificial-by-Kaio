// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Conservative self-model and advisory metabolic budget for Brain Artificial (BA).
//!
//! This module derives a bounded view from typed telemetry. It never probes hardware,
//! schedules work, enforces quotas, or treats missing observations as zero. System-scope
//! CPU and memory observations are not attributed to the BA process.

use std::collections::BTreeSet;

use crate::body_survey::BodySnapshot;
use crate::hardware_telemetry::{
    MetricKind, MetricObservation, MetricScope, ObservationStatus, SampleTime, TelemetryBatch,
    TelemetryError,
};
use crate::temporal_regulation::{ClockDomain, TemporalError, TemporalSequenceGuard};

#[derive(Clone, Debug, PartialEq)]
pub enum SelfModelError {
    InvalidTelemetry(TelemetryError),
    InvalidPolicy(&'static str),
    MemoryUsageExceedsCapacity,
    InvalidMemoryQuantity,
    Temporal(TemporalError),
    EmptyComposition,
    DuplicateProvider(String),
    SourceProviderMismatch {
        snapshot_provider: String,
        observation_provider: String,
    },
    DuplicateObservation {
        metric: MetricKind,
        scope: MetricScope,
        device_id: Option<String>,
    },
}

/// A validated, provenance-preserving snapshot of the observable host state.
#[derive(Clone, Debug, PartialEq)]
pub struct SelfModelSnapshot {
    pub provider_id: String,
    pub captured_at_clock_domain: String,
    pub captured_at_monotonic_ticks: u128,
    observations: Vec<MetricObservation<f64>>,
}

impl SelfModelSnapshot {
    /// Build a self-model only from a valid telemetry batch.
    ///
    /// Unsupported, denied, stale and unavailable values remain explicit observations.
    pub fn from_telemetry(batch: &TelemetryBatch) -> Result<Self, SelfModelError> {
        batch.validate().map_err(SelfModelError::InvalidTelemetry)?;
        Ok(Self {
            provider_id: batch.provider_id.clone(),
            captured_at_clock_domain: batch.captured_at.clock_domain.clone(),
            captured_at_monotonic_ticks: batch.captured_at.monotonic_ticks,
            observations: batch.observations.clone(),
        })
    }

    pub fn observations(&self) -> &[MetricObservation<f64>] {
        &self.observations
    }

    pub fn find(
        &self,
        metric: MetricKind,
        scope: MetricScope,
        device_id: Option<&str>,
    ) -> Option<&MetricObservation<f64>> {
        self.observations.iter().find(|observation| {
            observation.metric == metric
                && observation.scope == scope
                && observation.device_id.as_deref() == device_id
        })
    }

    /// Derive an advisory budget for optional evolutionary experiments.
    ///
    /// The CPU value is a fraction of total system CPU capacity, not a process quota.
    /// The memory value is a byte ceiling derived from one matching memory domain.
    /// Neither value is enforced by this module.
    pub fn advisory_evolution_budget(
        &self,
        policy: &MetabolicBudgetPolicy,
    ) -> Result<MetabolicBudget, SelfModelError> {
        policy.validate()?;

        let cpu = self.find(MetricKind::CpuUtilization, MetricScope::System, None);
        let (cpu_fraction, cpu_evidence) =
            match cpu.and_then(|item| usable_value(item, policy.minimum_estimate_confidence)) {
                Some((utilization, evidence)) if (0.0..=1.0).contains(&utilization) => {
                    let headroom = (1.0 - utilization - policy.cpu_reserve_fraction).max(0.0);
                    (
                        Some(headroom.min(policy.max_evolution_cpu_fraction)),
                        Some(evidence),
                    )
                }
                _ => (None, None),
            };

        let memory_used = self.observations.iter().find(|item| {
            item.metric == MetricKind::MemoryUsed
                && item.scope == MetricScope::MemoryDomain
                && item.device_id.is_some()
        });
        let memory_budget = if let Some(used_observation) = memory_used {
            let device_id = used_observation.device_id.as_deref();
            let capacity_observation = self.find(
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                device_id,
            );
            match (
                usable_value(used_observation, policy.minimum_estimate_confidence),
                capacity_observation
                    .and_then(|item| usable_value(item, policy.minimum_estimate_confidence)),
            ) {
                (Some((used, used_evidence)), Some((capacity, capacity_evidence))) => {
                    if !used.is_finite() || !capacity.is_finite() || used < 0.0 || capacity < 0.0 {
                        return Err(SelfModelError::InvalidMemoryQuantity);
                    }
                    if used > capacity {
                        return Err(SelfModelError::MemoryUsageExceedsCapacity);
                    }
                    let available = capacity - used;
                    let after_reserve = (available - policy.memory_reserve_bytes as f64).max(0.0);
                    let bounded = after_reserve.min(policy.max_evolution_memory_bytes as f64);
                    let bytes = bounded.floor();
                    if bytes > u64::MAX as f64 {
                        return Err(SelfModelError::InvalidMemoryQuantity);
                    }
                    Some((
                        bytes as u64,
                        combine_evidence(used_evidence, capacity_evidence),
                    ))
                }
                _ => None,
            }
        } else {
            None
        };

        Ok(MetabolicBudget {
            cpu_fraction_of_system: cpu_fraction,
            memory_bytes: memory_budget.map(|(bytes, _)| bytes),
            cpu_evidence,
            memory_evidence: memory_budget.map(|(_, evidence)| evidence),
            enforcement: BudgetEnforcement::AdvisoryOnly,
        })
    }
}

/// A collection of provider snapshots that preserves each source's independent provenance.
///
/// Composition does not align monotonic timestamps across clock domains and does not
/// synthesize aggregate values. Duplicate provider identities or duplicate
/// (metric, scope, device) observations are rejected instead of silently choosing one.
#[derive(Clone, Debug, PartialEq)]
pub struct SelfModelComposition {
    sources: Vec<SelfModelSnapshot>,
}

impl SelfModelComposition {
    /// Compose validated provider snapshots without collapsing their clock domains.
    pub fn from_snapshots(
        snapshots: impl IntoIterator<Item = SelfModelSnapshot>,
    ) -> Result<Self, SelfModelError> {
        let mut sources = snapshots.into_iter().collect::<Vec<_>>();
        if sources.is_empty() {
            return Err(SelfModelError::EmptyComposition);
        }

        let mut providers = BTreeSet::new();
        let mut observation_keys = BTreeSet::new();
        for source in &sources {
            if !providers.insert(source.provider_id.clone()) {
                return Err(SelfModelError::DuplicateProvider(
                    source.provider_id.clone(),
                ));
            }
            for observation in source.observations() {
                if observation.provider_id != source.provider_id {
                    return Err(SelfModelError::SourceProviderMismatch {
                        snapshot_provider: source.provider_id.clone(),
                        observation_provider: observation.provider_id.clone(),
                    });
                }
                let key = (
                    observation.metric,
                    observation.scope,
                    observation.device_id.clone(),
                );
                if !observation_keys.insert(key.clone()) {
                    return Err(SelfModelError::DuplicateObservation {
                        metric: key.0,
                        scope: key.1,
                        device_id: key.2,
                    });
                }
            }
        }

        // Stable ordering makes composed views deterministic regardless of provider
        // collection order. Each source retains its own capture time and clock domain.
        sources.sort_by(|left, right| left.provider_id.cmp(&right.provider_id));
        Ok(Self { sources })
    }

    /// Compose the successful provider batches from a BodySurvey result.
    ///
    /// This is deliberately a lossless bridge, not a fusion step:
    /// - each validated provider batch keeps its own capture and observation clocks;
    /// - the survey-level `collected_at` marker is not substituted for provider time;
    /// - provider status/error reports remain on the borrowed `BodySnapshot` and must
    ///   be inspected separately by callers that need a complete sensor-coverage view;
    /// - independent provider clock domains are not compared or sequence-qualified here.
    ///
    /// If no provider produced a valid batch, `EmptyComposition` is returned. Conflicting
    /// observations remain errors rather than being silently selected or averaged.
    pub fn from_body_snapshot(snapshot: &BodySnapshot) -> Result<Self, SelfModelError> {
        Self::from_batches(&snapshot.batches)
    }

    /// Validate each batch independently before composing its provider snapshot.
    pub fn from_batches(batches: &[TelemetryBatch]) -> Result<Self, SelfModelError> {
        let snapshots = batches
            .iter()
            .map(SelfModelSnapshot::from_telemetry)
            .collect::<Result<Vec<_>, _>>()?;
        Self::from_snapshots(snapshots)
    }

    /// Compose provider batches only after every timestamped stream passes replay checks.
    ///
    /// Composition validation happens before the caller's guard is committed. The
    /// guard update is itself transactional across all batches, so malformed
    /// composition, missing sequence, replay, regression or domain mismatch leaves
    /// both the returned composition and the caller's temporal state unchanged.
    pub fn from_batches_with_sequence(
        batches: &[TelemetryBatch],
        expected_domain: &ClockDomain,
        sequence_guard: &mut TemporalSequenceGuard,
    ) -> Result<Self, SelfModelError> {
        let composition = Self::from_batches(batches)?;
        let mut candidate_guard = sequence_guard.clone();
        candidate_guard
            .observe_batches(batches, expected_domain)
            .map_err(SelfModelError::Temporal)?;
        *sequence_guard = candidate_guard;
        Ok(composition)
    }

    /// Original provider snapshots, each with its own capture clock and timestamp.
    pub fn sources(&self) -> &[SelfModelSnapshot] {
        &self.sources
    }

    /// All observations in stable provider order; no values are aggregated.
    pub fn observations(&self) -> impl Iterator<Item = &MetricObservation<f64>> {
        self.sources
            .iter()
            .flat_map(|source| source.observations().iter())
    }

    /// Find one observation by its complete semantic identity.
    ///
    /// Composition rejects duplicate identities, so a successful lookup is unambiguous.
    pub fn find(
        &self,
        metric: MetricKind,
        scope: MetricScope,
        device_id: Option<&str>,
    ) -> Option<&MetricObservation<f64>> {
        self.observations().find(|observation| {
            observation.metric == metric
                && observation.scope == scope
                && observation.device_id.as_deref() == device_id
        })
    }
}

/// Why one observation could not contribute to a freshness-qualified budget.
#[derive(Clone, Debug, PartialEq)]
pub enum TemporalBudgetInputFailure {
    MissingObservation,
    MissingTemporalEvidence,
    AmbiguousTemporalEvidence,
    EvidenceObservationMismatch,
    ObservationStatusNotUsable(ObservationStatus),
    TemporalNotFresh(crate::temporal_regulation::TemporalAssessment),
    SequenceNotQualified(crate::temporal_evidence::TemporalSequenceAssessment),
    MissingValue,
    NonFiniteValue,
    MissingEstimateConfidence,
    ZeroEstimateConfidence,
    EstimateConfidenceBelowMinimum { confidence: f32, minimum: f32 },
    InvalidCpuFraction,
}

/// A value contributes only when its original observation and temporal evidence match.
#[derive(Clone, Debug, PartialEq)]
pub enum TemporalBudgetInputAvailability {
    Qualified { quality: EvidenceQuality },
    Rejected { reason: TemporalBudgetInputFailure },
}

/// Auditable assessment for one requested metabolic input.
///
/// The numeric observation is not duplicated here; the exact source observation remains
/// in SelfModelComposition. The temporal and sequence decisions are copied as evidence.
#[derive(Clone, Debug, PartialEq)]
pub struct TemporalBudgetInputAssessment {
    pub provider_id: Option<String>,
    pub metric: MetricKind,
    pub scope: MetricScope,
    pub device_id: Option<String>,
    pub sampled_at: Option<SampleTime>,
    pub temporal_assessment: Option<crate::temporal_regulation::TemporalAssessment>,
    pub sequence_assessment: Option<crate::temporal_evidence::TemporalSequenceAssessment>,
    pub availability: TemporalBudgetInputAvailability,
}

/// Additional numeric checks for a same-device memory pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalMemoryPairFailure {
    IncomparableClockDomains,
    InvalidQuantity,
    UsageExceedsCapacity,
}

/// Freshness-qualified budget for one explicit memory device/domain.
#[derive(Clone, Debug, PartialEq)]
pub struct TemporalMemoryDomainBudget {
    pub device_id: String,
    pub used_input: TemporalBudgetInputAssessment,
    pub capacity_input: TemporalBudgetInputAssessment,
    pub memory_bytes: Option<u64>,
    pub memory_evidence: Option<EvidenceQuality>,
    /// Absolute distance between the two sample ticks, only when their clock domains match.
    pub sample_skew_ns: Option<u128>,
    pub pair_failure: Option<TemporalMemoryPairFailure>,
}

/// A single aggregate memory value is exposed only when exactly one domain qualifies.
///
/// Multiple qualified domains remain separate because their capacities are not assumed
/// to be additive or semantically interchangeable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TemporalMemoryAggregation {
    NoQualifiedDomain,
    UniqueQualifiedDomain { device_id: String },
    MultipleQualifiedDomains { device_ids: Vec<String> },
}

/// Read-only result of consuming Self-Model values with provider-specific temporal evidence.
///
/// CPU and memory remain independently available. The budget memory value is populated
/// only when exactly one memory domain has a fully qualified same-device pair. Provider
/// failure reports are retained, and enforcement remains AdvisoryOnly.
#[derive(Clone, Debug, PartialEq)]
pub struct TemporalQualifiedMetabolicBudget {
    pub budget: MetabolicBudget,
    pub cpu_input: TemporalBudgetInputAssessment,
    pub memory_domains: Vec<TemporalMemoryDomainBudget>,
    pub memory_aggregation: TemporalMemoryAggregation,
    pub provider_reports: Vec<crate::body_survey::ProviderReport>,
}

impl SelfModelComposition {
    /// Derive an advisory budget only from observations whose exact temporal evidence
    /// is Fresh and whose provider-owned sequence is Qualified.
    ///
    /// The evidence join uses provider, metric, scope, device and exact sampled_at.
    /// It then verifies the complete observation payload so a changed value/status cannot
    /// reuse a previous temporal qualification. Missing, duplicate or altered evidence
    /// is rejected for that input only; CPU and memory contributions remain independent.
    ///
    /// MemoryUsed is paired only with MemoryCapacity for the same MemoryDomain device.
    /// If more than one memory device qualifies, per-device budgets are returned but no
    /// single aggregate RAM value is fabricated.
    pub fn advisory_evolution_budget_with_temporal_evidence(
        &self,
        evidence: &crate::temporal_evidence::TemporalEvidenceSnapshot,
        policy: &MetabolicBudgetPolicy,
    ) -> Result<TemporalQualifiedMetabolicBudget, SelfModelError> {
        policy.validate()?;

        let cpu_observation = self.find(MetricKind::CpuUtilization, MetricScope::System, None);
        let mut cpu_input = assess_temporal_budget_input(
            cpu_observation,
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
            evidence,
            policy.minimum_estimate_confidence,
        );
        let mut cpu_fraction = None;
        let mut cpu_quality = None;

        if let (Some(observation), TemporalBudgetInputAvailability::Qualified { quality }) =
            (cpu_observation, &cpu_input.availability)
        {
            let utilization = observation.value.expect("qualified input has a value");
            if !(0.0..=1.0).contains(&utilization) {
                cpu_input.availability = TemporalBudgetInputAvailability::Rejected {
                    reason: TemporalBudgetInputFailure::InvalidCpuFraction,
                };
            } else {
                let headroom = (1.0 - utilization - policy.cpu_reserve_fraction).max(0.0);
                cpu_fraction = Some(headroom.min(policy.max_evolution_cpu_fraction));
                cpu_quality = Some(*quality);
            }
        }

        let memory_device_ids = self
            .observations()
            .filter(|observation| {
                matches!(
                    observation.metric,
                    MetricKind::MemoryUsed | MetricKind::MemoryCapacity
                ) && observation.scope == MetricScope::MemoryDomain
            })
            .filter_map(|observation| observation.device_id.clone())
            .collect::<BTreeSet<_>>();

        let mut memory_domains = memory_device_ids
            .into_iter()
            .map(|device_id| {
                let used_observation = self.find(
                    MetricKind::MemoryUsed,
                    MetricScope::MemoryDomain,
                    Some(&device_id),
                );
                let capacity_observation = self.find(
                    MetricKind::MemoryCapacity,
                    MetricScope::MemoryDomain,
                    Some(&device_id),
                );
                let used_input = assess_temporal_budget_input(
                    used_observation,
                    MetricKind::MemoryUsed,
                    MetricScope::MemoryDomain,
                    Some(&device_id),
                    evidence,
                    policy.minimum_estimate_confidence,
                );
                let capacity_input = assess_temporal_budget_input(
                    capacity_observation,
                    MetricKind::MemoryCapacity,
                    MetricScope::MemoryDomain,
                    Some(&device_id),
                    evidence,
                    policy.minimum_estimate_confidence,
                );

                let mut memory_bytes = None;
                let mut memory_evidence = None;
                let mut sample_skew_ns = None;
                let mut pair_failure = None;
                if let (
                    TemporalBudgetInputAvailability::Qualified {
                        quality: used_quality,
                    },
                    TemporalBudgetInputAvailability::Qualified {
                        quality: capacity_quality,
                    },
                ) = (&used_input.availability, &capacity_input.availability)
                {
                    let used_sample = used_observation
                        .and_then(|observation| observation.sampled_at.as_ref())
                        .expect("qualified memory-used input has a timestamp");
                    let capacity_sample = capacity_observation
                        .and_then(|observation| observation.sampled_at.as_ref())
                        .expect("qualified capacity input has a timestamp");

                    if used_sample.clock_domain != capacity_sample.clock_domain {
                        pair_failure = Some(TemporalMemoryPairFailure::IncomparableClockDomains);
                    } else {
                        sample_skew_ns = Some(
                            used_sample
                                .monotonic_ticks
                                .abs_diff(capacity_sample.monotonic_ticks),
                        );
                        let used = used_observation
                            .and_then(|observation| observation.value)
                            .expect("qualified memory-used input has a value");
                        let capacity = capacity_observation
                            .and_then(|observation| observation.value)
                            .expect("qualified capacity input has a value");

                        if !used.is_finite()
                            || !capacity.is_finite()
                            || used < 0.0
                            || capacity < 0.0
                        {
                            pair_failure = Some(TemporalMemoryPairFailure::InvalidQuantity);
                        } else if used > capacity {
                            pair_failure = Some(TemporalMemoryPairFailure::UsageExceedsCapacity);
                        } else {
                            let available = capacity - used;
                            let after_reserve =
                                (available - policy.memory_reserve_bytes as f64).max(0.0);
                            let bounded =
                                after_reserve.min(policy.max_evolution_memory_bytes as f64);
                            let bytes = bounded.floor();
                            if bytes > u64::MAX as f64 {
                                pair_failure = Some(TemporalMemoryPairFailure::InvalidQuantity);
                            } else {
                                memory_bytes = Some(bytes as u64);
                                memory_evidence =
                                    Some(combine_evidence(*used_quality, *capacity_quality));
                            }
                        }
                    }
                }

                TemporalMemoryDomainBudget {
                    device_id,
                    used_input,
                    capacity_input,
                    memory_bytes,
                    memory_evidence,
                    sample_skew_ns,
                    pair_failure,
                }
            })
            .collect::<Vec<_>>();
        memory_domains.sort_by(|left, right| left.device_id.cmp(&right.device_id));

        let qualified_memory_domains = memory_domains
            .iter()
            .filter(|domain| domain.memory_bytes.is_some())
            .map(|domain| domain.device_id.clone())
            .collect::<Vec<_>>();
        let (memory_bytes, memory_evidence, memory_aggregation) =
            match qualified_memory_domains.as_slice() {
                [] => (None, None, TemporalMemoryAggregation::NoQualifiedDomain),
                [device_id] => {
                    let domain = memory_domains
                        .iter()
                        .find(|domain| &domain.device_id == device_id)
                        .expect("qualified domain is present");
                    (
                        domain.memory_bytes,
                        domain.memory_evidence,
                        TemporalMemoryAggregation::UniqueQualifiedDomain {
                            device_id: device_id.clone(),
                        },
                    )
                }
                _ => (
                    None,
                    None,
                    TemporalMemoryAggregation::MultipleQualifiedDomains {
                        device_ids: qualified_memory_domains,
                    },
                ),
            };

        Ok(TemporalQualifiedMetabolicBudget {
            budget: MetabolicBudget {
                cpu_fraction_of_system: cpu_fraction,
                memory_bytes,
                cpu_evidence: cpu_quality,
                memory_evidence,
                enforcement: BudgetEnforcement::AdvisoryOnly,
            },
            cpu_input,
            memory_domains,
            memory_aggregation,
            provider_reports: evidence.provider_reports.clone(),
        })
    }
}

fn assess_temporal_budget_input(
    observation: Option<&MetricObservation<f64>>,
    metric: MetricKind,
    scope: MetricScope,
    device_id: Option<&str>,
    evidence: &crate::temporal_evidence::TemporalEvidenceSnapshot,
    minimum_estimate_confidence: f32,
) -> TemporalBudgetInputAssessment {
    let Some(observation) = observation else {
        return TemporalBudgetInputAssessment {
            provider_id: None,
            metric,
            scope,
            device_id: device_id.map(str::to_owned),
            sampled_at: None,
            temporal_assessment: None,
            sequence_assessment: None,
            availability: TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::MissingObservation,
            },
        };
    };

    let mut matching = evidence
        .observations
        .iter()
        .filter(|candidate| same_temporal_observation_key(observation, &candidate.observation));
    let Some(matched_evidence) = matching.next() else {
        return rejected_temporal_budget_input(
            observation,
            None,
            None,
            TemporalBudgetInputFailure::MissingTemporalEvidence,
        );
    };
    if matching.next().is_some() {
        return rejected_temporal_budget_input(
            observation,
            None,
            None,
            TemporalBudgetInputFailure::AmbiguousTemporalEvidence,
        );
    }
    if matched_evidence.observation != *observation {
        return rejected_temporal_budget_input(
            observation,
            Some(matched_evidence.temporal_assessment),
            Some(matched_evidence.sequence_assessment),
            TemporalBudgetInputFailure::EvidenceObservationMismatch,
        );
    }

    let temporal_assessment = matched_evidence.temporal_assessment;
    let sequence_assessment = matched_evidence.sequence_assessment;
    let failure = if !matches!(
        observation.status,
        ObservationStatus::Measured | ObservationStatus::Estimated
    ) {
        Some(TemporalBudgetInputFailure::ObservationStatusNotUsable(
            observation.status,
        ))
    } else if !matches!(
        temporal_assessment,
        crate::temporal_regulation::TemporalAssessment::Fresh { .. }
    ) {
        Some(TemporalBudgetInputFailure::TemporalNotFresh(
            temporal_assessment,
        ))
    } else if sequence_assessment != crate::temporal_evidence::TemporalSequenceAssessment::Qualified
    {
        Some(TemporalBudgetInputFailure::SequenceNotQualified(
            sequence_assessment,
        ))
    } else if observation.value.is_none() {
        Some(TemporalBudgetInputFailure::MissingValue)
    } else if !observation.value.is_some_and(f64::is_finite) {
        Some(TemporalBudgetInputFailure::NonFiniteValue)
    } else if observation.status == ObservationStatus::Estimated {
        match observation.confidence {
            None => Some(TemporalBudgetInputFailure::MissingEstimateConfidence),
            Some(confidence) if confidence <= 0.0 => {
                Some(TemporalBudgetInputFailure::ZeroEstimateConfidence)
            }
            Some(confidence) if confidence < minimum_estimate_confidence => {
                Some(TemporalBudgetInputFailure::EstimateConfidenceBelowMinimum {
                    confidence,
                    minimum: minimum_estimate_confidence,
                })
            }
            Some(_) => None,
        }
    } else {
        None
    };

    let availability = match failure {
        Some(reason) => TemporalBudgetInputAvailability::Rejected { reason },
        None => {
            let quality = match observation.status {
                ObservationStatus::Measured => EvidenceQuality::Measured,
                ObservationStatus::Estimated => EvidenceQuality::Estimated {
                    confidence: observation
                        .confidence
                        .expect("qualified estimate has confidence"),
                },
                _ => unreachable!("unusable status was rejected above"),
            };
            TemporalBudgetInputAvailability::Qualified { quality }
        }
    };

    TemporalBudgetInputAssessment {
        provider_id: Some(observation.provider_id.clone()),
        metric: observation.metric,
        scope: observation.scope,
        device_id: observation.device_id.clone(),
        sampled_at: observation.sampled_at.clone(),
        temporal_assessment: Some(temporal_assessment),
        sequence_assessment: Some(sequence_assessment),
        availability,
    }
}

fn rejected_temporal_budget_input(
    observation: &MetricObservation<f64>,
    temporal_assessment: Option<crate::temporal_regulation::TemporalAssessment>,
    sequence_assessment: Option<crate::temporal_evidence::TemporalSequenceAssessment>,
    reason: TemporalBudgetInputFailure,
) -> TemporalBudgetInputAssessment {
    TemporalBudgetInputAssessment {
        provider_id: Some(observation.provider_id.clone()),
        metric: observation.metric,
        scope: observation.scope,
        device_id: observation.device_id.clone(),
        sampled_at: observation.sampled_at.clone(),
        temporal_assessment,
        sequence_assessment,
        availability: TemporalBudgetInputAvailability::Rejected { reason },
    }
}

fn same_temporal_observation_key(
    left: &MetricObservation<f64>,
    right: &MetricObservation<f64>,
) -> bool {
    left.provider_id == right.provider_id
        && left.metric == right.metric
        && left.scope == right.scope
        && left.device_id == right.device_id
        && left.sampled_at == right.sampled_at
}

#[cfg(test)]
mod temporal_budget_tests {
    use super::*;
    use crate::hardware_telemetry::{SampleTime, TelemetryBatch};
    use crate::temporal_evidence::{
        TemporalEvidenceSnapshot, TemporalObservationEvidence, TemporalSequenceAssessment,
    };
    use crate::temporal_regulation::TemporalAssessment;
    use std::collections::BTreeMap;

    fn sample(domain: &str, ticks: u128) -> SampleTime {
        SampleTime {
            clock_domain: domain.to_owned(),
            monotonic_ticks: ticks,
            resolution_ns: Some(1),
            sequence: Some(1),
        }
    }

    fn measured(
        provider_id: &str,
        metric: MetricKind,
        scope: MetricScope,
        device_id: Option<&str>,
        value: f64,
        domain: &str,
        ticks: u128,
    ) -> MetricObservation<f64> {
        MetricObservation {
            metric,
            value: Some(value),
            unit: metric.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: provider_id.to_owned(),
            device_id: device_id.map(str::to_owned),
            scope,
            sampled_at: Some(sample(domain, ticks)),
            confidence: None,
            freshness_limit_ms: Some(1_000),
            estimation_method: None,
        }
    }

    fn estimated_memory_used(
        provider_id: &str,
        device_id: &str,
        value: f64,
        confidence: f32,
        domain: &str,
        ticks: u128,
    ) -> MetricObservation<f64> {
        MetricObservation {
            metric: MetricKind::MemoryUsed,
            value: Some(value),
            unit: MetricKind::MemoryUsed.expected_unit(),
            status: ObservationStatus::Estimated,
            provider_id: provider_id.to_owned(),
            device_id: Some(device_id.to_owned()),
            scope: MetricScope::MemoryDomain,
            sampled_at: Some(sample(domain, ticks)),
            confidence: Some(confidence),
            freshness_limit_ms: Some(1_000),
            estimation_method: Some("deterministic-test-estimate".to_owned()),
        }
    }

    fn composition(observations: Vec<MetricObservation<f64>>) -> SelfModelComposition {
        let mut by_provider = BTreeMap::<String, Vec<MetricObservation<f64>>>::new();
        for observation in observations {
            by_provider
                .entry(observation.provider_id.clone())
                .or_default()
                .push(observation);
        }

        let snapshots = by_provider
            .into_iter()
            .map(|(provider_id, observations)| {
                let captured_at = sample(&format!("{provider_id}-capture"), 100);
                let batch = TelemetryBatch {
                    provider_id,
                    captured_at,
                    observations,
                };
                SelfModelSnapshot::from_telemetry(&batch).unwrap()
            })
            .collect::<Vec<_>>();
        SelfModelComposition::from_snapshots(snapshots).unwrap()
    }

    fn all_qualified_evidence(composition: &SelfModelComposition) -> TemporalEvidenceSnapshot {
        let observations = composition
            .sources()
            .iter()
            .flat_map(|source| {
                source
                    .observations()
                    .iter()
                    .map(|observation| TemporalObservationEvidence {
                        batch_captured_at: sample(
                            &source.captured_at_clock_domain,
                            source.captured_at_monotonic_ticks,
                        ),
                        observation: observation.clone(),
                        temporal_assessment: TemporalAssessment::Fresh { age_ns: 10 },
                        sequence_assessment: TemporalSequenceAssessment::Qualified,
                    })
            })
            .collect();
        TemporalEvidenceSnapshot {
            collected_at: sample("survey-marker", 200),
            provider_reports: Vec::new(),
            observations,
        }
    }

    fn policy() -> MetabolicBudgetPolicy {
        MetabolicBudgetPolicy {
            cpu_reserve_fraction: 0.10,
            max_evolution_cpu_fraction: 0.20,
            memory_reserve_bytes: 2 * 1024 * 1024 * 1024,
            max_evolution_memory_bytes: 4 * 1024 * 1024 * 1024,
            minimum_estimate_confidence: 0.70,
        }
    }

    fn complete_composition() -> SelfModelComposition {
        composition(vec![
            measured(
                "cpu-provider",
                MetricKind::CpuUtilization,
                MetricScope::System,
                None,
                0.60,
                "cpu-clock@boot-cpu",
                90,
            ),
            estimated_memory_used(
                "ram-provider",
                "memory:ram",
                6.0 * 1024.0_f64.powi(3),
                0.90,
                "ram-clock@boot-ram",
                91,
            ),
            measured(
                "ram-provider",
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                16.0 * 1024.0_f64.powi(3),
                "ram-clock@boot-ram",
                92,
            ),
        ])
    }

    #[test]
    fn derives_budget_only_from_fresh_and_sequence_qualified_inputs() {
        let composition = complete_composition();
        let evidence = all_qualified_evidence(&composition);
        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();

        assert_eq!(result.budget.cpu_fraction_of_system, Some(0.20));
        assert_eq!(result.budget.memory_bytes, Some(4 * 1024 * 1024 * 1024));
        assert_eq!(result.budget.cpu_evidence, Some(EvidenceQuality::Measured));
        assert_eq!(
            result.budget.memory_evidence,
            Some(EvidenceQuality::Estimated { confidence: 0.90 })
        );
        assert_eq!(
            result.memory_aggregation,
            TemporalMemoryAggregation::UniqueQualifiedDomain {
                device_id: "memory:ram".to_owned()
            }
        );
        assert_eq!(result.budget.enforcement, BudgetEnforcement::AdvisoryOnly);
    }

    #[test]
    fn stale_cpu_does_not_erase_independently_qualified_memory() {
        let composition = complete_composition();
        let mut evidence = all_qualified_evidence(&composition);
        evidence
            .observations
            .iter_mut()
            .find(|item| item.observation.metric == MetricKind::CpuUtilization)
            .unwrap()
            .temporal_assessment = TemporalAssessment::Stale {
            age_ns: 2_000_000_000,
            max_age_ns: 1_000_000_000,
        };

        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();

        assert_eq!(result.budget.cpu_fraction_of_system, None);
        assert_eq!(result.budget.memory_bytes, Some(4 * 1024 * 1024 * 1024));
        assert!(matches!(
            &result.cpu_input.availability,
            TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::TemporalNotFresh(
                    TemporalAssessment::Stale { .. }
                )
            }
        ));
    }

    #[test]
    fn replayed_memory_input_does_not_erase_independently_qualified_cpu() {
        let composition = complete_composition();
        let mut evidence = all_qualified_evidence(&composition);
        evidence
            .observations
            .iter_mut()
            .find(|item| item.observation.metric == MetricKind::MemoryUsed)
            .unwrap()
            .sequence_assessment = TemporalSequenceAssessment::Rejected(
            crate::temporal_regulation::TemporalError::SequenceRegression,
        );

        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();

        assert_eq!(result.budget.cpu_fraction_of_system, Some(0.20));
        assert_eq!(result.budget.memory_bytes, None);
        assert!(matches!(
            &result.memory_domains[0].used_input.availability,
            TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::SequenceNotQualified(
                    TemporalSequenceAssessment::Rejected(
                        crate::temporal_regulation::TemporalError::SequenceRegression
                    )
                )
            }
        ));
    }

    #[test]
    fn missing_or_changed_temporal_evidence_never_reuses_a_nearby_sample() {
        let composition = complete_composition();
        let mut evidence = all_qualified_evidence(&composition);
        let cpu_index = evidence
            .observations
            .iter()
            .position(|item| item.observation.metric == MetricKind::CpuUtilization)
            .unwrap();
        evidence.observations.remove(cpu_index);

        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();
        assert_eq!(result.budget.cpu_fraction_of_system, None);
        assert!(matches!(
            &result.cpu_input.availability,
            TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::MissingTemporalEvidence
            }
        ));
        assert_eq!(result.budget.memory_bytes, Some(4 * 1024 * 1024 * 1024));

        let mut altered = all_qualified_evidence(&composition)
            .observations
            .into_iter()
            .find(|item| item.observation.metric == MetricKind::CpuUtilization)
            .unwrap();
        altered.observation.value = Some(0.75);
        evidence.observations.push(altered);

        let changed = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();
        assert!(matches!(
            &changed.cpu_input.availability,
            TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::EvidenceObservationMismatch
            }
        ));
    }

    #[test]
    fn capacity_only_memory_domain_reports_missing_used_observation() {
        let composition = composition(vec![measured(
            "ram-provider",
            MetricKind::MemoryCapacity,
            MetricScope::MemoryDomain,
            Some("memory:ram"),
            16.0 * 1024.0_f64.powi(3),
            "ram-clock",
            90,
        )]);
        let evidence = all_qualified_evidence(&composition);
        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();

        assert_eq!(result.memory_domains.len(), 1);
        assert_eq!(result.memory_domains[0].device_id, "memory:ram");
        assert_eq!(result.memory_domains[0].memory_bytes, None);
        assert_eq!(
            result.memory_domains[0].used_input.availability,
            TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::MissingObservation
            }
        );
        assert_eq!(
            result.memory_domains[0].capacity_input.availability,
            TemporalBudgetInputAvailability::Qualified {
                quality: EvidenceQuality::Measured
            }
        );
    }

    #[test]
    fn memory_capacity_from_another_device_is_never_borrowed() {
        let composition = composition(vec![
            measured(
                "ram-provider",
                MetricKind::MemoryUsed,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                4.0 * 1024.0_f64.powi(3),
                "ram-clock",
                90,
            ),
            measured(
                "gpu-provider",
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                Some("memory:gpu"),
                8.0 * 1024.0_f64.powi(3),
                "gpu-clock",
                91,
            ),
        ]);
        let evidence = all_qualified_evidence(&composition);
        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();

        assert_eq!(result.budget.memory_bytes, None);
        assert_eq!(result.memory_domains.len(), 2);

        let ram = result
            .memory_domains
            .iter()
            .find(|domain| domain.device_id == "memory:ram")
            .unwrap();
        assert_eq!(ram.memory_bytes, None);
        assert_eq!(
            ram.capacity_input.availability,
            TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::MissingObservation
            }
        );

        let gpu = result
            .memory_domains
            .iter()
            .find(|domain| domain.device_id == "memory:gpu")
            .unwrap();
        assert_eq!(gpu.memory_bytes, None);
        assert_eq!(
            gpu.used_input.availability,
            TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::MissingObservation
            }
        );
    }

    #[test]
    fn memory_pair_from_different_clock_domains_is_not_compared() {
        let composition = composition(vec![
            measured(
                "cpu-provider",
                MetricKind::CpuUtilization,
                MetricScope::System,
                None,
                0.60,
                "cpu-clock",
                90,
            ),
            measured(
                "ram-used-provider",
                MetricKind::MemoryUsed,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                4.0 * 1024.0_f64.powi(3),
                "ram-used-clock@epoch-a",
                90,
            ),
            measured(
                "ram-capacity-provider",
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                16.0 * 1024.0_f64.powi(3),
                "ram-capacity-clock@epoch-b",
                91,
            ),
        ]);
        let evidence = all_qualified_evidence(&composition);
        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();

        assert_eq!(result.budget.cpu_fraction_of_system, Some(0.20));
        assert_eq!(result.budget.memory_bytes, None);
        assert_eq!(result.memory_domains[0].sample_skew_ns, None);
        assert_eq!(
            result.memory_domains[0].pair_failure,
            Some(TemporalMemoryPairFailure::IncomparableClockDomains)
        );
    }

    #[test]
    fn multiple_qualified_memory_domains_are_not_aggregated() {
        let composition = composition(vec![
            measured(
                "ram-provider",
                MetricKind::MemoryUsed,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                4.0 * 1024.0_f64.powi(3),
                "ram-clock",
                90,
            ),
            measured(
                "ram-provider",
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                16.0 * 1024.0_f64.powi(3),
                "ram-clock",
                91,
            ),
            measured(
                "gpu-provider",
                MetricKind::MemoryUsed,
                MetricScope::MemoryDomain,
                Some("memory:gpu"),
                2.0 * 1024.0_f64.powi(3),
                "gpu-clock",
                90,
            ),
            measured(
                "gpu-provider",
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                Some("memory:gpu"),
                8.0 * 1024.0_f64.powi(3),
                "gpu-clock",
                91,
            ),
        ]);
        let evidence = all_qualified_evidence(&composition);
        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();

        assert_eq!(result.memory_domains.len(), 2);
        assert_eq!(result.budget.memory_bytes, None);
        assert_eq!(
            result.memory_aggregation,
            TemporalMemoryAggregation::MultipleQualifiedDomains {
                device_ids: vec!["memory:gpu".to_owned(), "memory:ram".to_owned()]
            }
        );
        assert!(result
            .memory_domains
            .iter()
            .all(|domain| domain.memory_bytes.is_some()));
    }

    #[test]
    fn duplicate_temporal_rows_are_ambiguous_not_first_match_wins() {
        let composition = complete_composition();
        let mut evidence = all_qualified_evidence(&composition);
        let cpu = evidence
            .observations
            .iter()
            .find(|item| item.observation.metric == MetricKind::CpuUtilization)
            .unwrap()
            .clone();
        evidence.observations.push(cpu);

        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();
        assert_eq!(result.budget.cpu_fraction_of_system, None);
        assert!(matches!(
            &result.cpu_input.availability,
            TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::AmbiguousTemporalEvidence
            }
        ));
    }

    #[test]
    fn estimated_inputs_below_policy_confidence_are_rejected() {
        let composition = composition(vec![
            estimated_memory_used(
                "ram-provider",
                "memory:ram",
                4.0 * 1024.0_f64.powi(3),
                0.50,
                "ram-clock",
                90,
            ),
            measured(
                "ram-provider",
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                16.0 * 1024.0_f64.powi(3),
                "ram-clock",
                91,
            ),
        ]);
        let evidence = all_qualified_evidence(&composition);
        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();

        assert_eq!(result.budget.memory_bytes, None);
        assert!(matches!(
            &result.memory_domains[0].used_input.availability,
            TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::EstimateConfidenceBelowMinimum {
                    confidence,
                    minimum
                }
            } if *confidence == 0.50 && *minimum == 0.70
        ));
    }

    #[test]
    fn non_fresh_temporal_outcomes_are_preserved_as_reasons() {
        let composition = complete_composition();
        for assessment in [
            TemporalAssessment::FutureSample { ahead_by_ns: 4 },
            TemporalAssessment::MissingFreshnessPolicy,
            TemporalAssessment::EpochMismatch,
            TemporalAssessment::ClockDomainMismatch,
            TemporalAssessment::UnknownResolution,
        ] {
            let mut evidence = all_qualified_evidence(&composition);
            evidence
                .observations
                .iter_mut()
                .find(|item| item.observation.metric == MetricKind::CpuUtilization)
                .unwrap()
                .temporal_assessment = assessment;

            let result = composition
                .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
                .unwrap();
            assert!(matches!(
                &result.cpu_input.availability,
                TemporalBudgetInputAvailability::Rejected {
                    reason: TemporalBudgetInputFailure::TemporalNotFresh(actual)
                } if *actual == assessment
            ));
        }
    }

    #[test]
    fn invalid_cpu_fraction_is_rejected_without_erasing_memory_budget() {
        let mut composition = composition(vec![
            measured(
                "cpu-provider",
                MetricKind::CpuUtilization,
                MetricScope::System,
                None,
                0.60,
                "cpu-clock",
                90,
            ),
            measured(
                "ram-provider",
                MetricKind::MemoryUsed,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                4.0 * 1024.0_f64.powi(3),
                "ram-clock",
                90,
            ),
            measured(
                "ram-provider",
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                16.0 * 1024.0_f64.powi(3),
                "ram-clock",
                91,
            ),
        ]);
        // The telemetry constructor rejects out-of-range fractions. Corrupt the private
        // fixture after construction to exercise this consumer's defensive range check.
        composition
            .sources
            .iter_mut()
            .find(|source| source.provider_id == "cpu-provider")
            .unwrap()
            .observations[0]
            .value = Some(1.25);
        let evidence = all_qualified_evidence(&composition);
        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy())
            .unwrap();

        assert_eq!(result.budget.cpu_fraction_of_system, None);
        assert_eq!(result.budget.memory_bytes, Some(4 * 1024 * 1024 * 1024));
        assert_eq!(
            result.cpu_input.availability,
            TemporalBudgetInputAvailability::Rejected {
                reason: TemporalBudgetInputFailure::InvalidCpuFraction
            }
        );
    }
}

/// Policy inputs must be explicit; the module does not invent machine-independent limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MetabolicBudgetPolicy {
    /// System CPU capacity reserved for foreground work and operating-system activity.
    pub cpu_reserve_fraction: f64,
    /// Absolute ceiling for optional evolutionary work, as a fraction of total system CPU.
    pub max_evolution_cpu_fraction: f64,
    /// RAM kept unavailable to optional evolutionary experiments.
    pub memory_reserve_bytes: u64,
    /// Absolute RAM ceiling for optional evolutionary experiments.
    pub max_evolution_memory_bytes: u64,
    /// Minimum confidence required before an estimated observation can influence a budget.
    pub minimum_estimate_confidence: f32,
}

impl MetabolicBudgetPolicy {
    pub fn validate(&self) -> Result<(), SelfModelError> {
        if !self.cpu_reserve_fraction.is_finite()
            || !(0.0..=1.0).contains(&self.cpu_reserve_fraction)
        {
            return Err(SelfModelError::InvalidPolicy("cpu_reserve_fraction"));
        }
        if !self.max_evolution_cpu_fraction.is_finite()
            || !(0.0..=1.0).contains(&self.max_evolution_cpu_fraction)
        {
            return Err(SelfModelError::InvalidPolicy("max_evolution_cpu_fraction"));
        }
        if !self.minimum_estimate_confidence.is_finite()
            || !(0.0..=1.0).contains(&self.minimum_estimate_confidence)
        {
            return Err(SelfModelError::InvalidPolicy("minimum_estimate_confidence"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EvidenceQuality {
    Measured,
    Estimated { confidence: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetEnforcement {
    /// A caller may display or further evaluate this recommendation; it is not a quota.
    AdvisoryOnly,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MetabolicBudget {
    /// Fraction of total host CPU capacity; None means CPU headroom is unknown.
    pub cpu_fraction_of_system: Option<f64>,
    /// Maximum optional-experiment RAM in bytes; None means memory headroom is unknown.
    pub memory_bytes: Option<u64>,
    pub cpu_evidence: Option<EvidenceQuality>,
    pub memory_evidence: Option<EvidenceQuality>,
    pub enforcement: BudgetEnforcement,
}

fn usable_value(
    observation: &MetricObservation<f64>,
    minimum_estimate_confidence: f32,
) -> Option<(f64, EvidenceQuality)> {
    let value = observation.value?;
    if !value.is_finite() {
        return None;
    }
    match observation.status {
        ObservationStatus::Measured => Some((value, EvidenceQuality::Measured)),
        ObservationStatus::Estimated => {
            let confidence = observation.confidence?;
            (confidence > 0.0 && confidence >= minimum_estimate_confidence)
                .then_some((value, EvidenceQuality::Estimated { confidence }))
        }
        ObservationStatus::Unsupported
        | ObservationStatus::PermissionDenied
        | ObservationStatus::Faulted
        | ObservationStatus::Stale
        | ObservationStatus::TemporarilyUnavailable
        | ObservationStatus::Unbounded => None,
    }
}

fn combine_evidence(left: EvidenceQuality, right: EvidenceQuality) -> EvidenceQuality {
    match (left, right) {
        (EvidenceQuality::Measured, EvidenceQuality::Measured) => EvidenceQuality::Measured,
        (
            EvidenceQuality::Estimated { confidence: a },
            EvidenceQuality::Estimated { confidence: b },
        ) => EvidenceQuality::Estimated {
            confidence: a.min(b),
        },
        (EvidenceQuality::Estimated { confidence }, EvidenceQuality::Measured)
        | (EvidenceQuality::Measured, EvidenceQuality::Estimated { confidence }) => {
            EvidenceQuality::Estimated { confidence }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware_telemetry::{MetricUnit, SampleTime};

    fn sample_time() -> SampleTime {
        SampleTime {
            clock_domain: "test-monotonic".to_owned(),
            monotonic_ticks: 100,
            resolution_ns: Some(1),
            sequence: None,
        }
    }

    fn observation(
        metric: MetricKind,
        value: Option<f64>,
        status: ObservationStatus,
        scope: MetricScope,
        device_id: Option<&str>,
        confidence: Option<f32>,
        method: Option<&str>,
    ) -> MetricObservation<f64> {
        MetricObservation {
            metric,
            value,
            unit: metric.expected_unit(),
            status,
            provider_id: "test-provider".to_owned(),
            device_id: device_id.map(str::to_owned),
            scope,
            sampled_at: if matches!(
                status,
                ObservationStatus::Measured
                    | ObservationStatus::Estimated
                    | ObservationStatus::Stale
            ) {
                Some(sample_time())
            } else {
                None
            },
            confidence,
            freshness_limit_ms: Some(1_000),
            estimation_method: method.map(str::to_owned),
        }
    }

    fn batch(observations: Vec<MetricObservation<f64>>) -> TelemetryBatch {
        TelemetryBatch {
            provider_id: "test-provider".to_owned(),
            captured_at: sample_time(),
            observations,
        }
    }

    fn source_snapshot(
        provider_id: &str,
        clock_domain: &str,
        observations: Vec<MetricObservation<f64>>,
    ) -> SelfModelSnapshot {
        let mut observations = observations;
        for item in &mut observations {
            item.provider_id = provider_id.to_owned();
            if let Some(sampled_at) = &mut item.sampled_at {
                sampled_at.clock_domain = clock_domain.to_owned();
            }
        }
        let batch = TelemetryBatch {
            provider_id: provider_id.to_owned(),
            captured_at: SampleTime {
                clock_domain: clock_domain.to_owned(),
                monotonic_ticks: 100,
                resolution_ns: Some(1),
                sequence: None,
            },
            observations,
        };
        SelfModelSnapshot::from_telemetry(&batch).unwrap()
    }

    fn policy() -> MetabolicBudgetPolicy {
        MetabolicBudgetPolicy {
            cpu_reserve_fraction: 0.10,
            max_evolution_cpu_fraction: 0.20,
            memory_reserve_bytes: 2 * 1024 * 1024 * 1024,
            max_evolution_memory_bytes: 4 * 1024 * 1024 * 1024,
            minimum_estimate_confidence: 0.70,
        }
    }

    #[test]
    fn derives_bounded_cpu_and_memory_budget_from_qualified_evidence() {
        let snapshot = SelfModelSnapshot::from_telemetry(&batch(vec![
            observation(
                MetricKind::CpuUtilization,
                Some(0.60),
                ObservationStatus::Measured,
                MetricScope::System,
                None,
                None,
                None,
            ),
            observation(
                MetricKind::MemoryUsed,
                Some(6.0 * 1024.0_f64.powi(3)),
                ObservationStatus::Estimated,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                Some(0.90),
                Some("test-estimate"),
            ),
            observation(
                MetricKind::MemoryCapacity,
                Some(16.0 * 1024.0_f64.powi(3)),
                ObservationStatus::Measured,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                None,
                None,
            ),
        ]))
        .unwrap();

        let budget = snapshot.advisory_evolution_budget(&policy()).unwrap();
        assert_eq!(budget.cpu_fraction_of_system, Some(0.20));
        assert_eq!(budget.memory_bytes, Some(4 * 1024 * 1024 * 1024));
        assert_eq!(budget.cpu_evidence, Some(EvidenceQuality::Measured));
        assert_eq!(
            budget.memory_evidence,
            Some(EvidenceQuality::Estimated { confidence: 0.90 })
        );
        assert_eq!(budget.enforcement, BudgetEnforcement::AdvisoryOnly);
    }

    #[test]
    fn missing_or_low_confidence_memory_is_unknown_not_zero() {
        let snapshot = SelfModelSnapshot::from_telemetry(&batch(vec![
            observation(
                MetricKind::MemoryUsed,
                Some(8.0),
                ObservationStatus::Estimated,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                Some(0.0),
                Some("uncalibrated"),
            ),
            observation(
                MetricKind::MemoryCapacity,
                Some(16.0),
                ObservationStatus::Measured,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                None,
                None,
            ),
        ]))
        .unwrap();

        let budget = snapshot.advisory_evolution_budget(&policy()).unwrap();
        assert_eq!(budget.memory_bytes, None);
        assert_eq!(budget.memory_evidence, None);
    }

    #[test]
    fn zero_confidence_estimate_is_never_eligible() {
        let snapshot = SelfModelSnapshot::from_telemetry(&batch(vec![
            observation(
                MetricKind::MemoryUsed,
                Some(8.0),
                ObservationStatus::Estimated,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                Some(0.0),
                Some("uncalibrated"),
            ),
            observation(
                MetricKind::MemoryCapacity,
                Some(16.0),
                ObservationStatus::Measured,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                None,
                None,
            ),
        ]))
        .unwrap();
        let mut permissive = policy();
        permissive.minimum_estimate_confidence = 0.0;

        let budget = snapshot.advisory_evolution_budget(&permissive).unwrap();
        assert_eq!(budget.memory_bytes, None);
        assert_eq!(budget.memory_evidence, None);
    }

    #[test]
    fn unavailable_cpu_is_unknown_not_idle() {
        let snapshot = SelfModelSnapshot::from_telemetry(&batch(vec![observation(
            MetricKind::CpuUtilization,
            None,
            ObservationStatus::TemporarilyUnavailable,
            MetricScope::System,
            None,
            None,
            None,
        )]))
        .unwrap();

        let budget = snapshot.advisory_evolution_budget(&policy()).unwrap();
        assert_eq!(budget.cpu_fraction_of_system, None);
    }

    #[test]
    fn stale_cpu_observation_cannot_create_headroom() {
        let snapshot = SelfModelSnapshot::from_telemetry(&batch(vec![observation(
            MetricKind::CpuUtilization,
            Some(0.0),
            ObservationStatus::Stale,
            MetricScope::System,
            None,
            None,
            None,
        )]))
        .unwrap();

        let budget = snapshot.advisory_evolution_budget(&policy()).unwrap();
        assert_eq!(budget.cpu_fraction_of_system, None);
    }

    #[test]
    fn memory_observations_must_match_the_same_domain() {
        let snapshot = SelfModelSnapshot::from_telemetry(&batch(vec![
            observation(
                MetricKind::MemoryUsed,
                Some(4.0),
                ObservationStatus::Measured,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                None,
                None,
            ),
            observation(
                MetricKind::MemoryCapacity,
                Some(16.0),
                ObservationStatus::Measured,
                MetricScope::MemoryDomain,
                Some("memory:gpu"),
                None,
                None,
            ),
        ]))
        .unwrap();

        let budget = snapshot.advisory_evolution_budget(&policy()).unwrap();
        assert_eq!(budget.memory_bytes, None);
    }

    #[test]
    fn rejects_memory_usage_above_capacity() {
        let snapshot = SelfModelSnapshot::from_telemetry(&batch(vec![
            observation(
                MetricKind::MemoryUsed,
                Some(17.0),
                ObservationStatus::Measured,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                None,
                None,
            ),
            observation(
                MetricKind::MemoryCapacity,
                Some(16.0),
                ObservationStatus::Measured,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                None,
                None,
            ),
        ]))
        .unwrap();

        assert_eq!(
            snapshot.advisory_evolution_budget(&policy()),
            Err(SelfModelError::MemoryUsageExceedsCapacity)
        );
    }

    #[test]
    fn rejects_invalid_policy_values() {
        let snapshot = SelfModelSnapshot::from_telemetry(&batch(vec![observation(
            MetricKind::CpuUtilization,
            Some(0.5),
            ObservationStatus::Measured,
            MetricScope::System,
            None,
            None,
            None,
        )]))
        .unwrap();
        let mut invalid = policy();
        invalid.cpu_reserve_fraction = f64::NAN;
        assert_eq!(
            snapshot.advisory_evolution_budget(&invalid),
            Err(SelfModelError::InvalidPolicy("cpu_reserve_fraction"))
        );
        invalid = policy();
        invalid.minimum_estimate_confidence = 1.5;
        assert_eq!(
            snapshot.advisory_evolution_budget(&invalid),
            Err(SelfModelError::InvalidPolicy("minimum_estimate_confidence"))
        );
    }

    #[test]
    fn preserves_other_environmental_observations_without_inventing_aggregation() {
        let snapshot = SelfModelSnapshot::from_telemetry(&batch(vec![observation(
            MetricKind::DeviceTemperature,
            Some(57.0),
            ObservationStatus::Measured,
            MetricScope::Device,
            Some("hwmon:cpu"),
            None,
            None,
        )]))
        .unwrap();
        assert_eq!(snapshot.observations().len(), 1);
        assert_eq!(
            snapshot
                .find(
                    MetricKind::DeviceTemperature,
                    MetricScope::Device,
                    Some("hwmon:cpu")
                )
                .and_then(|item| item.value),
            Some(57.0)
        );
    }

    #[test]
    fn metric_units_are_taken_from_the_canonical_telemetry_contract() {
        let item = observation(
            MetricKind::CpuUtilization,
            Some(0.5),
            ObservationStatus::Measured,
            MetricScope::System,
            None,
            None,
            None,
        );
        assert_eq!(item.unit, MetricUnit::Fraction);
    }

    #[test]
    fn composition_preserves_each_provider_clock_and_provenance() {
        let procfs = source_snapshot(
            "linux-procfs-v1",
            "procfs-monotonic",
            vec![observation(
                MetricKind::CpuUtilization,
                Some(0.25),
                ObservationStatus::Measured,
                MetricScope::System,
                None,
                None,
                None,
            )],
        );
        let cgroup = source_snapshot(
            "linux-process-cgroup-memory-v1",
            "cgroup-monotonic",
            vec![observation(
                MetricKind::CgroupMemoryCurrent,
                Some(1024.0),
                ObservationStatus::Measured,
                MetricScope::Cgroup,
                Some("cgroup:self"),
                None,
                None,
            )],
        );

        let composition = SelfModelComposition::from_snapshots([procfs, cgroup]).unwrap();
        assert_eq!(composition.sources().len(), 2);
        assert_eq!(composition.observations().count(), 2);
        let proc_observation = composition
            .find(MetricKind::CpuUtilization, MetricScope::System, None)
            .unwrap();
        let cgroup_observation = composition
            .find(
                MetricKind::CgroupMemoryCurrent,
                MetricScope::Cgroup,
                Some("cgroup:self"),
            )
            .unwrap();
        assert_eq!(proc_observation.provider_id, "linux-procfs-v1");
        assert_eq!(
            proc_observation.sampled_at.as_ref().unwrap().clock_domain,
            "procfs-monotonic"
        );
        assert_eq!(
            cgroup_observation.sampled_at.as_ref().unwrap().clock_domain,
            "cgroup-monotonic"
        );
    }

    #[test]
    fn composition_rejects_duplicate_provider_identities() {
        let first = source_snapshot(
            "same-provider",
            "clock-a",
            vec![observation(
                MetricKind::CpuUtilization,
                Some(0.2),
                ObservationStatus::Measured,
                MetricScope::System,
                None,
                None,
                None,
            )],
        );
        let second = source_snapshot(
            "same-provider",
            "clock-b",
            vec![observation(
                MetricKind::MemoryCapacity,
                Some(4096.0),
                ObservationStatus::Measured,
                MetricScope::MemoryDomain,
                Some("memory:ram"),
                None,
                None,
            )],
        );

        assert_eq!(
            SelfModelComposition::from_snapshots([first, second]),
            Err(SelfModelError::DuplicateProvider(
                "same-provider".to_owned()
            ))
        );
    }

    #[test]
    fn composition_rejects_duplicate_metric_scope_device_identity() {
        let first = source_snapshot(
            "provider-a",
            "clock-a",
            vec![observation(
                MetricKind::CpuUtilization,
                Some(0.2),
                ObservationStatus::Measured,
                MetricScope::System,
                None,
                None,
                None,
            )],
        );
        let second = source_snapshot(
            "provider-b",
            "clock-b",
            vec![observation(
                MetricKind::CpuUtilization,
                Some(0.3),
                ObservationStatus::Measured,
                MetricScope::System,
                None,
                None,
                None,
            )],
        );

        assert_eq!(
            SelfModelComposition::from_snapshots([first, second]),
            Err(SelfModelError::DuplicateObservation {
                metric: MetricKind::CpuUtilization,
                scope: MetricScope::System,
                device_id: None,
            })
        );
    }

    #[test]
    fn composition_rejects_snapshot_provider_provenance_mismatch() {
        let mut snapshot = source_snapshot(
            "provider-a",
            "clock-a",
            vec![observation(
                MetricKind::CpuUtilization,
                Some(0.2),
                ObservationStatus::Measured,
                MetricScope::System,
                None,
                None,
                None,
            )],
        );
        snapshot.provider_id = "provider-b".to_owned();

        assert_eq!(
            SelfModelComposition::from_snapshots([snapshot]),
            Err(SelfModelError::SourceProviderMismatch {
                snapshot_provider: "provider-b".to_owned(),
                observation_provider: "provider-a".to_owned(),
            })
        );
    }

    #[test]
    fn composition_rejects_empty_sources() {
        assert_eq!(
            SelfModelComposition::from_snapshots(std::iter::empty::<SelfModelSnapshot>()),
            Err(SelfModelError::EmptyComposition)
        );
    }

    #[test]
    fn sequenced_composition_qualifies_multiple_provider_streams() {
        let expected_domain = crate::temporal_regulation::ClockDomain {
            source: "linux-clock-boottime".to_owned(),
            epoch: "boot-test:process-test".to_owned(),
        };
        let make_batch = |provider: &str, metric: MetricKind, sequence: u64| {
            let mut item = observation(
                metric,
                Some(1.0),
                ObservationStatus::Measured,
                MetricScope::Device,
                Some("device:0"),
                None,
                None,
            );
            item.provider_id = provider.to_owned();
            let sample = item.sampled_at.as_mut().unwrap();
            sample.clock_domain = expected_domain.encoded();
            sample.sequence = Some(sequence);
            let mut batch = batch(vec![item]);
            batch.provider_id = provider.to_owned();
            batch.captured_at.clock_domain = expected_domain.encoded();
            batch.captured_at.sequence = Some(sequence);
            batch
        };

        let first = make_batch("provider-a", MetricKind::DeviceTemperature, 1);
        let second = make_batch("provider-b", MetricKind::GpuPower, 2);
        let mut guard = TemporalSequenceGuard::default();

        let composition = SelfModelComposition::from_batches_with_sequence(
            &[first.clone(), second.clone()],
            &expected_domain,
            &mut guard,
        )
        .unwrap();
        assert_eq!(composition.sources().len(), 2);
        assert_eq!(composition.observations().count(), 2);
        assert_eq!(
            SelfModelComposition::from_batches_with_sequence(
                &[first, second],
                &expected_domain,
                &mut guard
            ),
            Err(SelfModelError::Temporal(TemporalError::SequenceRegression))
        );
    }

    #[test]
    fn failed_composition_does_not_advance_sequence_guard() {
        let expected_domain = crate::temporal_regulation::ClockDomain {
            source: "linux-clock-boottime".to_owned(),
            epoch: "boot-test:process-test".to_owned(),
        };
        let make_batch = |metric: MetricKind, sequence: u64| {
            let mut item = observation(
                metric,
                Some(1.0),
                ObservationStatus::Measured,
                MetricScope::Device,
                Some("device:0"),
                None,
                None,
            );
            let sample = item.sampled_at.as_mut().unwrap();
            sample.clock_domain = expected_domain.encoded();
            sample.sequence = Some(sequence);
            let mut batch = batch(vec![item]);
            batch.captured_at.clock_domain = expected_domain.encoded();
            batch.captured_at.sequence = Some(sequence);
            batch
        };
        let first = make_batch(MetricKind::DeviceTemperature, 1);
        let duplicate_provider = make_batch(MetricKind::GpuPower, 2);
        let mut guard = TemporalSequenceGuard::default();

        assert_eq!(
            SelfModelComposition::from_batches_with_sequence(
                &[first.clone(), duplicate_provider],
                &expected_domain,
                &mut guard
            ),
            Err(SelfModelError::DuplicateProvider(
                "test-provider".to_owned()
            ))
        );
        assert!(SelfModelComposition::from_batches_with_sequence(
            &[first],
            &expected_domain,
            &mut guard
        )
        .is_ok());
    }

    #[test]
    fn composition_from_batches_validates_each_provider_batch() {
        let procfs = batch(vec![observation(
            MetricKind::CpuUtilization,
            Some(0.2),
            ObservationStatus::Measured,
            MetricScope::System,
            None,
            None,
            None,
        )]);
        let mut cgroup = batch(vec![observation(
            MetricKind::CgroupMemoryCurrent,
            Some(1024.0),
            ObservationStatus::Measured,
            MetricScope::Cgroup,
            Some("cgroup:self"),
            None,
            None,
        )]);
        cgroup.provider_id = "cgroup-provider".to_owned();
        cgroup.captured_at.clock_domain = "cgroup-clock".to_owned();
        cgroup.observations[0].provider_id = "cgroup-provider".to_owned();
        cgroup.observations[0]
            .sampled_at
            .as_mut()
            .unwrap()
            .clock_domain = "cgroup-clock".to_owned();

        let composition = SelfModelComposition::from_batches(&[procfs, cgroup]).unwrap();
        assert_eq!(composition.sources().len(), 2);
        assert!(composition
            .find(
                MetricKind::CgroupMemoryCurrent,
                MetricScope::Cgroup,
                Some("cgroup:self")
            )
            .is_some());
    }

    fn body_survey_batch(
        provider_id: &str,
        metric: MetricKind,
        scope: MetricScope,
        device_id: Option<&str>,
        clock_domain: &str,
        ticks: u128,
        value: f64,
    ) -> TelemetryBatch {
        let sampled_at = SampleTime {
            clock_domain: clock_domain.to_owned(),
            monotonic_ticks: ticks,
            resolution_ns: Some(1),
            sequence: Some(1),
        };
        let observation = MetricObservation {
            metric,
            value: Some(value),
            unit: metric.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: provider_id.to_owned(),
            device_id: device_id.map(str::to_owned),
            scope,
            sampled_at: Some(sampled_at.clone()),
            confidence: None,
            freshness_limit_ms: Some(1_000),
            estimation_method: None,
        };
        TelemetryBatch {
            provider_id: provider_id.to_owned(),
            captured_at: sampled_at,
            observations: vec![observation],
        }
    }

    #[test]
    fn body_survey_bridge_preserves_provider_clocks_and_leaves_survey_marker_separate() {
        use crate::body_survey::{BodySnapshot, ProviderReport, ProviderStatus};
        use crate::hardware_telemetry::ProviderError;

        let cpu_batch = body_survey_batch(
            "cpu-provider",
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
            "cpu-provider-clock",
            10_000,
            0.35,
        );
        let memory_batch = body_survey_batch(
            "memory-provider",
            MetricKind::MemoryCapacity,
            MetricScope::MemoryDomain,
            Some("memory:system"),
            "memory-provider-clock",
            20_000,
            16_000_000_000.0,
        );
        let survey = BodySnapshot {
            collected_at: SampleTime {
                clock_domain: "ba-body-survey-monotonic".to_owned(),
                monotonic_ticks: 99_000,
                resolution_ns: None,
                sequence: None,
            },
            providers: vec![
                ProviderReport {
                    provider_id: "cpu-provider".to_owned(),
                    status: ProviderStatus::Available,
                    metrics_reported: 1,
                    error: None,
                },
                ProviderReport {
                    provider_id: "memory-provider".to_owned(),
                    status: ProviderStatus::Available,
                    metrics_reported: 1,
                    error: None,
                },
                ProviderReport {
                    provider_id: "gpu-provider".to_owned(),
                    status: ProviderStatus::PermissionDenied,
                    metrics_reported: 0,
                    error: Some(ProviderError::PermissionDenied),
                },
            ],
            batches: vec![cpu_batch, memory_batch],
        };

        let composition = SelfModelComposition::from_body_snapshot(&survey).unwrap();

        assert_eq!(composition.sources().len(), 2);
        assert_eq!(composition.observations().count(), 2);
        assert_eq!(
            survey.provider_report("gpu-provider").unwrap().status,
            ProviderStatus::PermissionDenied
        );

        let cpu = composition
            .find(MetricKind::CpuUtilization, MetricScope::System, None)
            .unwrap();
        let memory = composition
            .find(
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                Some("memory:system"),
            )
            .unwrap();

        assert_eq!(
            cpu.sampled_at.as_ref().unwrap().clock_domain,
            "cpu-provider-clock"
        );
        assert_eq!(
            memory.sampled_at.as_ref().unwrap().clock_domain,
            "memory-provider-clock"
        );
        assert_ne!(
            cpu.sampled_at.as_ref().unwrap().clock_domain,
            survey.collected_at.clock_domain
        );
        assert_ne!(
            memory.sampled_at.as_ref().unwrap().clock_domain,
            survey.collected_at.clock_domain
        );
    }

    #[test]
    fn body_survey_bridge_does_not_fabricate_a_composition_when_all_providers_fail() {
        use crate::body_survey::{BodySnapshot, ProviderReport, ProviderStatus};
        use crate::hardware_telemetry::ProviderError;

        let survey = BodySnapshot {
            collected_at: SampleTime {
                clock_domain: "ba-body-survey-monotonic".to_owned(),
                monotonic_ticks: 1,
                resolution_ns: None,
                sequence: None,
            },
            providers: vec![ProviderReport {
                provider_id: "gpu-provider".to_owned(),
                status: ProviderStatus::PermissionDenied,
                metrics_reported: 0,
                error: Some(ProviderError::PermissionDenied),
            }],
            batches: Vec::new(),
        };

        assert!(matches!(
            SelfModelComposition::from_body_snapshot(&survey),
            Err(SelfModelError::EmptyComposition)
        ));
        assert_eq!(
            survey.provider_report("gpu-provider").unwrap().status,
            ProviderStatus::PermissionDenied
        );
        assert_eq!(survey.observations().count(), 0);
    }

    #[test]
    fn body_survey_bridge_rejects_ambiguous_duplicate_observations() {
        use crate::body_survey::{BodySnapshot, ProviderReport, ProviderStatus};

        let cpu_a = body_survey_batch(
            "cpu-provider-a",
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
            "cpu-clock-a",
            10_000,
            0.35,
        );
        let cpu_b = body_survey_batch(
            "cpu-provider-b",
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
            "cpu-clock-b",
            20_000,
            0.45,
        );
        let survey = BodySnapshot {
            collected_at: SampleTime {
                clock_domain: "ba-body-survey-monotonic".to_owned(),
                monotonic_ticks: 99_000,
                resolution_ns: None,
                sequence: None,
            },
            providers: vec![
                ProviderReport {
                    provider_id: "cpu-provider-a".to_owned(),
                    status: ProviderStatus::Available,
                    metrics_reported: 1,
                    error: None,
                },
                ProviderReport {
                    provider_id: "cpu-provider-b".to_owned(),
                    status: ProviderStatus::Available,
                    metrics_reported: 1,
                    error: None,
                },
            ],
            batches: vec![cpu_a, cpu_b],
        };

        assert!(matches!(
            SelfModelComposition::from_body_snapshot(&survey),
            Err(SelfModelError::DuplicateObservation {
                metric: MetricKind::CpuUtilization,
                scope: MetricScope::System,
                device_id: None,
            })
        ));
        assert_eq!(survey.batches.len(), 2);
        assert_eq!(survey.providers.len(), 2);
    }

    #[test]
    fn composition_preserves_cgroup_cpu_unit_and_memory_clock_provenance() {
        let mut cpu = observation(
            MetricKind::CgroupCpuCoresUsed,
            Some(2.5),
            ObservationStatus::Measured,
            MetricScope::Cgroup,
            Some("cgroup:example"),
            None,
            None,
        );
        cpu.provider_id = "linux-cgroup2-cpu-readonly-v1".to_owned();
        cpu.unit = MetricUnit::Cores;
        cpu.sampled_at.as_mut().unwrap().clock_domain = "linux-boottime-cpu".to_owned();
        let cpu_batch = TelemetryBatch {
            provider_id: "linux-cgroup2-cpu-readonly-v1".to_owned(),
            captured_at: cpu.sampled_at.clone().unwrap(),
            observations: vec![cpu],
        };

        let mut memory = observation(
            MetricKind::CgroupMemoryCurrent,
            Some(4096.0),
            ObservationStatus::Measured,
            MetricScope::Cgroup,
            Some("cgroup:example"),
            None,
            None,
        );
        memory.provider_id = "linux-cgroup2-memory-readonly-v1".to_owned();
        memory.sampled_at.as_mut().unwrap().clock_domain = "linux-boottime-memory".to_owned();
        let memory_batch = TelemetryBatch {
            provider_id: "linux-cgroup2-memory-readonly-v1".to_owned(),
            captured_at: memory.sampled_at.clone().unwrap(),
            observations: vec![memory],
        };

        let composition = SelfModelComposition::from_batches(&[cpu_batch, memory_batch]).unwrap();
        let cpu_observation = composition
            .find(
                MetricKind::CgroupCpuCoresUsed,
                MetricScope::Cgroup,
                Some("cgroup:example"),
            )
            .unwrap();
        let memory_observation = composition
            .find(
                MetricKind::CgroupMemoryCurrent,
                MetricScope::Cgroup,
                Some("cgroup:example"),
            )
            .unwrap();

        assert_eq!(cpu_observation.value, Some(2.5));
        assert_eq!(cpu_observation.unit, MetricUnit::Cores);
        assert_eq!(memory_observation.value, Some(4096.0));
        assert_eq!(
            cpu_observation.sampled_at.as_ref().unwrap().clock_domain,
            "linux-boottime-cpu"
        );
        assert_eq!(
            memory_observation.sampled_at.as_ref().unwrap().clock_domain,
            "linux-boottime-memory"
        );
        assert_eq!(composition.sources().len(), 2);
    }
}
