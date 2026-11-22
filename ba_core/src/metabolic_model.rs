// Copyright © 2026 K410Sh4. All rights reserved.
// SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

//! Conservative self-model and advisory metabolic budget for Brain Artificial (BA).
//!
//! This module derives a bounded view from typed telemetry. It never probes hardware,
//! schedules work, enforces quotas, or treats missing observations as zero. System-scope
//! CPU and memory observations are not attributed to the BA process.

use std::collections::BTreeSet;

use crate::hardware_telemetry::{
    MetricKind, MetricObservation, MetricScope, ObservationStatus, TelemetryBatch, TelemetryError,
};

#[derive(Clone, Debug, PartialEq)]
pub enum SelfModelError {
    InvalidTelemetry(TelemetryError),
    InvalidPolicy(&'static str),
    MemoryUsageExceedsCapacity,
    InvalidMemoryQuantity,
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

    /// Validate each batch independently before composing its provider snapshot.
    pub fn from_batches(batches: &[TelemetryBatch]) -> Result<Self, SelfModelError> {
        let snapshots = batches
            .iter()
            .map(SelfModelSnapshot::from_telemetry)
            .collect::<Result<Vec<_>, _>>()?;
        Self::from_snapshots(snapshots)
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
}
