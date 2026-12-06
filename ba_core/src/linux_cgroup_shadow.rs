// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Caller-owned composition of Linux cgroup telemetry and temporal evidence.
//!
//! This adapter joins the read-only cgroup provider to the existing SelfModel
//! and advisory memory budget. It does not decide or apply remediation. The
//! workload profile and application-performance evidence remain external inputs
//! to the pure Shadow Decision Engine.

use crate::adaptive_remediation::{
    AbstentionReason, AdaptiveRemediationDecisionEngine, AdaptiveRemediationPolicy,
    ApplicationPerformanceSnapshot, CgroupTargetIdentity, DecisionEngineError,
    ShadowDecisionRecord, ShadowDecisionRequest, WorkloadProfileRegistry,
};
use crate::cgroup_memory_budget::{
    advisory_cgroup_memory_budget_with_temporal, CgroupBudgetFreshnessPolicy, CgroupMemoryBudget,
};
use crate::hardware_telemetry::{MetricKind, MetricScope, ProviderError};
use crate::linux_cgroup_telemetry::{
    LinuxCgroupMemoryTelemetryProvider, LinuxCgroupMemoryTelemetrySnapshot,
};
use crate::metabolic_model::{MetabolicBudgetPolicy, SelfModelComposition, SelfModelError};
use crate::temporal_regulation::{TemporalError, TemporalReference, TemporalSequenceGuard};

/// Errors while assembling read-only evidence for a Shadow evaluation.
#[derive(Clone, Debug, PartialEq)]
pub enum LinuxCgroupShadowCaptureError {
    Telemetry(ProviderError),
    Clock(crate::linux_clock::LinuxClockError),
    TargetClockIdentity(AbstentionReason),
    SelfModel(SelfModelError),
    MissingObservation(MetricKind),
    TemporalSequence(TemporalError),
}

/// A single caller-owned evidence context. Each provider's original clock and
/// scope remain intact in the composition; no system or process metrics are
/// fabricated from cgroup counters.
#[derive(Clone, Debug, PartialEq)]
pub struct LinuxCgroupShadowEvidence {
    pub telemetry: LinuxCgroupMemoryTelemetrySnapshot,
    pub composition: SelfModelComposition,
    pub memory_budget: CgroupMemoryBudget,
    pub temporal_reference: TemporalReference,
}

impl LinuxCgroupShadowEvidence {
    /// Evaluate the captured evidence through the existing pure Shadow engine.
    /// Workload ownership and application-performance telemetry are explicit
    /// caller inputs; this method does not synthesize either one.
    pub fn evaluate_shadow(
        &self,
        decision_id: &str,
        run_id: &str,
        profile_registry: &WorkloadProfileRegistry,
        application_performance: &ApplicationPerformanceSnapshot,
        policy: &AdaptiveRemediationPolicy,
    ) -> Result<ShadowDecisionRecord, DecisionEngineError> {
        AdaptiveRemediationDecisionEngine::evaluate(ShadowDecisionRequest {
            decision_id,
            run_id,
            profile_registry,
            target: &self.telemetry.target,
            self_model: &self.composition,
            cgroup_budget: &self.memory_budget,
            application_performance,
            temporal_reference: &self.temporal_reference,
            policy,
        })
    }
}

/// Collect and bind one cgroup memory telemetry snapshot to the current
/// process's BOOTTIME reference, derive its advisory budget, and advance the
/// caller's replay guard transactionally across the three budget streams plus
/// CgroupMemoryPressureSome.
///
/// The caller must still provide an owner-declared workload profile and real
/// application-performance evidence before asking the Shadow Decision Engine
/// to evaluate a candidate. This function grants no delegation or authority.
pub fn capture_current_process_shadow_evidence(
    provider: &LinuxCgroupMemoryTelemetryProvider,
    budget_policy: &MetabolicBudgetPolicy,
    freshness: &CgroupBudgetFreshnessPolicy,
    sequence_guard: &mut TemporalSequenceGuard,
) -> Result<LinuxCgroupShadowEvidence, LinuxCgroupShadowCaptureError> {
    let telemetry = provider
        .collect_detailed()
        .map_err(LinuxCgroupShadowCaptureError::Telemetry)?;
    let reference =
        crate::linux_clock::boottime_reference().map_err(LinuxCgroupShadowCaptureError::Clock)?;
    build_shadow_evidence(
        telemetry,
        reference,
        budget_policy,
        freshness,
        sequence_guard,
    )
}

fn build_shadow_evidence(
    telemetry: LinuxCgroupMemoryTelemetrySnapshot,
    reference: TemporalReference,
    budget_policy: &MetabolicBudgetPolicy,
    freshness: &CgroupBudgetFreshnessPolicy,
    sequence_guard: &mut TemporalSequenceGuard,
) -> Result<LinuxCgroupShadowEvidence, LinuxCgroupShadowCaptureError> {
    let target: &CgroupTargetIdentity = &telemetry.target;
    target
        .validate_temporal_reference(&reference)
        .map_err(LinuxCgroupShadowCaptureError::TargetClockIdentity)?;

    let batch = telemetry.to_telemetry_batch();
    let composition = SelfModelComposition::from_batches(&[batch])
        .map_err(LinuxCgroupShadowCaptureError::SelfModel)?;

    let mut memory_budget = advisory_cgroup_memory_budget_with_temporal(
        &composition,
        &target.telemetry_device_id,
        budget_policy,
        &reference,
        freshness,
    )
    .map_err(LinuxCgroupShadowCaptureError::SelfModel)?;

    // Apply the sequence updates to a local copy. A failure in any required
    // stream leaves the caller's guard unchanged.
    let mut candidate_guard = sequence_guard.clone();
    for metric in [
        MetricKind::CgroupMemoryCurrent,
        MetricKind::CgroupMemoryLimit,
        MetricKind::CgroupMemoryHigh,
        MetricKind::CgroupMemoryPressureSome,
    ] {
        let observation = composition
            .find(
                metric,
                MetricScope::Cgroup,
                Some(&target.telemetry_device_id),
            )
            .ok_or(LinuxCgroupShadowCaptureError::MissingObservation(metric))?;
        let sample = observation.sampled_at.as_ref().ok_or(
            LinuxCgroupShadowCaptureError::TemporalSequence(TemporalError::SequenceUnavailable),
        )?;
        let stream_key = format!(
            "{}|{:?}|{}",
            observation.provider_id, metric, target.telemetry_device_id
        );
        candidate_guard
            .observe_sample(&stream_key, &reference.domain, sample)
            .map_err(LinuxCgroupShadowCaptureError::TemporalSequence)?;
    }

    memory_budget.temporal.sequence_qualified = true;
    *sequence_guard = candidate_guard;

    Ok(LinuxCgroupShadowEvidence {
        telemetry,
        composition,
        memory_budget,
        temporal_reference: reference,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptive_remediation::{WorkloadProfile, WorkloadProfileDeclaration};
    use crate::cgroup_memory_budget::{CgroupCurrentState, CgroupLimitHeadroom};
    use crate::hardware_telemetry::SampleTime;
    use crate::linux_cgroup_telemetry::{
        CgroupFileObservation, CgroupLimitValue, CgroupMemoryPressure, CgroupPsiPressure,
    };
    use crate::temporal_regulation::{ClockDomain, FreshnessPolicy, SuspendSemantics};

    fn measured<T>(value: T) -> CgroupFileObservation<T> {
        CgroupFileObservation {
            status: crate::hardware_telemetry::ObservationStatus::Measured,
            value: Some(value),
        }
    }

    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * MIB;
    const BOOT: &str = "boot-test-1";
    const DEVICE: &str = "cgroup2:boot-test-1:7:0:33:99";
    const CLOCK_DOMAIN: &str =
        "linux-clock-boottime@boot-test-1:time-123:pid-42:process-wall-ns-1700000000000000000";

    fn reference() -> TemporalReference {
        TemporalReference {
            domain: ClockDomain {
                source: "linux-clock-boottime".to_owned(),
                epoch: "boot-test-1:time-123:pid-42:process-wall-ns-1700000000000000000".to_owned(),
            },
            ticks_ns: 10_000_000_000,
            resolution_ns: 10_000_000,
            suspend_semantics: SuspendSemantics::IncludesSuspend,
        }
    }

    fn snapshot(finite_limits: bool) -> LinuxCgroupMemoryTelemetrySnapshot {
        let target = CgroupTargetIdentity {
            boot_id: BOOT.to_owned(),
            time_namespace_id: "time:[123]".to_owned(),
            cgroup_mount_id: 7,
            cgroup_device_major: 0,
            cgroup_device_minor: 33,
            cgroup_inode: 99,
            diagnostic_path: "/sys/fs/cgroup/delegated/test".to_owned(),
            telemetry_device_id: DEVICE.to_owned(),
            delegated_non_root: false,
        };
        let sampled_at = SampleTime {
            clock_domain: CLOCK_DOMAIN.to_owned(),
            monotonic_ticks: 9_000_000_000,
            resolution_ns: Some(10_000_000),
            sequence: Some(10),
        };
        let limit = if finite_limits {
            CgroupLimitValue::Finite(2 * GIB)
        } else {
            CgroupLimitValue::Unbounded
        };
        LinuxCgroupMemoryTelemetrySnapshot {
            target,
            sampled_at,
            memory_current: measured(512 * MIB),
            memory_high: measured(if finite_limits {
                CgroupLimitValue::Finite(GIB)
            } else {
                CgroupLimitValue::Unbounded
            }),
            memory_max: measured(limit),
            swap_current: measured(0),
            swap_max: measured(CgroupLimitValue::Unbounded),
            memory_events: measured(
                [("high".to_owned(), 0), ("oom".to_owned(), 0)]
                    .into_iter()
                    .collect(),
            ),
            memory_events_local: measured(
                [("high".to_owned(), 0), ("oom".to_owned(), 0)]
                    .into_iter()
                    .collect(),
            ),
            memory_stat: measured(
                [
                    ("anon".to_owned(), 128 * MIB),
                    ("file".to_owned(), 384 * MIB),
                ]
                .into_iter()
                .collect(),
            ),
            memory_pressure: measured(CgroupMemoryPressure {
                some: Some(CgroupPsiPressure {
                    avg10_percent: 25.0,
                    avg60_percent: 20.0,
                    avg300_percent: 10.0,
                    total_stall_us: 1000,
                }),
                full: Some(CgroupPsiPressure {
                    avg10_percent: 5.0,
                    avg60_percent: 4.0,
                    avg300_percent: 2.0,
                    total_stall_us: 200,
                }),
            }),
        }
    }

    fn policies() -> (MetabolicBudgetPolicy, CgroupBudgetFreshnessPolicy) {
        let freshness = FreshnessPolicy {
            max_age_ns: 2_000_000_000,
        };
        (
            MetabolicBudgetPolicy {
                cpu_reserve_fraction: 0.1,
                max_evolution_cpu_fraction: 0.2,
                memory_reserve_bytes: 128 * MIB,
                max_evolution_memory_bytes: GIB,
                minimum_estimate_confidence: 0.7,
            },
            CgroupBudgetFreshnessPolicy {
                current: freshness,
                hard_limit: freshness,
                soft_pressure_threshold: freshness,
            },
        )
    }

    #[test]
    fn capture_composes_cgroup_scope_and_qualifies_all_required_sequences() {
        let (budget_policy, freshness) = policies();
        let mut guard = TemporalSequenceGuard::default();
        let evidence = build_shadow_evidence(
            snapshot(true),
            reference(),
            &budget_policy,
            &freshness,
            &mut guard,
        )
        .unwrap();

        assert_eq!(evidence.telemetry.target.telemetry_device_id, DEVICE);
        assert_eq!(
            evidence
                .composition
                .find(
                    MetricKind::CgroupMemoryCurrent,
                    MetricScope::Cgroup,
                    Some(DEVICE)
                )
                .unwrap()
                .scope,
            MetricScope::Cgroup
        );
        assert!(evidence.memory_budget.temporal_assessment().all_fresh());
        assert!(evidence
            .memory_budget
            .temporal_assessment()
            .is_sequence_qualified());
        assert!(matches!(
            evidence.memory_budget.current(),
            CgroupCurrentState::Available { bytes, .. } if bytes == 512 * MIB
        ));
        assert!(matches!(
            evidence.memory_budget.hard_limit(),
            CgroupLimitHeadroom::Finite { .. }
        ));
        assert!(matches!(
            evidence.memory_budget.soft_pressure_threshold(),
            CgroupLimitHeadroom::Finite { .. }
        ));
    }

    #[test]
    fn unbounded_limits_remain_unbounded_even_when_their_samples_are_fresh() {
        let (budget_policy, freshness) = policies();
        let mut guard = TemporalSequenceGuard::default();
        let evidence = build_shadow_evidence(
            snapshot(false),
            reference(),
            &budget_policy,
            &freshness,
            &mut guard,
        )
        .unwrap();

        assert!(matches!(
            evidence.memory_budget.hard_limit(),
            CgroupLimitHeadroom::Unbounded
        ));
        assert!(matches!(
            evidence.memory_budget.soft_pressure_threshold(),
            CgroupLimitHeadroom::Unbounded
        ));
        assert!(evidence.memory_budget.temporal_assessment().all_fresh());
        assert!(evidence
            .memory_budget
            .temporal_assessment()
            .is_sequence_qualified());
    }

    #[test]
    fn sequence_replay_is_rejected_transactionally() {
        let (budget_policy, freshness) = policies();
        let mut guard = TemporalSequenceGuard::default();
        build_shadow_evidence(
            snapshot(true),
            reference(),
            &budget_policy,
            &freshness,
            &mut guard,
        )
        .unwrap();
        let previous = guard.clone();

        let result = build_shadow_evidence(
            snapshot(true),
            reference(),
            &budget_policy,
            &freshness,
            &mut guard,
        );

        assert_eq!(
            result,
            Err(LinuxCgroupShadowCaptureError::TemporalSequence(
                TemporalError::SequenceRegression
            ))
        );
        assert_eq!(guard, previous);
    }

    fn shadow_policy() -> AdaptiveRemediationPolicy {
        AdaptiveRemediationPolicy {
            policy_id: "linux-cgroup-shadow-test".to_owned(),
            version: 1,
            freshness: FreshnessPolicy {
                max_age_ns: 2_000_000_000,
            },
            maximum_cross_source_skew_ns: 1_000_000_000,
            minimum_memory_pressure_some_fraction: 0.10,
            maximum_p99_latency_ms: 50.0,
            minimum_throughput_per_second: 100.0,
            maximum_error_fraction: 0.01,
            maximum_memory_high_increase_bytes: 128 * MIB,
            minimum_hard_headroom_after_proposal_bytes: 256 * MIB,
            maximum_proposal_duration_ms: 30_000,
            last_accepted_application_sequence: 19,
        }
    }

    fn application_performance() -> ApplicationPerformanceSnapshot {
        ApplicationPerformanceSnapshot {
            provider_id: "owner-application-metrics-test".to_owned(),
            workload_owner_id: "operator-test".to_owned(),
            workload_declaration_version: 1,
            target_telemetry_device_id: DEVICE.to_owned(),
            sample_time: SampleTime {
                clock_domain: CLOCK_DOMAIN.to_owned(),
                monotonic_ticks: 9_500_000_000,
                resolution_ns: Some(10_000_000),
                sequence: Some(20),
            },
            sequence: 20,
            window_duration_ns: 1_000_000_000,
            p99_latency_ms: 25.0,
            throughput_per_second: 250.0,
            error_fraction: 0.001,
        }
    }

    #[test]
    fn shadow_evaluation_rejects_the_live_undelegated_target() {
        let (budget_policy, freshness) = policies();
        let mut sequence_guard = TemporalSequenceGuard::default();
        let evidence = build_shadow_evidence(
            snapshot(true),
            reference(),
            &budget_policy,
            &freshness,
            &mut sequence_guard,
        )
        .unwrap();
        let record = evidence
            .evaluate_shadow(
                "decision-undelegated",
                "run-undelegated",
                &WorkloadProfileRegistry::default(),
                &application_performance(),
                &shadow_policy(),
            )
            .unwrap();

        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::TargetNotDeclaredDelegatedNonRoot)
        );
        assert_eq!(
            record.status,
            crate::adaptive_remediation::ShadowDecisionStatus::Abstained
        );
        assert_eq!(
            record.execution_mode,
            crate::adaptive_remediation::ExecutionMode::Shadow
        );
        assert!(record.candidate.is_none());
        assert!(!record.action_applied);
    }

    #[test]
    fn shadow_evaluation_rejects_fresh_but_unbounded_memory_limits() {
        let (budget_policy, freshness) = policies();
        let mut sequence_guard = TemporalSequenceGuard::default();
        let mut evidence = build_shadow_evidence(
            snapshot(false),
            reference(),
            &budget_policy,
            &freshness,
            &mut sequence_guard,
        )
        .unwrap();

        // Synthetic explicit operator declaration for this test only. The
        // physical Zyphon snapshot remains delegated_non_root=false.
        evidence.telemetry.target.delegated_non_root = true;
        let declaration = WorkloadProfileDeclaration {
            profile: WorkloadProfile::BackgroundPreemptible,
            owner_id: Some("operator-test".to_owned()),
            application_provider_id: "owner-application-metrics-test".to_owned(),
            declaration_version: 1,
            target: evidence.telemetry.target.clone(),
        };
        let mut registry = WorkloadProfileRegistry::default();
        registry.register(declaration).unwrap();

        let record = evidence
            .evaluate_shadow(
                "decision-unbounded",
                "run-unbounded",
                &registry,
                &application_performance(),
                &shadow_policy(),
            )
            .unwrap();

        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::HardLimitUnavailableOrUnbounded)
        );
        assert!(record.candidate.is_none());
        assert!(!record.action_applied);
    }

    #[test]
    fn target_clock_mismatch_does_not_advance_sequence_guard() {
        let (budget_policy, freshness) = policies();
        let mut guard = TemporalSequenceGuard::default();
        let mut telemetry = snapshot(true);
        telemetry.target.time_namespace_id = "time:[124]".to_owned();

        let result = build_shadow_evidence(
            telemetry,
            reference(),
            &budget_policy,
            &freshness,
            &mut guard,
        );
        assert_eq!(
            result,
            Err(LinuxCgroupShadowCaptureError::TargetClockIdentity(
                AbstentionReason::TargetTimeNamespaceMismatch
            ))
        );
        assert_eq!(guard, TemporalSequenceGuard::default());
    }
}
