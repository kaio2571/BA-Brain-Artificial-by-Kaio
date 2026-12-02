// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Conservative advisory interpretation of cgroup-v2 memory telemetry.
//!
//! Hard `memory.max` headroom and soft `memory.high` pressure headroom are
//! reported independently. An unbounded limit is never converted into allocatable
//! memory, and observations are combined only when their provider and sample clock
//! provenance match.

use crate::hardware_telemetry::{MetricKind, MetricObservation, MetricScope, ObservationStatus};
use crate::metabolic_model::{
    BudgetEnforcement, EvidenceQuality, MetabolicBudgetPolicy, SelfModelComposition, SelfModelError,
};
use crate::temporal_regulation::{
    assess_observation_with_policy, FreshnessPolicy, TemporalAssessment, TemporalError,
    TemporalReference, TemporalSequenceGuard,
};

/// Why a cgroup budget component could not be derived from the available evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CgroupBudgetUnavailableReason {
    MissingObservation,
    ObservationStatus(ObservationStatus),
    LowConfidence,
    IncompatibleSampleProvenance,
    InvalidNumericValue,
}

/// Advisory remaining headroom for one cgroup limit.
///
/// `exceeded_by_bytes` reports current usage above the configured threshold.
/// It is independent from the reserved bytes and is zero when the threshold is not exceeded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CgroupLimitHeadroom {
    Finite {
        headroom_bytes: u64,
        exceeded_by_bytes: u64,
        evidence: EvidenceQuality,
    },
    /// No finite limit was found in the visible cgroup hierarchy.
    /// This is not an amount of free or allocatable memory.
    Unbounded,
    Unavailable(CgroupBudgetUnavailableReason),
}

/// Evidence-qualified current usage for the selected cgroup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CgroupCurrentState {
    Available {
        bytes: u64,
        evidence: EvidenceQuality,
    },
    Unavailable(CgroupBudgetUnavailableReason),
}

/// Temporal validity of the three observations required by the budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CgroupBudgetTemporalAssessment {
    pub current: TemporalAssessment,
    pub hard_limit: TemporalAssessment,
    pub soft_pressure_threshold: TemporalAssessment,
    pub sequence_qualified: bool,
}

impl CgroupBudgetTemporalAssessment {
    /// Usage and hard-limit evidence are required to evaluate hard scarcity.
    pub fn hard_evidence_fresh(&self) -> bool {
        self.current.is_usable() && self.hard_limit.is_usable()
    }

    /// All components must be fresh before the budget may influence adaptation.
    pub fn all_fresh(&self) -> bool {
        self.hard_evidence_fresh() && self.soft_pressure_threshold.is_usable()
    }

    pub fn is_sequence_qualified(&self) -> bool {
        self.sequence_qualified
    }

    pub const fn unknown() -> Self {
        Self {
            current: TemporalAssessment::Unknown,
            hard_limit: TemporalAssessment::Unknown,
            soft_pressure_threshold: TemporalAssessment::Unknown,
            sequence_qualified: false,
        }
    }
}

/// Independent freshness windows for the cgroup usage and limit observations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CgroupBudgetFreshnessPolicy {
    pub current: FreshnessPolicy,
    pub hard_limit: FreshnessPolicy,
    pub soft_pressure_threshold: FreshnessPolicy,
}

/// Separate hard-limit and soft-pressure views for one cgroup.
///
/// Both values are advisory only. `memory.high` is a pressure threshold, not a
/// hard allocation cap. This structure does not represent system-wide free memory.
#[derive(Clone, Debug, PartialEq)]
pub struct CgroupMemoryBudget {
    // Construction is restricted to this crate so external consumers cannot
    // forge a qualified budget without passing through the evidence checks.
    pub(crate) device_id: String,
    pub(crate) current: CgroupCurrentState,
    pub(crate) hard_limit: CgroupLimitHeadroom,
    pub(crate) soft_pressure_threshold: CgroupLimitHeadroom,
    pub(crate) enforcement: BudgetEnforcement,
    pub(crate) temporal: CgroupBudgetTemporalAssessment,
}

impl CgroupMemoryBudget {
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn current(&self) -> CgroupCurrentState {
        self.current
    }

    pub fn hard_limit(&self) -> CgroupLimitHeadroom {
        self.hard_limit
    }

    pub fn soft_pressure_threshold(&self) -> CgroupLimitHeadroom {
        self.soft_pressure_threshold
    }

    pub fn enforcement(&self) -> BudgetEnforcement {
        self.enforcement
    }

    pub fn temporal_assessment(&self) -> CgroupBudgetTemporalAssessment {
        self.temporal
    }
}

/// Derive cgroup-specific advisory headroom from a provenance-preserving composition.
///
/// The selected `device_id` must identify the same cgroup for current usage,
/// `memory.max`, and `memory.high`. Values are combined only when they come from
/// the same provider and exact monotonic sample time. No timestamps are compared
/// across clock domains.
///
/// The policy reserve is subtracted from each finite headroom, then the result is
/// capped by `max_evolution_memory_bytes`. `Unbounded` and unavailable states remain
/// explicit and never become numeric budgets.
pub fn advisory_cgroup_memory_budget(
    composition: &SelfModelComposition,
    device_id: &str,
    policy: &MetabolicBudgetPolicy,
) -> Result<CgroupMemoryBudget, SelfModelError> {
    policy.validate()?;
    if device_id.trim().is_empty() {
        return Err(SelfModelError::InvalidPolicy("cgroup_device_id"));
    }

    let current = composition.find(
        MetricKind::CgroupMemoryCurrent,
        MetricScope::Cgroup,
        Some(device_id),
    );
    let hard_limit = composition.find(
        MetricKind::CgroupMemoryLimit,
        MetricScope::Cgroup,
        Some(device_id),
    );
    let high_threshold = composition.find(
        MetricKind::CgroupMemoryHigh,
        MetricScope::Cgroup,
        Some(device_id),
    );

    Ok(CgroupMemoryBudget {
        device_id: device_id.to_owned(),
        current: current_state(current, policy.minimum_estimate_confidence),
        hard_limit: derive_headroom(
            current,
            hard_limit,
            policy.minimum_estimate_confidence,
            policy.memory_reserve_bytes,
            policy.max_evolution_memory_bytes,
        ),
        soft_pressure_threshold: derive_headroom(
            current,
            high_threshold,
            policy.minimum_estimate_confidence,
            policy.memory_reserve_bytes,
            policy.max_evolution_memory_bytes,
        ),
        enforcement: BudgetEnforcement::AdvisoryOnly,
        temporal: CgroupBudgetTemporalAssessment::unknown(),
    })
}

/// Derive a cgroup budget and qualify every contributing observation in one
/// shared temporal domain. The legacy builder intentionally leaves temporal
/// qualification Unknown and therefore cannot authorize adaptive feedback.
pub fn advisory_cgroup_memory_budget_with_temporal(
    composition: &SelfModelComposition,
    device_id: &str,
    policy: &MetabolicBudgetPolicy,
    reference: &TemporalReference,
    freshness: &CgroupBudgetFreshnessPolicy,
) -> Result<CgroupMemoryBudget, SelfModelError> {
    let mut budget = advisory_cgroup_memory_budget(composition, device_id, policy)?;

    let current = composition.find(
        MetricKind::CgroupMemoryCurrent,
        MetricScope::Cgroup,
        Some(device_id),
    );
    let hard_limit = composition.find(
        MetricKind::CgroupMemoryLimit,
        MetricScope::Cgroup,
        Some(device_id),
    );
    let soft_threshold = composition.find(
        MetricKind::CgroupMemoryHigh,
        MetricScope::Cgroup,
        Some(device_id),
    );

    budget.temporal = CgroupBudgetTemporalAssessment {
        current: current.map_or(TemporalAssessment::Unknown, |observation| {
            assess_observation_with_policy(observation, reference, Some(freshness.current))
        }),
        hard_limit: hard_limit.map_or(TemporalAssessment::Unknown, |observation| {
            assess_observation_with_policy(observation, reference, Some(freshness.hard_limit))
        }),
        soft_pressure_threshold: soft_threshold.map_or(
            TemporalAssessment::Unknown,
            |observation| {
                assess_observation_with_policy(
                    observation,
                    reference,
                    Some(freshness.soft_pressure_threshold),
                )
            },
        ),
        sequence_qualified: false,
    };
    Ok(budget)
}

/// Temporal cgroup builder with replay protection for sequenced providers.
///
/// Sequence updates are transactional: the caller's guard is only advanced if
/// every fresh contributing observation passes its sequence check.
pub fn advisory_cgroup_memory_budget_with_temporal_sequence(
    composition: &SelfModelComposition,
    device_id: &str,
    policy: &MetabolicBudgetPolicy,
    reference: &TemporalReference,
    freshness: &CgroupBudgetFreshnessPolicy,
    sequence_guard: &mut TemporalSequenceGuard,
) -> Result<CgroupMemoryBudget, SelfModelError> {
    let mut budget = advisory_cgroup_memory_budget_with_temporal(
        composition,
        device_id,
        policy,
        reference,
        freshness,
    )?;
    let temporal = budget.temporal_assessment();
    let mut candidate_guard = sequence_guard.clone();

    for (metric, assessment) in [
        (MetricKind::CgroupMemoryCurrent, temporal.current),
        (MetricKind::CgroupMemoryLimit, temporal.hard_limit),
        (
            MetricKind::CgroupMemoryHigh,
            temporal.soft_pressure_threshold,
        ),
    ] {
        if !assessment.is_usable() {
            continue;
        }
        let observation = composition
            .find(metric, MetricScope::Cgroup, Some(device_id))
            .ok_or(SelfModelError::Temporal(TemporalError::SequenceUnavailable))?;
        let sample = observation
            .sampled_at
            .as_ref()
            .ok_or(SelfModelError::Temporal(TemporalError::SequenceUnavailable))?;
        let stream_key = format!("{}|{:?}|{}", observation.provider_id, metric, device_id);
        candidate_guard
            .observe_sample(&stream_key, &reference.domain, sample)
            .map_err(SelfModelError::Temporal)?;
    }

    *sequence_guard = candidate_guard;
    budget.temporal.sequence_qualified = true;
    Ok(budget)
}

fn current_state(
    observation: Option<&MetricObservation<f64>>,
    minimum_confidence: f32,
) -> CgroupCurrentState {
    let Some(observation) = observation else {
        return CgroupCurrentState::Unavailable(CgroupBudgetUnavailableReason::MissingObservation);
    };
    match qualified_value(observation, minimum_confidence) {
        Ok((bytes, evidence)) => CgroupCurrentState::Available { bytes, evidence },
        Err(reason) => CgroupCurrentState::Unavailable(reason),
    }
}

fn derive_headroom(
    current: Option<&MetricObservation<f64>>,
    limit: Option<&MetricObservation<f64>>,
    minimum_confidence: f32,
    reserve_bytes: u64,
    maximum_bytes: u64,
) -> CgroupLimitHeadroom {
    let Some(limit) = limit else {
        return CgroupLimitHeadroom::Unavailable(CgroupBudgetUnavailableReason::MissingObservation);
    };

    if limit.status == ObservationStatus::Unbounded {
        return CgroupLimitHeadroom::Unbounded;
    }

    let (limit_bytes, limit_evidence) = match qualified_value(limit, minimum_confidence) {
        Ok(value) => value,
        Err(reason) => return CgroupLimitHeadroom::Unavailable(reason),
    };

    let Some(current) = current else {
        return CgroupLimitHeadroom::Unavailable(CgroupBudgetUnavailableReason::MissingObservation);
    };
    let (current_bytes, current_evidence) = match qualified_value(current, minimum_confidence) {
        Ok(value) => value,
        Err(reason) => return CgroupLimitHeadroom::Unavailable(reason),
    };

    if !same_sample_provenance(current, limit) {
        return CgroupLimitHeadroom::Unavailable(
            CgroupBudgetUnavailableReason::IncompatibleSampleProvenance,
        );
    }

    let raw_headroom = limit_bytes.saturating_sub(current_bytes);
    let exceeded_by_bytes = current_bytes.saturating_sub(limit_bytes);
    let after_reserve = raw_headroom.saturating_sub(reserve_bytes);
    let headroom_bytes = after_reserve.min(maximum_bytes);

    CgroupLimitHeadroom::Finite {
        headroom_bytes,
        exceeded_by_bytes,
        evidence: combine_evidence(current_evidence, limit_evidence),
    }
}

fn same_sample_provenance(left: &MetricObservation<f64>, right: &MetricObservation<f64>) -> bool {
    if left.provider_id != right.provider_id {
        return false;
    }
    match (&left.sampled_at, &right.sampled_at) {
        (Some(a), Some(b)) => {
            a.clock_domain == b.clock_domain && a.monotonic_ticks == b.monotonic_ticks
        }
        _ => false,
    }
}

fn qualified_value(
    observation: &MetricObservation<f64>,
    minimum_confidence: f32,
) -> Result<(u64, EvidenceQuality), CgroupBudgetUnavailableReason> {
    let value = observation
        .value
        .ok_or(CgroupBudgetUnavailableReason::ObservationStatus(
            observation.status,
        ))?;
    if !value.is_finite() || value < 0.0 || value.fract() != 0.0 {
        return Err(CgroupBudgetUnavailableReason::InvalidNumericValue);
    }

    let evidence = match observation.status {
        ObservationStatus::Measured => EvidenceQuality::Measured,
        ObservationStatus::Estimated => {
            let confidence = observation
                .confidence
                .ok_or(CgroupBudgetUnavailableReason::LowConfidence)?;
            if confidence <= 0.0 || confidence < minimum_confidence {
                return Err(CgroupBudgetUnavailableReason::LowConfidence);
            }
            EvidenceQuality::Estimated { confidence }
        }
        status => return Err(CgroupBudgetUnavailableReason::ObservationStatus(status)),
    };

    // Telemetry currently transports numeric values as f64. Above 2^53, f64
    // cannot represent every integer byte count exactly; fail closed rather
    // than silently rounding a resource boundary.
    if value > (1_u64 << 53) as f64 {
        return Err(CgroupBudgetUnavailableReason::InvalidNumericValue);
    }

    Ok((value as u64, evidence))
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
    use crate::hardware_telemetry::{MetricUnit, SampleTime, TelemetryBatch};
    use crate::metabolic_model::SelfModelSnapshot;
    use crate::temporal_regulation::{
        ClockDomain, FreshnessPolicy, SuspendSemantics, TemporalReference,
    };

    const DEVICE: &str = "cgroup:self";

    fn policy() -> MetabolicBudgetPolicy {
        MetabolicBudgetPolicy {
            cpu_reserve_fraction: 0.1,
            max_evolution_cpu_fraction: 0.2,
            memory_reserve_bytes: 100,
            max_evolution_memory_bytes: 400,
            minimum_estimate_confidence: 0.7,
        }
    }

    fn sample_time(tick: u128) -> SampleTime {
        SampleTime {
            clock_domain: "cgroup-test-clock@test-epoch".to_owned(),
            monotonic_ticks: tick,
            resolution_ns: Some(1),
            sequence: Some((tick as u64).saturating_add(1)),
        }
    }

    fn observation(
        metric: MetricKind,
        value: Option<f64>,
        status: ObservationStatus,
        provider: &str,
        tick: u128,
        confidence: Option<f32>,
    ) -> MetricObservation<f64> {
        MetricObservation {
            metric,
            value,
            unit: MetricUnit::Bytes,
            status,
            provider_id: provider.to_owned(),
            device_id: Some(DEVICE.to_owned()),
            scope: MetricScope::Cgroup,
            sampled_at: Some(sample_time(tick)),
            confidence,
            freshness_limit_ms: Some(1_000),
            estimation_method: (status == ObservationStatus::Estimated)
                .then(|| "test-estimate".to_owned()),
        }
    }

    fn composition(observations: Vec<MetricObservation<f64>>) -> SelfModelComposition {
        let batch = TelemetryBatch {
            provider_id: "cgroup-provider".to_owned(),
            captured_at: sample_time(10),
            observations,
        };
        let snapshot = SelfModelSnapshot::from_telemetry(&batch).unwrap();
        SelfModelComposition::from_snapshots([snapshot]).unwrap()
    }

    fn temporal_reference(ticks_ns: u128) -> TemporalReference {
        TemporalReference {
            domain: ClockDomain {
                source: "cgroup-test-clock".to_owned(),
                epoch: "test-epoch".to_owned(),
            },
            ticks_ns,
            resolution_ns: 1,
            suspend_semantics: SuspendSemantics::IncludesSuspend,
        }
    }

    fn freshness_policy() -> CgroupBudgetFreshnessPolicy {
        CgroupBudgetFreshnessPolicy {
            current: FreshnessPolicy {
                max_age_ns: 1_000_000_000,
            },
            hard_limit: FreshnessPolicy {
                max_age_ns: 1_000_000_000,
            },
            soft_pressure_threshold: FreshnessPolicy {
                max_age_ns: 1_000_000_000,
            },
        }
    }

    fn measured(metric: MetricKind, value: u64) -> MetricObservation<f64> {
        observation(
            metric,
            Some(value as f64),
            ObservationStatus::Measured,
            "cgroup-provider",
            10,
            None,
        )
    }

    #[test]
    fn sequenced_temporal_budget_rejects_replay_without_partial_guard_commit() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 600),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);
        let mut guard = TemporalSequenceGuard::default();
        let freshness = freshness_policy();
        let reference = temporal_reference(10);
        let first = advisory_cgroup_memory_budget_with_temporal_sequence(
            &model,
            DEVICE,
            &policy(),
            &reference,
            &freshness,
            &mut guard,
        )
        .unwrap();
        assert!(first.temporal_assessment().all_fresh());
        assert!(first.temporal_assessment().is_sequence_qualified());
        let committed_guard = guard.clone();

        assert_eq!(
            advisory_cgroup_memory_budget_with_temporal_sequence(
                &model,
                DEVICE,
                &policy(),
                &reference,
                &freshness,
                &mut guard,
            ),
            Err(SelfModelError::Temporal(TemporalError::SequenceRegression))
        );
        assert_eq!(guard, committed_guard);
    }

    #[test]
    fn temporal_budget_builder_qualifies_all_three_observations() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 600),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);
        let budget = advisory_cgroup_memory_budget_with_temporal(
            &model,
            DEVICE,
            &policy(),
            &temporal_reference(10),
            &freshness_policy(),
        )
        .unwrap();
        assert!(budget.temporal_assessment().all_fresh());
    }

    #[test]
    fn temporal_budget_builder_marks_expired_observations_stale() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 600),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);
        let budget = advisory_cgroup_memory_budget_with_temporal(
            &model,
            DEVICE,
            &policy(),
            &temporal_reference(2_000_000_010),
            &freshness_policy(),
        )
        .unwrap();
        assert!(!budget.temporal_assessment().all_fresh());
        assert!(matches!(
            budget.temporal_assessment().current,
            TemporalAssessment::Stale { .. }
        ));
    }

    #[test]
    fn keeps_hard_limit_and_soft_high_headroom_separate() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 600),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Finite {
                headroom_bytes: 400,
                exceeded_by_bytes: 0,
                evidence: EvidenceQuality::Measured,
            }
        );
        assert_eq!(
            budget.soft_pressure_threshold,
            CgroupLimitHeadroom::Finite {
                headroom_bytes: 100,
                exceeded_by_bytes: 0,
                evidence: EvidenceQuality::Measured,
            }
        );
        assert_eq!(
            budget.current,
            CgroupCurrentState::Available {
                bytes: 600,
                evidence: EvidenceQuality::Measured,
            }
        );
        assert_eq!(budget.enforcement, BudgetEnforcement::AdvisoryOnly);
    }

    #[test]
    fn unbounded_hard_limit_is_not_converted_into_a_numeric_budget() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 600),
            observation(
                MetricKind::CgroupMemoryLimit,
                None,
                ObservationStatus::Unbounded,
                "cgroup-provider",
                10,
                None,
            ),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert_eq!(budget.hard_limit, CgroupLimitHeadroom::Unbounded);
        assert!(matches!(
            budget.soft_pressure_threshold,
            CgroupLimitHeadroom::Finite {
                headroom_bytes: 100,
                ..
            }
        ));
    }

    #[test]
    fn unbounded_high_threshold_does_not_become_free_memory() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 600),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            observation(
                MetricKind::CgroupMemoryHigh,
                None,
                ObservationStatus::Unbounded,
                "cgroup-provider",
                10,
                None,
            ),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert!(matches!(
            budget.hard_limit,
            CgroupLimitHeadroom::Finite { .. }
        ));
        assert_eq!(
            budget.soft_pressure_threshold,
            CgroupLimitHeadroom::Unbounded
        );
    }

    #[test]
    fn low_confidence_current_usage_cannot_release_headroom() {
        let model = composition(vec![
            observation(
                MetricKind::CgroupMemoryCurrent,
                Some(600.0),
                ObservationStatus::Estimated,
                "cgroup-provider",
                10,
                Some(0.0),
            ),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert_eq!(
            budget.current,
            CgroupCurrentState::Unavailable(CgroupBudgetUnavailableReason::LowConfidence)
        );
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Unavailable(CgroupBudgetUnavailableReason::LowConfidence)
        );
    }

    #[test]
    fn stale_current_usage_cannot_release_headroom() {
        let model = composition(vec![
            observation(
                MetricKind::CgroupMemoryCurrent,
                Some(600.0),
                ObservationStatus::Stale,
                "cgroup-provider",
                10,
                None,
            ),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Unavailable(CgroupBudgetUnavailableReason::ObservationStatus(
                ObservationStatus::Stale
            ))
        );
    }

    #[test]
    fn incompatible_sample_times_do_not_produce_headroom() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 600),
            observation(
                MetricKind::CgroupMemoryLimit,
                Some(1_200.0),
                ObservationStatus::Measured,
                "cgroup-provider",
                11,
                None,
            ),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Unavailable(
                CgroupBudgetUnavailableReason::IncompatibleSampleProvenance
            )
        );
        assert!(matches!(
            budget.soft_pressure_threshold,
            CgroupLimitHeadroom::Finite { .. }
        ));
    }

    #[test]
    fn usage_above_limit_reports_overage_and_zero_headroom() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 1_300),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 1_000),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Finite {
                headroom_bytes: 0,
                exceeded_by_bytes: 100,
                evidence: EvidenceQuality::Measured,
            }
        );
        assert!(matches!(
            budget.soft_pressure_threshold,
            CgroupLimitHeadroom::Finite {
                headroom_bytes: 0,
                exceeded_by_bytes: 300,
                ..
            }
        ));
    }

    #[test]
    fn missing_current_keeps_finite_limit_headroom_unknown() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Unavailable(CgroupBudgetUnavailableReason::MissingObservation)
        );
    }

    #[test]
    fn missing_soft_threshold_does_not_invalidate_hard_limit() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 600),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert!(matches!(
            budget.hard_limit,
            CgroupLimitHeadroom::Finite {
                headroom_bytes: 400,
                ..
            }
        ));
        assert_eq!(
            budget.soft_pressure_threshold,
            CgroupLimitHeadroom::Unavailable(CgroupBudgetUnavailableReason::MissingObservation)
        );
    }

    #[test]
    fn wrong_device_identity_does_not_match_another_cgroup() {
        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 600),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, "cgroup:other", &policy()).unwrap();
        assert_eq!(
            budget.current,
            CgroupCurrentState::Unavailable(CgroupBudgetUnavailableReason::MissingObservation)
        );
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Unavailable(CgroupBudgetUnavailableReason::MissingObservation)
        );
    }

    #[test]
    fn estimated_values_require_positive_policy_qualified_confidence() {
        let model = composition(vec![
            observation(
                MetricKind::CgroupMemoryCurrent,
                Some(600.0),
                ObservationStatus::Estimated,
                "cgroup-provider",
                10,
                Some(0.9),
            ),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert!(matches!(
            budget.hard_limit,
            CgroupLimitHeadroom::Finite {
                evidence: EvidenceQuality::Estimated { confidence },
                ..
            } if (confidence - 0.9).abs() < f32::EPSILON
        ));
    }

    #[test]
    fn unavailable_limit_status_is_not_masked_by_missing_current() {
        let model = composition(vec![observation(
            MetricKind::CgroupMemoryLimit,
            None,
            ObservationStatus::PermissionDenied,
            "cgroup-provider",
            10,
            None,
        )]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Unavailable(CgroupBudgetUnavailableReason::ObservationStatus(
                ObservationStatus::PermissionDenied
            ))
        );
    }

    #[test]
    fn fractional_byte_values_fail_closed() {
        let model = composition(vec![
            observation(
                MetricKind::CgroupMemoryCurrent,
                Some(600.5),
                ObservationStatus::Measured,
                "cgroup-provider",
                10,
                None,
            ),
            measured(MetricKind::CgroupMemoryLimit, 1_200),
            measured(MetricKind::CgroupMemoryHigh, 800),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &policy()).unwrap();
        assert_eq!(
            budget.current,
            CgroupCurrentState::Unavailable(CgroupBudgetUnavailableReason::InvalidNumericValue)
        );
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Unavailable(CgroupBudgetUnavailableReason::InvalidNumericValue)
        );
    }

    #[test]
    fn finite_gibibyte_limits_apply_reserve_and_evolution_cap() {
        const MIB: u64 = 1024 * 1024;
        const GIB: u64 = 1024 * MIB;

        let mut diagnostic_policy = policy();
        diagnostic_policy.memory_reserve_bytes = 128 * MIB;
        diagnostic_policy.max_evolution_memory_bytes = 256 * MIB;

        let model = composition(vec![
            measured(MetricKind::CgroupMemoryCurrent, 512 * MIB),
            measured(MetricKind::CgroupMemoryLimit, GIB),
            measured(MetricKind::CgroupMemoryHigh, 768 * MIB),
        ]);

        let budget = advisory_cgroup_memory_budget(&model, DEVICE, &diagnostic_policy).unwrap();

        assert_eq!(
            budget.current,
            CgroupCurrentState::Available {
                bytes: 512 * MIB,
                evidence: EvidenceQuality::Measured,
            }
        );
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Finite {
                // 1 GiB - 512 MiB - 128 MiB reserve = 384 MiB,
                // capped by the 256 MiB evolution policy.
                headroom_bytes: 256 * MIB,
                exceeded_by_bytes: 0,
                evidence: EvidenceQuality::Measured,
            }
        );
        assert_eq!(
            budget.soft_pressure_threshold,
            CgroupLimitHeadroom::Finite {
                // 768 MiB - 512 MiB - 128 MiB reserve = 128 MiB.
                headroom_bytes: 128 * MIB,
                exceeded_by_bytes: 0,
                evidence: EvidenceQuality::Measured,
            }
        );
        assert_eq!(budget.enforcement, BudgetEnforcement::AdvisoryOnly);
    }
}
