// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Caller-owned, transactional orchestration for one temporal adaptive cycle.
//!
//! This module joins sequenced provider composition, cgroup resource qualification,
//! temporal pressure regulation and allostatic integration. It does not collect
//! telemetry, schedule itself, spawn a daemon, enforce quotas or modify the host.
//! The caller owns provider cadence, policies, references and persistent cycle state.

use crate::allostasis::{
    AllostasisError, AllostasisRegionId, AllostasisSystem, AllostasisSystemReport,
};
use crate::allostatic_resource_feedback::{
    allostatic_resource_feedback_with_hysteresis, AllostaticResourceFeedback,
    AllostaticResourceFeedbackError, AllostaticResourceFeedbackPolicy, AllostaticResourceState,
};
use crate::body_survey::BodySnapshot;
use crate::cgroup_memory_budget::{
    advisory_cgroup_memory_budget_with_temporal_sequence, CgroupBudgetFreshnessPolicy,
    CgroupMemoryBudget,
};
use crate::hardware_telemetry::TelemetryBatch;
use crate::metabolic_model::{
    MetabolicBudgetPolicy, SelfModelComposition, SelfModelError, TemporalQualifiedMetabolicBudget,
};
use crate::temporal_evidence::{
    assess_body_snapshot, TemporalEvidenceConfiguration, TemporalEvidenceError,
    TemporalEvidenceSnapshot,
};
use crate::temporal_regulation::{
    SuspendSemantics, TemporalError, TemporalHysteresisPolicy, TemporalPressureRegulator,
    TemporalReference, TemporalSequenceGuard, TemporalSignal, TemporalStepClock,
    TemporalStepPolicy,
};

/// Failure at one boundary of the caller-owned adaptive cycle.
#[derive(Clone, Debug, PartialEq)]
pub enum TemporalAdaptiveCycleError {
    Temporal(TemporalError),
    SelfModel(SelfModelError),
    Feedback(AllostaticResourceFeedbackError),
    TemporalEvidence(TemporalEvidenceError),
    InvalidMetabolicEligibilityPolicy(&'static str),
    InputModeConflict,
    Allostasis(AllostasisError),
}

/// Evidence and state-transition result for one successful cycle.
#[derive(Clone, Debug, PartialEq)]
pub struct TemporalAdaptiveCycleReport {
    pub provider_count: usize,
    pub observation_count: usize,
    /// Timestamped observations whose sequence was accepted by the composition guard.
    pub sequenced_observation_count: usize,
    pub cgroup_budget: CgroupMemoryBudget,
    pub resource_feedback: AllostaticResourceFeedback,
    pub allostasis: AllostasisSystemReport,
}

/// Explicit policies for one caller-owned adaptive cycle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TemporalAdaptiveCyclePolicy {
    pub metabolic: MetabolicBudgetPolicy,
    pub freshness: CgroupBudgetFreshnessPolicy,
    pub feedback: AllostaticResourceFeedbackPolicy,
    pub hysteresis: TemporalHysteresisPolicy,
    pub step: TemporalStepPolicy,
}

/// Borrowed input for one adaptive cycle. No defaults are inferred from the host.
#[derive(Clone, Copy, Debug)]
pub struct TemporalAdaptiveCycleInput<'a> {
    pub batches: &'a [TelemetryBatch],
    pub freshness_reference: &'a TemporalReference,
    pub active_reference: &'a TemporalReference,
    pub cgroup_device_id: &'a str,
    pub policy: &'a TemporalAdaptiveCyclePolicy,
    pub desired_targets: &'a [(AllostasisRegionId, f64)],
}

/// Required dimensions of the freshness-qualified Self-Model budget.
///
/// Advisory dimensions are retained in the report but do not gate adaptation.
/// Required dimensions fail closed when their evidence is missing, stale, ambiguous,
/// replayed or below the caller-supplied minimum.
#[derive(Clone, Debug, PartialEq)]
pub enum CpuBudgetRequirement {
    Advisory,
    Required { minimum_fraction: f64 },
}

/// A RAM requirement may target one explicit memory domain. With no device ID, a
/// single uniquely qualified domain is required; multiple domains are never summed.
#[derive(Clone, Debug, PartialEq)]
pub enum MemoryBudgetRequirement {
    Advisory,
    Required {
        device_id: Option<String>,
        minimum_bytes: u64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemporalMetabolicEligibilityPolicy {
    pub cpu: CpuBudgetRequirement,
    pub memory: MemoryBudgetRequirement,
}

/// Auditable result for one independently constrained resource dimension.
#[derive(Clone, Debug, PartialEq)]
pub enum MetabolicDimensionEligibility<T> {
    Advisory { available: Option<T> },
    Satisfied { available: T, minimum: T },
    Insufficient { available: T, minimum: T },
    Unavailable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemporalMetabolicEligibilityReport {
    pub cpu: MetabolicDimensionEligibility<f64>,
    pub memory: MetabolicDimensionEligibility<u64>,
    pub adaptation_eligible: bool,
    /// This v1 contract is deliberately binary; no uncalibrated cross-unit weights
    /// or continuous CPU/RAM-to-adaptation conversion are inferred.
    pub adaptation_rate_scale: f64,
}

/// The provider-evidence route composes the existing temporal/cgroup policy with
/// explicit CPU/RAM eligibility requirements. No cadence or provider clock is inferred.
#[derive(Clone, Debug, PartialEq)]
pub struct TemporalAdaptiveCycleProviderPolicy {
    pub cycle: TemporalAdaptiveCyclePolicy,
    pub metabolic_eligibility: TemporalMetabolicEligibilityPolicy,
}

#[derive(Clone, Copy, Debug)]
pub struct TemporalAdaptiveCycleProviderInput<'a> {
    pub snapshot: &'a BodySnapshot,
    pub evidence_configuration: &'a TemporalEvidenceConfiguration,
    pub freshness_reference: &'a TemporalReference,
    pub active_reference: &'a TemporalReference,
    pub cgroup_device_id: &'a str,
    pub policy: &'a TemporalAdaptiveCycleProviderPolicy,
    pub desired_targets: &'a [(AllostasisRegionId, f64)],
}

/// Full evidence for a cycle that consumed provider-specific temporal qualification.
/// The cycle's resource_feedback is the effective feedback applied to Allostasis, while
/// cgroup_resource_feedback preserves the independent cgroup decision unchanged.
#[derive(Clone, Debug, PartialEq)]
pub struct TemporalAdaptiveCycleProviderReport {
    pub cycle: TemporalAdaptiveCycleReport,
    pub cgroup_resource_feedback: AllostaticResourceFeedback,
    pub provider_evidence: TemporalEvidenceSnapshot,
    pub evidence_configuration: TemporalEvidenceConfiguration,
    pub policy: TemporalAdaptiveCycleProviderPolicy,
    pub metabolic_budget: TemporalQualifiedMetabolicBudget,
    pub metabolic_eligibility: TemporalMetabolicEligibilityReport,
    pub effective_adaptation_rate_scale: f64,
}

/// Persistent caller-owned state for a sequence of adaptive cycles.
///
/// Three independent sequence guards are retained deliberately:
/// - composition guard: qualifies streams in the legacy single-domain batch API;
/// - provider-evidence guard: qualifies each provider/metric/device stream using
///   that provider's own clock epoch;
/// - budget guard: independently qualifies critical task-cgroup inputs.
///
/// A cycle instance cannot mix the legacy batch API and provider-evidence API
/// without an explicit reset. A failed cycle commits none of the guards, the
/// hysteresis regulator, the active clock baseline or the allostatic state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TemporalAdaptiveCycleMode {
    LegacySingleDomain,
    ProviderSpecificEvidence,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemporalAdaptiveCycle {
    mode: Option<TemporalAdaptiveCycleMode>,
    composition_sequence_guard: TemporalSequenceGuard,
    provider_evidence_sequence_guard: TemporalSequenceGuard,
    budget_sequence_guard: TemporalSequenceGuard,
    pressure_regulator: TemporalPressureRegulator,
    step_clock: TemporalStepClock,
}

impl TemporalAdaptiveCycle {
    /// Start a cycle with an explicit active-clock baseline.
    ///
    /// The active clock must exclude suspend time. Freshness is checked separately
    /// against a suspend-inclusive reference on every call to step.
    pub fn new(
        initial_active_reference: &TemporalReference,
    ) -> Result<Self, TemporalAdaptiveCycleError> {
        validate_active_reference(initial_active_reference)
            .map_err(TemporalAdaptiveCycleError::Temporal)?;
        let mut step_clock = TemporalStepClock::default();
        step_clock
            .reset(initial_active_reference)
            .map_err(TemporalAdaptiveCycleError::Temporal)?;
        Ok(Self {
            mode: None,
            composition_sequence_guard: TemporalSequenceGuard::default(),
            provider_evidence_sequence_guard: TemporalSequenceGuard::default(),
            budget_sequence_guard: TemporalSequenceGuard::default(),
            pressure_regulator: TemporalPressureRegulator::default(),
            step_clock,
        })
    }

    /// Current stable state of the temporal pressure regulator.
    pub fn pressure_state(&self) -> TemporalSignal {
        self.pressure_regulator.state()
    }

    /// Reset every persistent temporal guard and establish a new active-clock epoch.
    ///
    /// Use this after intentionally replacing the active clock instance. A boot,
    /// process or clock-domain change must never be treated as a continuous epoch.
    pub fn reset(
        &mut self,
        active_reference: &TemporalReference,
    ) -> Result<(), TemporalAdaptiveCycleError> {
        validate_active_reference(active_reference)
            .map_err(TemporalAdaptiveCycleError::Temporal)?;
        let mut step_clock = TemporalStepClock::default();
        step_clock
            .reset(active_reference)
            .map_err(TemporalAdaptiveCycleError::Temporal)?;
        self.mode = None;
        self.composition_sequence_guard = TemporalSequenceGuard::default();
        self.provider_evidence_sequence_guard = TemporalSequenceGuard::default();
        self.budget_sequence_guard = TemporalSequenceGuard::default();
        self.pressure_regulator.reset();
        self.step_clock = step_clock;
        Ok(())
    }

    /// Execute one fully transactional adaptive cycle.
    ///
    /// Required order:
    /// provider batches -> sequence-qualified Self-Model -> fresh cgroup budget ->
    /// hysteretic resource feedback -> bounded active-time allostasis -> report.
    ///
    /// The freshness reference must include suspend time (normally Linux BOOTTIME).
    /// The active reference must exclude suspend time (normally Linux MONOTONIC).
    /// Policies are always supplied by the caller; no machine-independent polling,
    /// freshness, reserve or adaptation thresholds are invented here.
    pub fn step(
        &mut self,
        input: TemporalAdaptiveCycleInput<'_>,
        allostasis: &mut AllostasisSystem,
    ) -> Result<TemporalAdaptiveCycleReport, TemporalAdaptiveCycleError> {
        let TemporalAdaptiveCycleInput {
            batches,
            freshness_reference,
            active_reference,
            cgroup_device_id,
            policy,
            desired_targets,
        } = input;

        if self.mode == Some(TemporalAdaptiveCycleMode::ProviderSpecificEvidence) {
            return Err(TemporalAdaptiveCycleError::InputModeConflict);
        }
        validate_freshness_reference(freshness_reference)
            .map_err(TemporalAdaptiveCycleError::Temporal)?;
        validate_active_reference(active_reference)
            .map_err(TemporalAdaptiveCycleError::Temporal)?;

        // All mutable participants are staged. Nothing is committed until every
        // downstream contract and the allostatic state transition have succeeded.
        let mut candidate_cycle = self.clone();
        let composition = SelfModelComposition::from_batches_with_sequence(
            batches,
            &freshness_reference.domain,
            &mut candidate_cycle.composition_sequence_guard,
        )
        .map_err(TemporalAdaptiveCycleError::SelfModel)?;

        let cgroup_budget = advisory_cgroup_memory_budget_with_temporal_sequence(
            &composition,
            cgroup_device_id,
            &policy.metabolic,
            freshness_reference,
            &policy.freshness,
            &mut candidate_cycle.budget_sequence_guard,
        )
        .map_err(TemporalAdaptiveCycleError::SelfModel)?;

        let resource_feedback = allostatic_resource_feedback_with_hysteresis(
            &cgroup_budget,
            &policy.feedback,
            &mut candidate_cycle.pressure_regulator,
            active_reference,
            policy.hysteresis,
        )
        .map_err(TemporalAdaptiveCycleError::Feedback)?;

        let mut candidate_allostasis = allostasis.clone();
        let allostasis_report = candidate_allostasis
            .step_with_temporal_resource_feedback(
                &mut candidate_cycle.step_clock,
                active_reference,
                policy.step,
                desired_targets,
                &resource_feedback,
            )
            .map_err(TemporalAdaptiveCycleError::Allostasis)?;

        let provider_count = composition.sources().len();
        let observation_count = composition.observations().count();
        let sequenced_observation_count = composition
            .observations()
            .filter(|observation| {
                observation
                    .sampled_at
                    .as_ref()
                    .and_then(|sample| sample.sequence)
                    .is_some()
            })
            .count();

        candidate_cycle.mode = Some(TemporalAdaptiveCycleMode::LegacySingleDomain);
        *self = candidate_cycle;
        *allostasis = candidate_allostasis;

        Ok(TemporalAdaptiveCycleReport {
            provider_count,
            observation_count,
            sequenced_observation_count,
            cgroup_budget,
            resource_feedback,
            allostasis: allostasis_report,
        })
    }

    /// Execute one cycle using independent provider clocks and the freshness-qualified
    /// Self-Model budget. The existing cgroup gate remains a separate, higher-priority
    /// operational constraint and can never be relaxed by host-wide CPU/RAM headroom.
    ///
    /// Provider evidence guards, cgroup sequence guards, hysteresis, active step clock
    /// and Allostasis are all staged. A downstream failure commits none of them.
    pub fn step_with_provider_evidence(
        &mut self,
        input: TemporalAdaptiveCycleProviderInput<'_>,
        allostasis: &mut AllostasisSystem,
    ) -> Result<TemporalAdaptiveCycleProviderReport, TemporalAdaptiveCycleError> {
        let TemporalAdaptiveCycleProviderInput {
            snapshot,
            evidence_configuration,
            freshness_reference,
            active_reference,
            cgroup_device_id,
            policy,
            desired_targets,
        } = input;

        if self.mode == Some(TemporalAdaptiveCycleMode::LegacySingleDomain) {
            return Err(TemporalAdaptiveCycleError::InputModeConflict);
        }

        validate_freshness_reference(freshness_reference)
            .map_err(TemporalAdaptiveCycleError::Temporal)?;
        validate_active_reference(active_reference)
            .map_err(TemporalAdaptiveCycleError::Temporal)?;
        policy
            .cycle
            .metabolic
            .validate()
            .map_err(TemporalAdaptiveCycleError::SelfModel)?;
        validate_metabolic_eligibility_policy(
            &policy.metabolic_eligibility,
            &policy.cycle.metabolic,
        )?;

        let mut candidate_cycle = self.clone();

        // Composition preserves the original provider snapshots. Temporal evidence
        // then qualifies each stream against its own provider/epoch and freshness policy.
        let composition = SelfModelComposition::from_body_snapshot(snapshot)
            .map_err(TemporalAdaptiveCycleError::SelfModel)?;
        let provider_evidence = assess_body_snapshot(
            snapshot,
            evidence_configuration,
            &mut candidate_cycle.provider_evidence_sequence_guard,
        )
        .map_err(TemporalAdaptiveCycleError::TemporalEvidence)?;

        let metabolic_budget = composition
            .advisory_evolution_budget_with_temporal_evidence(
                &provider_evidence,
                &policy.cycle.metabolic,
            )
            .map_err(TemporalAdaptiveCycleError::SelfModel)?;
        let metabolic_eligibility =
            assess_metabolic_eligibility(&metabolic_budget, &policy.metabolic_eligibility);

        // This is the existing task-cgroup budget path, not a value inferred from
        // system-wide RAM. Its hard scarcity and temporal availability stay independent.
        let cgroup_budget = advisory_cgroup_memory_budget_with_temporal_sequence(
            &composition,
            cgroup_device_id,
            &policy.cycle.metabolic,
            freshness_reference,
            &policy.cycle.freshness,
            &mut candidate_cycle.budget_sequence_guard,
        )
        .map_err(TemporalAdaptiveCycleError::SelfModel)?;

        let cgroup_resource_feedback = allostatic_resource_feedback_with_hysteresis(
            &cgroup_budget,
            &policy.cycle.feedback,
            &mut candidate_cycle.pressure_regulator,
            active_reference,
            policy.cycle.hysteresis,
        )
        .map_err(TemporalAdaptiveCycleError::Feedback)?;

        let mut effective_feedback = cgroup_resource_feedback;
        if !metabolic_eligibility.adaptation_eligible {
            match cgroup_resource_feedback.state() {
                AllostaticResourceState::Scarcity | AllostaticResourceState::Unknown(_) => {
                    // Preserve the stronger cgroup hard gate or its existing unknown reason.
                }
                AllostaticResourceState::Available | AllostaticResourceState::Pressure => {
                    effective_feedback.state = AllostaticResourceState::Unknown(
                        crate::allostatic_resource_feedback::AllostaticResourceFeedbackUnavailable::MetabolicBudgetIneligible,
                    );
                }
            }
        }
        effective_feedback.adaptation_rate_scale = cgroup_resource_feedback
            .adaptation_rate_scale()
            .min(metabolic_eligibility.adaptation_rate_scale);
        let effective_adaptation_rate_scale = effective_feedback.adaptation_rate_scale();

        let mut candidate_allostasis = allostasis.clone();
        let allostasis_report = candidate_allostasis
            .step_with_temporal_resource_feedback(
                &mut candidate_cycle.step_clock,
                active_reference,
                policy.cycle.step,
                desired_targets,
                &effective_feedback,
            )
            .map_err(TemporalAdaptiveCycleError::Allostasis)?;

        let provider_count = composition.sources().len();
        let observation_count = composition.observations().count();
        let sequenced_observation_count = provider_evidence
            .observations
            .iter()
            .filter(|evidence| {
                evidence.sequence_assessment
                    == crate::temporal_evidence::TemporalSequenceAssessment::Qualified
            })
            .count();

        let cycle_report = TemporalAdaptiveCycleReport {
            provider_count,
            observation_count,
            sequenced_observation_count,
            cgroup_budget,
            resource_feedback: effective_feedback,
            allostasis: allostasis_report,
        };

        candidate_cycle.mode = Some(TemporalAdaptiveCycleMode::ProviderSpecificEvidence);
        *self = candidate_cycle;
        *allostasis = candidate_allostasis;

        Ok(TemporalAdaptiveCycleProviderReport {
            cycle: cycle_report,
            cgroup_resource_feedback,
            provider_evidence,
            evidence_configuration: evidence_configuration.clone(),
            policy: policy.clone(),
            metabolic_budget,
            metabolic_eligibility,
            effective_adaptation_rate_scale,
        })
    }
}

fn validate_metabolic_eligibility_policy(
    policy: &TemporalMetabolicEligibilityPolicy,
    metabolic: &MetabolicBudgetPolicy,
) -> Result<(), TemporalAdaptiveCycleError> {
    match &policy.cpu {
        CpuBudgetRequirement::Advisory => {}
        CpuBudgetRequirement::Required { minimum_fraction } => {
            if !minimum_fraction.is_finite() || *minimum_fraction <= 0.0 || *minimum_fraction > 1.0
            {
                return Err(
                    TemporalAdaptiveCycleError::InvalidMetabolicEligibilityPolicy(
                        "cpu_minimum_fraction",
                    ),
                );
            }
            if *minimum_fraction > metabolic.max_evolution_cpu_fraction {
                return Err(
                    TemporalAdaptiveCycleError::InvalidMetabolicEligibilityPolicy(
                        "cpu_minimum_exceeds_max_evolution_budget",
                    ),
                );
            }
        }
    }

    match &policy.memory {
        MemoryBudgetRequirement::Advisory => {}
        MemoryBudgetRequirement::Required {
            device_id,
            minimum_bytes,
        } => {
            if *minimum_bytes == 0 {
                return Err(
                    TemporalAdaptiveCycleError::InvalidMetabolicEligibilityPolicy(
                        "memory_minimum_bytes",
                    ),
                );
            }
            if *minimum_bytes > metabolic.max_evolution_memory_bytes {
                return Err(
                    TemporalAdaptiveCycleError::InvalidMetabolicEligibilityPolicy(
                        "memory_minimum_exceeds_max_evolution_budget",
                    ),
                );
            }
            if device_id.as_ref().is_some_and(|id| id.trim().is_empty()) {
                return Err(
                    TemporalAdaptiveCycleError::InvalidMetabolicEligibilityPolicy(
                        "memory_device_id",
                    ),
                );
            }
        }
    }

    Ok(())
}

fn assess_metabolic_eligibility(
    budget: &TemporalQualifiedMetabolicBudget,
    policy: &TemporalMetabolicEligibilityPolicy,
) -> TemporalMetabolicEligibilityReport {
    let cpu = match &policy.cpu {
        CpuBudgetRequirement::Advisory => MetabolicDimensionEligibility::Advisory {
            available: budget.budget.cpu_fraction_of_system,
        },
        CpuBudgetRequirement::Required { minimum_fraction } => {
            match budget.budget.cpu_fraction_of_system {
                Some(available) if available >= *minimum_fraction => {
                    MetabolicDimensionEligibility::Satisfied {
                        available,
                        minimum: *minimum_fraction,
                    }
                }
                Some(available) => MetabolicDimensionEligibility::Insufficient {
                    available,
                    minimum: *minimum_fraction,
                },
                None => MetabolicDimensionEligibility::Unavailable,
            }
        }
    };

    let memory = match &policy.memory {
        MemoryBudgetRequirement::Advisory => MetabolicDimensionEligibility::Advisory {
            available: budget.budget.memory_bytes,
        },
        MemoryBudgetRequirement::Required {
            device_id,
            minimum_bytes,
        } => {
            let available = match device_id {
                Some(device_id) => budget
                    .memory_domains
                    .iter()
                    .find(|domain| &domain.device_id == device_id)
                    .and_then(|domain| domain.memory_bytes),
                None => budget.budget.memory_bytes,
            };
            match available {
                Some(available) if available >= *minimum_bytes => {
                    MetabolicDimensionEligibility::Satisfied {
                        available,
                        minimum: *minimum_bytes,
                    }
                }
                Some(available) => MetabolicDimensionEligibility::Insufficient {
                    available,
                    minimum: *minimum_bytes,
                },
                None => MetabolicDimensionEligibility::Unavailable,
            }
        }
    };

    let cpu_eligible = matches!(
        cpu,
        MetabolicDimensionEligibility::Advisory { .. }
            | MetabolicDimensionEligibility::Satisfied { .. }
    );
    let memory_eligible = matches!(
        memory,
        MetabolicDimensionEligibility::Advisory { .. }
            | MetabolicDimensionEligibility::Satisfied { .. }
    );
    let adaptation_eligible = cpu_eligible && memory_eligible;

    TemporalMetabolicEligibilityReport {
        cpu,
        memory,
        adaptation_eligible,
        adaptation_rate_scale: if adaptation_eligible { 1.0 } else { 0.0 },
    }
}

fn validate_freshness_reference(reference: &TemporalReference) -> Result<(), TemporalError> {
    reference.validate()?;
    match reference.suspend_semantics {
        SuspendSemantics::IncludesSuspend => Ok(()),
        SuspendSemantics::ExcludesSuspend => Err(TemporalError::SuspendExcludedFromFreshnessClock),
        SuspendSemantics::Unknown => Err(TemporalError::SuspendSemanticsUnknown),
    }
}

fn validate_active_reference(reference: &TemporalReference) -> Result<(), TemporalError> {
    reference.validate()?;
    match reference.suspend_semantics {
        SuspendSemantics::ExcludesSuspend => Ok(()),
        SuspendSemantics::IncludesSuspend => Err(TemporalError::SuspendIncludedInControlClock),
        SuspendSemantics::Unknown => Err(TemporalError::SuspendSemanticsUnknown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware_telemetry::{
        MetricKind, MetricObservation, MetricScope, ObservationStatus, SampleTime, TelemetryBatch,
    };
    use crate::metabolic_model::BudgetEnforcement;
    use crate::temporal_regulation::{ClockDomain, FreshnessPolicy};

    const MIB: u64 = 1024 * 1024;

    fn boot_domain() -> ClockDomain {
        ClockDomain {
            source: "linux-clock-boottime".to_owned(),
            epoch: "boot-test:process-test".to_owned(),
        }
    }

    fn freshness_reference(ticks_ns: u128) -> TemporalReference {
        TemporalReference {
            domain: boot_domain(),
            ticks_ns,
            resolution_ns: 10_000_000,
            suspend_semantics: SuspendSemantics::IncludesSuspend,
        }
    }

    fn active_reference(ticks_ns: u128) -> TemporalReference {
        TemporalReference {
            domain: ClockDomain {
                source: "linux-clock-monotonic".to_owned(),
                epoch: "boot-test:process-test:active-1".to_owned(),
            },
            ticks_ns,
            resolution_ns: 1,
            suspend_semantics: SuspendSemantics::ExcludesSuspend,
        }
    }

    fn observation(
        provider: &str,
        metric: MetricKind,
        scope: MetricScope,
        device: Option<&str>,
        value: f64,
        sequence: u64,
    ) -> MetricObservation<f64> {
        MetricObservation {
            metric,
            value: Some(value),
            unit: metric.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: provider.to_owned(),
            device_id: device.map(str::to_owned),
            scope,
            sampled_at: Some(SampleTime {
                clock_domain: boot_domain().encoded(),
                monotonic_ticks: 1_000_000_000,
                resolution_ns: Some(10_000_000),
                sequence: Some(sequence),
            }),
            confidence: None,
            freshness_limit_ms: None,
            estimation_method: None,
        }
    }

    fn batch(
        provider: &str,
        observations: Vec<MetricObservation<f64>>,
        sequence: u64,
    ) -> TelemetryBatch {
        TelemetryBatch {
            provider_id: provider.to_owned(),
            captured_at: SampleTime {
                clock_domain: boot_domain().encoded(),
                monotonic_ticks: 1_000_000_000,
                resolution_ns: Some(10_000_000),
                sequence: Some(sequence),
            },
            observations,
        }
    }

    fn observation_at(
        provider: &str,
        metric: MetricKind,
        scope: MetricScope,
        device: Option<&str>,
        value: f64,
        sequence: u64,
        ticks_ns: u128,
    ) -> MetricObservation<f64> {
        MetricObservation {
            metric,
            value: Some(value),
            unit: metric.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: provider.to_owned(),
            device_id: device.map(str::to_owned),
            scope,
            sampled_at: Some(SampleTime {
                clock_domain: boot_domain().encoded(),
                monotonic_ticks: ticks_ns,
                resolution_ns: Some(10_000_000),
                sequence: Some(sequence),
            }),
            confidence: None,
            freshness_limit_ms: None,
            estimation_method: None,
        }
    }

    fn batch_at(
        provider: &str,
        observations: Vec<MetricObservation<f64>>,
        sequence: u64,
        ticks_ns: u128,
    ) -> TelemetryBatch {
        TelemetryBatch {
            provider_id: provider.to_owned(),
            captured_at: SampleTime {
                clock_domain: boot_domain().encoded(),
                monotonic_ticks: ticks_ns,
                resolution_ns: Some(10_000_000),
                sequence: Some(sequence),
            },
            observations,
        }
    }

    fn provider_batches() -> Vec<TelemetryBatch> {
        let cgroup_provider = "linux-process-cgroup-memory-v1";
        let proc_provider = "linux-procfs-v1";
        vec![
            batch(
                cgroup_provider,
                vec![
                    observation(
                        cgroup_provider,
                        MetricKind::CgroupMemoryCurrent,
                        MetricScope::Cgroup,
                        Some("cgroup:self"),
                        (512 * MIB) as f64,
                        1,
                    ),
                    observation(
                        cgroup_provider,
                        MetricKind::CgroupMemoryLimit,
                        MetricScope::Cgroup,
                        Some("cgroup:self"),
                        (1024 * MIB) as f64,
                        1,
                    ),
                    observation(
                        cgroup_provider,
                        MetricKind::CgroupMemoryHigh,
                        MetricScope::Cgroup,
                        Some("cgroup:self"),
                        (768 * MIB) as f64,
                        1,
                    ),
                ],
                1,
            ),
            batch(
                proc_provider,
                vec![observation(
                    proc_provider,
                    MetricKind::CpuUtilization,
                    MetricScope::System,
                    None,
                    0.25,
                    2,
                )],
                2,
            ),
        ]
    }

    fn provider_batches_at(
        current_bytes: u64,
        hard_limit_bytes: u64,
        soft_threshold_bytes: u64,
        ticks_ns: u128,
        cgroup_sequence: u64,
        proc_sequence: u64,
    ) -> Vec<TelemetryBatch> {
        let cgroup_provider = "linux-process-cgroup-memory-v1";
        let proc_provider = "linux-procfs-v1";
        vec![
            batch_at(
                cgroup_provider,
                vec![
                    observation_at(
                        cgroup_provider,
                        MetricKind::CgroupMemoryCurrent,
                        MetricScope::Cgroup,
                        Some("cgroup:self"),
                        current_bytes as f64,
                        cgroup_sequence,
                        ticks_ns,
                    ),
                    observation_at(
                        cgroup_provider,
                        MetricKind::CgroupMemoryLimit,
                        MetricScope::Cgroup,
                        Some("cgroup:self"),
                        hard_limit_bytes as f64,
                        cgroup_sequence,
                        ticks_ns,
                    ),
                    observation_at(
                        cgroup_provider,
                        MetricKind::CgroupMemoryHigh,
                        MetricScope::Cgroup,
                        Some("cgroup:self"),
                        soft_threshold_bytes as f64,
                        cgroup_sequence,
                        ticks_ns,
                    ),
                ],
                cgroup_sequence,
                ticks_ns,
            ),
            batch_at(
                proc_provider,
                vec![observation_at(
                    proc_provider,
                    MetricKind::CpuUtilization,
                    MetricScope::System,
                    None,
                    0.25,
                    proc_sequence,
                    ticks_ns,
                )],
                proc_sequence,
                ticks_ns,
            ),
        ]
    }

    fn metabolic_policy() -> MetabolicBudgetPolicy {
        MetabolicBudgetPolicy {
            cpu_reserve_fraction: 0.10,
            max_evolution_cpu_fraction: 0.20,
            memory_reserve_bytes: 128 * MIB,
            max_evolution_memory_bytes: 256 * MIB,
            minimum_estimate_confidence: 0.70,
        }
    }

    fn freshness_policy() -> CgroupBudgetFreshnessPolicy {
        let window = FreshnessPolicy::from_millis(1_000).unwrap();
        CgroupBudgetFreshnessPolicy {
            current: window,
            hard_limit: window,
            soft_pressure_threshold: window,
        }
    }

    fn feedback_policy() -> AllostaticResourceFeedbackPolicy {
        AllostaticResourceFeedbackPolicy {
            hard_scarcity_threshold_bytes: 64 * MIB,
            soft_pressure_threshold_bytes: 256 * MIB,
            pressure_rate_scale_basis_points: 5_000,
        }
    }

    fn hysteresis_policy() -> TemporalHysteresisPolicy {
        TemporalHysteresisPolicy {
            enter_pressure_samples: 1,
            enter_scarcity_samples: 1,
            exit_pressure_samples: 2,
            exit_scarcity_samples: 2,
            max_gap_ns: 1_000_000_000,
        }
    }

    fn allostasis_system() -> AllostasisSystem {
        AllostasisSystem {
            regions: vec![crate::allostasis::AllostaticRegion {
                id: 1,
                target: 0.0,
                reference_target: 0.0,
                desired_target: 0.0,
                lower_target_bound: -2.0,
                upper_target_bound: 2.0,
                persistence_tau: 5.0,
                persistence_memory: 1.0,
                activation_threshold: 0.5,
                deactivation_threshold: 0.05,
                adaptation_active: true,
                adaptation_gain: 0.5,
                max_target_change_rate: 0.1,
                adaptation_reserve: 10.0,
                adaptation_cost_per_unit: 0.25,
                allostatic_load: 0.0,
                maintenance_load_rate: 0.02,
                load_recovery_rate: 0.05,
            }],
        }
    }

    fn retime_batches(batches: &mut [TelemetryBatch], domain: &ClockDomain) {
        let encoded = domain.encoded();
        for batch in batches {
            batch.captured_at.clock_domain = encoded.clone();
            for observation in &mut batch.observations {
                if let Some(sample) = observation.sampled_at.as_mut() {
                    sample.clock_domain = encoded.clone();
                }
            }
        }
    }

    fn run_cycle(
        cycle: &mut TemporalAdaptiveCycle,
        system: &mut AllostasisSystem,
        policy: &TemporalAdaptiveCyclePolicy,
        sequence: u64,
        current_bytes: u64,
        desired_targets: &[(AllostasisRegionId, f64)],
    ) -> Result<TemporalAdaptiveCycleReport, TemporalAdaptiveCycleError> {
        assert!(sequence > 0, "cycle sequence is one-based");
        let sample_ticks_ns = 1_000_000_000 + u128::from(sequence - 1) * 100_000_000;
        let batches = provider_batches_at(
            current_bytes,
            1024 * MIB,
            768 * MIB,
            sample_ticks_ns,
            sequence,
            sequence,
        );
        let freshness_now = freshness_reference(sample_ticks_ns + 10_000_000);
        let active_now = active_reference(1_000 + u128::from(sequence) * 100_000_000);

        cycle.step(
            TemporalAdaptiveCycleInput {
                batches: &batches,
                freshness_reference: &freshness_now,
                active_reference: &active_now,
                cgroup_device_id: "cgroup:self",
                policy,
                desired_targets,
            },
            system,
        )
    }

    #[test]
    fn repeated_unknown_intervals_never_advance_pressure_recovery() {
        let mut policy = TemporalAdaptiveCyclePolicy {
            metabolic: metabolic_policy(),
            freshness: freshness_policy(),
            feedback: feedback_policy(),
            hysteresis: hysteresis_policy(),
            step: TemporalStepPolicy {
                max_step_ns: 1_000_000_000,
            },
        };
        policy.feedback.soft_pressure_threshold_bytes = 128 * MIB;
        policy.hysteresis.enter_pressure_samples = 1;
        policy.hysteresis.exit_pressure_samples = 3;

        let mut cycle = TemporalAdaptiveCycle::new(&active_reference(1_000)).unwrap();
        let mut system = allostasis_system();
        let pressure =
            run_cycle(&mut cycle, &mut system, &policy, 1, 512 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            pressure.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Pressure
        );

        for sequence in 2..=6 {
            let sample_ticks_ns = 1_000_000_000 + u128::from(sequence - 1) * 100_000_000;
            let mut batches = provider_batches_at(
                256 * MIB,
                1024 * MIB,
                768 * MIB,
                sample_ticks_ns,
                sequence,
                sequence,
            );
            batches.remove(0);
            let report = cycle
                .step(
                    TemporalAdaptiveCycleInput {
                        batches: &batches,
                        freshness_reference: &freshness_reference(sample_ticks_ns + 10_000_000),
                        active_reference: &active_reference(
                            1_000 + u128::from(sequence) * 100_000_000,
                        ),
                        cgroup_device_id: "cgroup:self",
                        policy: &policy,
                        desired_targets: &[(1, 1.0)],
                    },
                    &mut system,
                )
                .unwrap();

            assert_eq!(
                report.resource_feedback.state(),
                crate::allostatic_resource_feedback::AllostaticResourceState::Unknown(
                    crate::allostatic_resource_feedback::AllostaticResourceFeedbackUnavailable::TemporalEvidenceUnavailable
                )
            );
            assert_eq!(report.resource_feedback.adaptation_rate_scale(), 0.0);
            assert_eq!(cycle.pressure_state(), TemporalSignal::Pressure);
        }

        for sequence in 7..=8 {
            let report = run_cycle(
                &mut cycle,
                &mut system,
                &policy,
                sequence,
                256 * MIB,
                &[(1, 1.0)],
            )
            .unwrap();
            assert_eq!(
                report.resource_feedback.state(),
                crate::allostatic_resource_feedback::AllostaticResourceState::Pressure
            );
            assert_eq!(cycle.pressure_state(), TemporalSignal::Pressure);
        }

        let recovered =
            run_cycle(&mut cycle, &mut system, &policy, 9, 256 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            recovered.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Available
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);
    }

    #[test]
    fn epoch_change_requires_explicit_cycle_reset_before_reuse() {
        let mut policy = TemporalAdaptiveCyclePolicy {
            metabolic: metabolic_policy(),
            freshness: freshness_policy(),
            feedback: feedback_policy(),
            hysteresis: hysteresis_policy(),
            step: TemporalStepPolicy {
                max_step_ns: 1_000_000_000,
            },
        };
        policy.feedback.soft_pressure_threshold_bytes = 128 * MIB;
        let mut cycle = TemporalAdaptiveCycle::new(&active_reference(1_000)).unwrap();
        let mut system = allostasis_system();
        let first = run_cycle(&mut cycle, &mut system, &policy, 1, 256 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            first.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Available
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);

        // Simulate a new boot/process epoch: both BOOTTIME and MONOTONIC
        // identities change, ticks restart near zero, and provider sequences
        // restart at one. The old cycle must not silently accept this epoch.
        let new_boot_domain = ClockDomain {
            source: "linux-clock-boottime".to_owned(),
            epoch: "boot-next:process-next".to_owned(),
        };
        let mut batches =
            provider_batches_at(256 * MIB, 1024 * MIB, 768 * MIB, 1_000_000_000, 1, 1);
        retime_batches(&mut batches, &new_boot_domain);

        let freshness_now = TemporalReference {
            domain: new_boot_domain,
            ticks_ns: 1_010_000_000,
            resolution_ns: 10_000_000,
            suspend_semantics: SuspendSemantics::IncludesSuspend,
        };
        let mut active_after_restart = active_reference(100_001_000);
        active_after_restart.domain.epoch = "boot-next:process-next:active-1".to_owned();
        let system_before_rejection = system.clone();

        let rejected = cycle.step(
            TemporalAdaptiveCycleInput {
                batches: &batches,
                freshness_reference: &freshness_now,
                active_reference: &active_after_restart,
                cgroup_device_id: "cgroup:self",
                policy: &policy,
                desired_targets: &[(1, 1.0)],
            },
            &mut system,
        );
        assert_eq!(
            rejected,
            Err(TemporalAdaptiveCycleError::Feedback(
                AllostaticResourceFeedbackError::Temporal(TemporalError::ClockDomainMismatch)
            ))
        );
        assert_eq!(system, system_before_rejection);
        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);

        // Reset establishes a new active baseline and clears both sequence
        // guards and regulator state. It does not mutate the allostasis model.
        let mut new_active_baseline = active_after_restart.clone();
        new_active_baseline.ticks_ns = 1_000;
        cycle.reset(&new_active_baseline).unwrap();
        assert_eq!(cycle.pressure_state(), TemporalSignal::Unknown);
        assert_eq!(system, system_before_rejection);

        let accepted = cycle
            .step(
                TemporalAdaptiveCycleInput {
                    batches: &batches,
                    freshness_reference: &freshness_now,
                    active_reference: &active_after_restart,
                    cgroup_device_id: "cgroup:self",
                    policy: &policy,
                    desired_targets: &[(1, 1.0)],
                },
                &mut system,
            )
            .unwrap();
        assert_eq!(
            accepted.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Available
        );
        assert_eq!(accepted.sequenced_observation_count, 4);
        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);
    }

    #[test]
    fn long_running_normal_cycles_remain_bounded_and_reproducible() {
        let policy = TemporalAdaptiveCyclePolicy {
            metabolic: metabolic_policy(),
            freshness: freshness_policy(),
            feedback: AllostaticResourceFeedbackPolicy {
                hard_scarcity_threshold_bytes: 64 * MIB,
                soft_pressure_threshold_bytes: 128 * MIB,
                pressure_rate_scale_basis_points: 5_000,
            },
            hysteresis: hysteresis_policy(),
            step: TemporalStepPolicy {
                max_step_ns: 1_000_000_000,
            },
        };
        let mut cycle = TemporalAdaptiveCycle::new(&active_reference(1_000)).unwrap();
        let mut system = allostasis_system();

        for sequence in 1..=256 {
            let report = run_cycle(
                &mut cycle,
                &mut system,
                &policy,
                sequence,
                256 * MIB,
                &[(1, 1.0)],
            )
            .unwrap();
            assert_eq!(
                report.resource_feedback.state(),
                crate::allostatic_resource_feedback::AllostaticResourceState::Available
            );
            assert_eq!(report.resource_feedback.adaptation_rate_scale(), 1.0);
            assert_eq!(report.sequenced_observation_count, 4);
            assert_eq!(
                report.allostasis.temporal.as_ref().unwrap().dt_ns,
                100_000_000
            );
            assert!(system.regions[0].target.is_finite());
            assert!(system.regions[0].adaptation_reserve.is_finite());
            assert!(system.regions[0].allostatic_load.is_finite());
        }

        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);
    }

    #[test]
    fn sustained_cycles_progress_through_pressure_scarcity_and_recovery() {
        let mut policy = TemporalAdaptiveCyclePolicy {
            metabolic: metabolic_policy(),
            freshness: freshness_policy(),
            feedback: feedback_policy(),
            hysteresis: hysteresis_policy(),
            step: TemporalStepPolicy {
                max_step_ns: 1_000_000_000,
            },
        };
        // Keep the normal and pressure scenarios distinct after the metabolic
        // reserve and evolution cap have both been applied.
        policy.feedback.soft_pressure_threshold_bytes = 128 * MIB;
        policy.hysteresis.enter_pressure_samples = 2;
        // Hard scarcity must still enter immediately despite this larger value.
        policy.hysteresis.enter_scarcity_samples = 4;

        let mut cycle = TemporalAdaptiveCycle::new(&active_reference(1_000)).unwrap();
        let mut system = allostasis_system();

        let normal =
            run_cycle(&mut cycle, &mut system, &policy, 1, 256 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            normal.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Available
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);
        assert_eq!(
            normal.resource_feedback.enforcement(),
            BudgetEnforcement::AdvisoryOnly
        );

        // Force a downstream allostasis failure after the first pressure sample.
        // The sequence guard and pending hysteresis sample must both roll back.
        let before_failed_transition = system.clone();
        let failed = run_cycle(
            &mut cycle,
            &mut system,
            &policy,
            2,
            512 * MIB,
            &[(999, 1.0)],
        );
        assert_eq!(
            failed,
            Err(TemporalAdaptiveCycleError::Allostasis(
                AllostasisError::MissingRegion(999)
            ))
        );
        assert_eq!(system, before_failed_transition);
        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);

        // Retrying the same provider sequence is valid because the failed cycle
        // committed neither its sequence observations nor its pending pressure.
        let first_pressure =
            run_cycle(&mut cycle, &mut system, &policy, 2, 512 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            first_pressure.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Available
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);

        let pressure =
            run_cycle(&mut cycle, &mut system, &policy, 3, 512 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            pressure.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Pressure
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Pressure);

        let scarcity =
            run_cycle(&mut cycle, &mut system, &policy, 4, 1088 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            scarcity.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Scarcity
        );
        assert_eq!(scarcity.resource_feedback.adaptation_rate_scale, 0.0);
        match scarcity.cgroup_budget.hard_limit() {
            crate::cgroup_memory_budget::CgroupLimitHeadroom::Finite {
                exceeded_by_bytes, ..
            } => assert_eq!(exceeded_by_bytes, 64 * MIB),
            other => panic!("expected finite hard-limit overage, got {other:?}"),
        }
        assert_eq!(cycle.pressure_state(), TemporalSignal::Scarcity);

        let first_recovery =
            run_cycle(&mut cycle, &mut system, &policy, 5, 512 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            first_recovery.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Scarcity
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Scarcity);

        let recovered_to_pressure =
            run_cycle(&mut cycle, &mut system, &policy, 6, 512 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            recovered_to_pressure.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Pressure
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Pressure);

        let first_normal =
            run_cycle(&mut cycle, &mut system, &policy, 7, 256 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            first_normal.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Pressure
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Pressure);

        let fully_recovered =
            run_cycle(&mut cycle, &mut system, &policy, 8, 256 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            fully_recovered.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Available
        );
        assert_eq!(fully_recovered.resource_feedback.adaptation_rate_scale, 1.0);
        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);
    }

    #[test]
    fn stale_soft_evidence_fails_closed_without_releasing_stable_pressure() {
        let mut policy = TemporalAdaptiveCyclePolicy {
            metabolic: metabolic_policy(),
            freshness: freshness_policy(),
            feedback: feedback_policy(),
            hysteresis: hysteresis_policy(),
            step: TemporalStepPolicy {
                max_step_ns: 1_000_000_000,
            },
        };
        policy.feedback.soft_pressure_threshold_bytes = 128 * MIB;
        policy.hysteresis.enter_pressure_samples = 1;

        let mut cycle = TemporalAdaptiveCycle::new(&active_reference(1_000)).unwrap();
        let mut system = allostasis_system();

        let pressure =
            run_cycle(&mut cycle, &mut system, &policy, 1, 512 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            pressure.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Pressure
        );

        let sequence = 2;
        let sample_ticks_ns = 1_100_000_000;
        let mut batches = provider_batches_at(
            256 * MIB,
            1024 * MIB,
            768 * MIB,
            sample_ticks_ns,
            sequence,
            sequence,
        );
        batches[0].observations[2].status = ObservationStatus::Stale;
        let freshness_now = freshness_reference(sample_ticks_ns + 10_000_000);
        let active_now = active_reference(200_001_000);
        let stale_report = cycle
            .step(
                TemporalAdaptiveCycleInput {
                    batches: &batches,
                    freshness_reference: &freshness_now,
                    active_reference: &active_now,
                    cgroup_device_id: "cgroup:self",
                    policy: &policy,
                    desired_targets: &[(1, 1.0)],
                },
                &mut system,
            )
            .unwrap();

        assert_eq!(
            stale_report.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Unknown(
                crate::allostatic_resource_feedback::AllostaticResourceFeedbackUnavailable::TemporalEvidenceUnavailable
            )
        );
        assert_eq!(stale_report.resource_feedback.adaptation_rate_scale, 0.0);
        assert_eq!(
            stale_report
                .cgroup_budget
                .temporal_assessment()
                .soft_pressure_threshold,
            crate::temporal_regulation::TemporalAssessment::Stale {
                age_ns: 20_000_000,
                max_age_ns: 1_000_000_000,
            }
        );
        // The externally visible feedback is Unknown (zero adaptation), while
        // the regulator preserves its last stable state instead of fabricating
        // a recovery from missing evidence.
        assert_eq!(cycle.pressure_state(), TemporalSignal::Pressure);

        let first_normal =
            run_cycle(&mut cycle, &mut system, &policy, 3, 256 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            first_normal.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Pressure
        );

        let recovered =
            run_cycle(&mut cycle, &mut system, &policy, 4, 256 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            recovered.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Available
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);
    }

    #[test]
    fn missing_cgroup_provider_blocks_feedback_until_qualified_evidence_returns() {
        let mut policy = TemporalAdaptiveCyclePolicy {
            metabolic: metabolic_policy(),
            freshness: freshness_policy(),
            feedback: feedback_policy(),
            hysteresis: hysteresis_policy(),
            step: TemporalStepPolicy {
                max_step_ns: 1_000_000_000,
            },
        };
        policy.feedback.soft_pressure_threshold_bytes = 128 * MIB;

        let mut cycle = TemporalAdaptiveCycle::new(&active_reference(1_000)).unwrap();
        let mut system = allostasis_system();
        let normal =
            run_cycle(&mut cycle, &mut system, &policy, 1, 256 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            normal.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Available
        );

        let sequence = 2;
        let sample_ticks_ns = 1_100_000_000;
        let mut batches = provider_batches_at(
            256 * MIB,
            1024 * MIB,
            768 * MIB,
            sample_ticks_ns,
            sequence,
            sequence,
        );
        // Keep procfs alive but remove the provider that supplies all critical
        // cgroup usage/limit evidence.
        batches.remove(0);
        let freshness_now = freshness_reference(sample_ticks_ns + 10_000_000);
        let active_now = active_reference(200_001_000);
        let missing_provider = cycle
            .step(
                TemporalAdaptiveCycleInput {
                    batches: &batches,
                    freshness_reference: &freshness_now,
                    active_reference: &active_now,
                    cgroup_device_id: "cgroup:self",
                    policy: &policy,
                    desired_targets: &[(1, 1.0)],
                },
                &mut system,
            )
            .unwrap();

        assert_eq!(missing_provider.provider_count, 1);
        assert_eq!(missing_provider.observation_count, 1);
        assert_eq!(
            missing_provider.cgroup_budget.temporal_assessment().current,
            crate::temporal_regulation::TemporalAssessment::Unknown
        );
        assert_eq!(
            missing_provider.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Unknown(
                crate::allostatic_resource_feedback::AllostaticResourceFeedbackUnavailable::TemporalEvidenceUnavailable
            )
        );
        assert_eq!(
            missing_provider.resource_feedback.adaptation_rate_scale,
            0.0
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Normal);

        let recovered =
            run_cycle(&mut cycle, &mut system, &policy, 3, 256 * MIB, &[(1, 1.0)]).unwrap();
        assert_eq!(
            recovered.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Available
        );
        assert_eq!(recovered.sequenced_observation_count, 4);
    }

    #[test]
    fn caller_owned_cycle_integrates_all_temporal_gates_transactionally() {
        let active_start = active_reference(1_000);
        let active_now = active_reference(100_001_000);
        let freshness_now = freshness_reference(1_100_000_000);
        let batches = provider_batches();
        let mut cycle = TemporalAdaptiveCycle::new(&active_start).unwrap();
        let mut system = allostasis_system();
        let before = system.clone();

        let policy = TemporalAdaptiveCyclePolicy {
            metabolic: metabolic_policy(),
            freshness: freshness_policy(),
            feedback: feedback_policy(),
            hysteresis: hysteresis_policy(),
            step: TemporalStepPolicy {
                max_step_ns: 1_000_000_000,
            },
        };
        let failed = cycle.step(
            TemporalAdaptiveCycleInput {
                batches: &batches,
                freshness_reference: &freshness_now,
                active_reference: &active_now,
                cgroup_device_id: "cgroup:self",
                policy: &policy,
                desired_targets: &[(999, 1.0)],
            },
            &mut system,
        );
        assert_eq!(
            failed,
            Err(TemporalAdaptiveCycleError::Allostasis(
                AllostasisError::MissingRegion(999)
            ))
        );
        assert_eq!(system, before);
        assert_eq!(cycle.pressure_state(), TemporalSignal::Unknown);

        let report = cycle
            .step(
                TemporalAdaptiveCycleInput {
                    batches: &batches,
                    freshness_reference: &freshness_now,
                    active_reference: &active_now,
                    cgroup_device_id: "cgroup:self",
                    policy: &policy,
                    desired_targets: &[(1, 1.0)],
                },
                &mut system,
            )
            .unwrap();

        assert_eq!(report.provider_count, 2);
        assert_eq!(report.observation_count, 4);
        assert_eq!(report.sequenced_observation_count, 4);
        assert_eq!(
            report.resource_feedback.state(),
            crate::allostatic_resource_feedback::AllostaticResourceState::Pressure
        );
        assert_eq!(
            report.resource_feedback.enforcement(),
            BudgetEnforcement::AdvisoryOnly
        );
        assert_eq!(
            report.allostasis.temporal.as_ref().unwrap().dt_ns,
            100_000_000
        );
        assert_eq!(cycle.pressure_state(), TemporalSignal::Pressure);

        let committed_system = system.clone();
        let replay = cycle.step(
            TemporalAdaptiveCycleInput {
                batches: &batches,
                freshness_reference: &freshness_now,
                active_reference: &active_now,
                cgroup_device_id: "cgroup:self",
                policy: &policy,
                desired_targets: &[(1, 1.0)],
            },
            &mut system,
        );
        assert_eq!(
            replay,
            Err(TemporalAdaptiveCycleError::SelfModel(
                SelfModelError::Temporal(TemporalError::SequenceRegression)
            ))
        );
        assert_eq!(system, committed_system);
    }

    #[test]
    fn freshness_reference_must_include_suspend_time() {
        let mut cycle = TemporalAdaptiveCycle::new(&active_reference(1_000)).unwrap();
        let mut system = allostasis_system();
        let mut invalid_freshness = freshness_reference(1_100_000_000);
        invalid_freshness.suspend_semantics = SuspendSemantics::ExcludesSuspend;

        assert_eq!(
            cycle.step(
                TemporalAdaptiveCycleInput {
                    batches: &provider_batches(),
                    freshness_reference: &invalid_freshness,
                    active_reference: &active_reference(100_001_000),
                    cgroup_device_id: "cgroup:self",
                    policy: &TemporalAdaptiveCyclePolicy {
                        metabolic: metabolic_policy(),
                        freshness: freshness_policy(),
                        feedback: feedback_policy(),
                        hysteresis: hysteresis_policy(),
                        step: TemporalStepPolicy {
                            max_step_ns: 1_000_000_000,
                        },
                    },
                    desired_targets: &[(1, 1.0)],
                },
                &mut system,
            ),
            Err(TemporalAdaptiveCycleError::Temporal(
                TemporalError::SuspendExcludedFromFreshnessClock
            ))
        );
    }
}

#[cfg(test)]
mod provider_evidence_tests {
    use super::*;
    use crate::allostasis::{AllostasisSystem, AllostaticRegion};
    use crate::body_survey::{ProviderReport, ProviderStatus};
    use crate::hardware_telemetry::{
        MetricKind, MetricObservation, MetricScope, ObservationStatus, SampleTime, TelemetryBatch,
    };
    use crate::metabolic_model::MetabolicBudgetPolicy;
    use crate::temporal_evidence::{ProviderClockReference, ProviderMetricFreshnessPolicy};
    use crate::temporal_regulation::{
        ClockDomain, FreshnessPolicy, SuspendSemantics, TemporalAssessment, TemporalStepPolicy,
    };

    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * MIB;
    const CGROUP_PROVIDER: &str = "linux-process-cgroup-memory-v1";
    const CPU_PROVIDER: &str = "cpu-provider";
    const RAM_PROVIDER: &str = "ram-provider";
    const CGROUP_DOMAIN: &str = "linux-clock-boottime@boot-cgroup";
    const CPU_DOMAIN: &str = "cpu-clock@boot-cpu";
    const RAM_DOMAIN: &str = "ram-clock@boot-ram";

    fn sample(domain: &str, ticks: u128, sequence: Option<u64>) -> SampleTime {
        SampleTime {
            clock_domain: domain.to_owned(),
            monotonic_ticks: ticks,
            resolution_ns: Some(1_000_000),
            sequence,
        }
    }

    fn observation(
        provider_id: &str,
        metric: MetricKind,
        scope: MetricScope,
        device_id: Option<&str>,
        value: f64,
        domain: &str,
        sequence: u64,
    ) -> MetricObservation<f64> {
        MetricObservation {
            metric,
            value: Some(value),
            unit: metric.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: provider_id.to_owned(),
            device_id: device_id.map(str::to_owned),
            scope,
            sampled_at: Some(sample(domain, 1_000_000_000, Some(sequence))),
            confidence: None,
            freshness_limit_ms: None,
            estimation_method: None,
        }
    }

    fn batch(
        provider_id: &str,
        domain: &str,
        observations: Vec<MetricObservation<f64>>,
    ) -> TelemetryBatch {
        TelemetryBatch {
            provider_id: provider_id.to_owned(),
            captured_at: sample(domain, 1_000_000_000, Some(1)),
            observations,
        }
    }

    fn snapshot(cgroup_current: u64, two_memory_domains: bool) -> BodySnapshot {
        let cgroup = batch(
            CGROUP_PROVIDER,
            CGROUP_DOMAIN,
            vec![
                observation(
                    CGROUP_PROVIDER,
                    MetricKind::CgroupMemoryCurrent,
                    MetricScope::Cgroup,
                    Some("cgroup:self"),
                    cgroup_current as f64,
                    CGROUP_DOMAIN,
                    1,
                ),
                observation(
                    CGROUP_PROVIDER,
                    MetricKind::CgroupMemoryLimit,
                    MetricScope::Cgroup,
                    Some("cgroup:self"),
                    (2 * GIB) as f64,
                    CGROUP_DOMAIN,
                    1,
                ),
                observation(
                    CGROUP_PROVIDER,
                    MetricKind::CgroupMemoryHigh,
                    MetricScope::Cgroup,
                    Some("cgroup:self"),
                    (1536 * MIB) as f64,
                    CGROUP_DOMAIN,
                    1,
                ),
            ],
        );
        let cpu = batch(
            CPU_PROVIDER,
            CPU_DOMAIN,
            vec![observation(
                CPU_PROVIDER,
                MetricKind::CpuUtilization,
                MetricScope::System,
                None,
                0.25,
                CPU_DOMAIN,
                1,
            )],
        );
        let mut memory_observations = vec![
            observation(
                RAM_PROVIDER,
                MetricKind::MemoryUsed,
                MetricScope::MemoryDomain,
                Some("ram:host"),
                GIB as f64,
                RAM_DOMAIN,
                1,
            ),
            observation(
                RAM_PROVIDER,
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                Some("ram:host"),
                (4 * GIB) as f64,
                RAM_DOMAIN,
                1,
            ),
        ];
        if two_memory_domains {
            memory_observations.push(observation(
                RAM_PROVIDER,
                MetricKind::MemoryUsed,
                MetricScope::MemoryDomain,
                Some("ram:secondary"),
                (2 * GIB) as f64,
                RAM_DOMAIN,
                1,
            ));
            memory_observations.push(observation(
                RAM_PROVIDER,
                MetricKind::MemoryCapacity,
                MetricScope::MemoryDomain,
                Some("ram:secondary"),
                (8 * GIB) as f64,
                RAM_DOMAIN,
                1,
            ));
        }
        let ram = batch(RAM_PROVIDER, RAM_DOMAIN, memory_observations);
        let ram_metrics = ram.observations.len();

        BodySnapshot {
            collected_at: sample("ba-body-survey-monotonic", 2_000_000_000, None),
            providers: vec![
                ProviderReport {
                    provider_id: CGROUP_PROVIDER.to_owned(),
                    status: ProviderStatus::Available,
                    metrics_reported: 3,
                    error: None,
                },
                ProviderReport {
                    provider_id: CPU_PROVIDER.to_owned(),
                    status: ProviderStatus::Available,
                    metrics_reported: 1,
                    error: None,
                },
                ProviderReport {
                    provider_id: RAM_PROVIDER.to_owned(),
                    status: ProviderStatus::Available,
                    metrics_reported: ram_metrics,
                    error: None,
                },
            ],
            batches: vec![cgroup, cpu, ram],
        }
    }

    fn temporal_reference(
        source: &str,
        epoch: &str,
        ticks_ns: u128,
        suspend_semantics: SuspendSemantics,
    ) -> TemporalReference {
        TemporalReference {
            domain: ClockDomain {
                source: source.to_owned(),
                epoch: epoch.to_owned(),
            },
            ticks_ns,
            resolution_ns: 1_000_000,
            suspend_semantics,
        }
    }

    fn evidence_configuration(include_cpu_freshness: bool) -> TemporalEvidenceConfiguration {
        let references = vec![
            ProviderClockReference {
                provider_id: CGROUP_PROVIDER.to_owned(),
                reference: temporal_reference(
                    "linux-clock-boottime",
                    "boot-cgroup",
                    1_010_000_000,
                    SuspendSemantics::IncludesSuspend,
                ),
            },
            ProviderClockReference {
                provider_id: CPU_PROVIDER.to_owned(),
                reference: temporal_reference(
                    "cpu-clock",
                    "boot-cpu",
                    1_010_000_000,
                    SuspendSemantics::IncludesSuspend,
                ),
            },
            ProviderClockReference {
                provider_id: RAM_PROVIDER.to_owned(),
                reference: temporal_reference(
                    "ram-clock",
                    "boot-ram",
                    1_010_000_000,
                    SuspendSemantics::IncludesSuspend,
                ),
            },
        ];
        let freshness = FreshnessPolicy {
            max_age_ns: 1_000_000_000,
        };
        let mut policies = vec![
            ProviderMetricFreshnessPolicy {
                provider_id: CGROUP_PROVIDER.to_owned(),
                metric: MetricKind::CgroupMemoryCurrent,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: CGROUP_PROVIDER.to_owned(),
                metric: MetricKind::CgroupMemoryLimit,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: CGROUP_PROVIDER.to_owned(),
                metric: MetricKind::CgroupMemoryHigh,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: RAM_PROVIDER.to_owned(),
                metric: MetricKind::MemoryUsed,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: RAM_PROVIDER.to_owned(),
                metric: MetricKind::MemoryCapacity,
                policy: freshness,
            },
        ];
        if include_cpu_freshness {
            policies.push(ProviderMetricFreshnessPolicy {
                provider_id: CPU_PROVIDER.to_owned(),
                metric: MetricKind::CpuUtilization,
                policy: freshness,
            });
        }
        TemporalEvidenceConfiguration::new(references, policies).unwrap()
    }

    fn cycle_policy() -> TemporalAdaptiveCycleProviderPolicy {
        let freshness = FreshnessPolicy {
            max_age_ns: 1_000_000_000,
        };
        TemporalAdaptiveCycleProviderPolicy {
            cycle: TemporalAdaptiveCyclePolicy {
                metabolic: MetabolicBudgetPolicy {
                    cpu_reserve_fraction: 0.10,
                    max_evolution_cpu_fraction: 0.50,
                    memory_reserve_bytes: 512 * MIB,
                    max_evolution_memory_bytes: 512 * MIB,
                    minimum_estimate_confidence: 0.70,
                },
                freshness: CgroupBudgetFreshnessPolicy {
                    current: freshness,
                    hard_limit: freshness,
                    soft_pressure_threshold: freshness,
                },
                feedback: AllostaticResourceFeedbackPolicy {
                    hard_scarcity_threshold_bytes: 64 * MIB,
                    soft_pressure_threshold_bytes: 256 * MIB,
                    pressure_rate_scale_basis_points: 5_000,
                },
                hysteresis: TemporalHysteresisPolicy {
                    enter_pressure_samples: 1,
                    enter_scarcity_samples: 1,
                    exit_pressure_samples: 2,
                    exit_scarcity_samples: 2,
                    max_gap_ns: 1_000_000_000,
                },
                step: TemporalStepPolicy {
                    max_step_ns: 1_000_000_000,
                },
            },
            metabolic_eligibility: TemporalMetabolicEligibilityPolicy {
                cpu: CpuBudgetRequirement::Required {
                    minimum_fraction: 0.20,
                },
                memory: MemoryBudgetRequirement::Required {
                    device_id: Some("ram:host".to_owned()),
                    minimum_bytes: 256 * MIB,
                },
            },
        }
    }

    fn active_reference(ticks_ns: u128) -> TemporalReference {
        temporal_reference(
            "linux-clock-monotonic",
            "boot-process-active",
            ticks_ns,
            SuspendSemantics::ExcludesSuspend,
        )
    }

    fn freshness_reference() -> TemporalReference {
        temporal_reference(
            "linux-clock-boottime",
            "boot-cgroup",
            1_010_000_000,
            SuspendSemantics::IncludesSuspend,
        )
    }

    fn allostasis_system() -> AllostasisSystem {
        let mut region = AllostaticRegion {
            id: 1,
            target: 0.0,
            reference_target: 0.0,
            desired_target: 0.0,
            lower_target_bound: -2.0,
            upper_target_bound: 2.0,
            persistence_tau: 5.0,
            persistence_memory: 1.0,
            activation_threshold: 0.5,
            deactivation_threshold: 0.05,
            adaptation_active: true,
            adaptation_gain: 0.5,
            max_target_change_rate: 0.1,
            adaptation_reserve: 10.0,
            adaptation_cost_per_unit: 0.25,
            allostatic_load: 0.0,
            maintenance_load_rate: 0.02,
            load_recovery_rate: 0.05,
        };
        region.persistence_memory = 1.0;
        AllostasisSystem {
            regions: vec![region],
        }
    }

    fn input<'a>(
        snapshot: &'a BodySnapshot,
        configuration: &'a TemporalEvidenceConfiguration,
        policy: &'a TemporalAdaptiveCycleProviderPolicy,
        active: &'a TemporalReference,
        freshness: &'a TemporalReference,
        desired_targets: &'a [(AllostasisRegionId, f64)],
    ) -> TemporalAdaptiveCycleProviderInput<'a> {
        TemporalAdaptiveCycleProviderInput {
            snapshot,
            evidence_configuration: configuration,
            freshness_reference: freshness,
            active_reference: active,
            cgroup_device_id: "cgroup:self",
            policy,
            desired_targets,
        }
    }

    #[test]
    fn provider_clocks_cpu_ram_and_cgroup_converge_in_one_cycle() {
        let snapshot = snapshot(512 * MIB, false);
        let configuration = evidence_configuration(true);
        let policy = cycle_policy();
        let active_initial = active_reference(1_000_000_000);
        let active_now = active_reference(1_100_000_000);
        let freshness = freshness_reference();
        let mut cycle = TemporalAdaptiveCycle::new(&active_initial).unwrap();
        let mut allostasis = allostasis_system();

        let report = cycle
            .step_with_provider_evidence(
                input(
                    &snapshot,
                    &configuration,
                    &policy,
                    &active_now,
                    &freshness,
                    &[(1, 1.0)],
                ),
                &mut allostasis,
            )
            .unwrap();

        assert_eq!(report.provider_evidence.observations.len(), 6);
        assert!(report.provider_evidence.observations.iter().all(|item| {
            matches!(item.temporal_assessment, TemporalAssessment::Fresh { .. })
                && item.sequence_assessment
                    == crate::temporal_evidence::TemporalSequenceAssessment::Qualified
        }));
        assert_eq!(
            report.metabolic_budget.budget.cpu_fraction_of_system,
            Some(0.5)
        );
        assert_eq!(report.metabolic_budget.budget.memory_bytes, Some(512 * MIB));
        assert!(report.metabolic_eligibility.adaptation_eligible);
        assert_eq!(report.effective_adaptation_rate_scale, 1.0);
        assert_eq!(
            report.cgroup_resource_feedback.state(),
            AllostaticResourceState::Available
        );
        assert_eq!(
            report.cycle.resource_feedback.state(),
            AllostaticResourceState::Available
        );
        assert_eq!(
            report
                .cycle
                .allostasis
                .temporal
                .unwrap()
                .adaptation_rate_scale,
            1.0
        );
    }

    #[test]
    fn missing_cpu_freshness_policy_blocks_required_metabolic_dimension() {
        let snapshot = snapshot(512 * MIB, false);
        let configuration = evidence_configuration(false);
        let policy = cycle_policy();
        let active_initial = active_reference(1_000_000_000);
        let active_now = active_reference(1_100_000_000);
        let freshness = freshness_reference();
        let mut cycle = TemporalAdaptiveCycle::new(&active_initial).unwrap();
        let mut allostasis = allostasis_system();

        let report = cycle
            .step_with_provider_evidence(
                input(
                    &snapshot,
                    &configuration,
                    &policy,
                    &active_now,
                    &freshness,
                    &[(1, 1.0)],
                ),
                &mut allostasis,
            )
            .unwrap();

        assert_eq!(
            report.metabolic_eligibility.cpu,
            MetabolicDimensionEligibility::Unavailable
        );
        assert!(!report.metabolic_eligibility.adaptation_eligible);
        assert_eq!(
            report.cgroup_resource_feedback.state(),
            AllostaticResourceState::Available
        );
        assert_eq!(
            report.cycle.resource_feedback.state(),
            AllostaticResourceState::Unknown(
                crate::allostatic_resource_feedback::AllostaticResourceFeedbackUnavailable::MetabolicBudgetIneligible
            )
        );
        assert_eq!(report.effective_adaptation_rate_scale, 0.0);
        assert_eq!(
            report
                .cycle
                .allostasis
                .temporal
                .unwrap()
                .adaptation_rate_scale,
            0.0
        );
    }

    #[test]
    fn provider_headroom_preserves_cgroup_soft_pressure_scale() {
        // At 1 GiB current usage, the 512 MiB reserve consumes the available
        // memory.high headroom. The cgroup therefore remains in soft Pressure.
        let snapshot = snapshot(GIB, false);
        let configuration = evidence_configuration(true);
        let policy = cycle_policy();
        let active_initial = active_reference(1_000_000_000);
        let active_now = active_reference(1_100_000_000);
        let freshness = freshness_reference();
        let mut cycle = TemporalAdaptiveCycle::new(&active_initial).unwrap();
        let mut allostasis = allostasis_system();

        let report = cycle
            .step_with_provider_evidence(
                input(
                    &snapshot,
                    &configuration,
                    &policy,
                    &active_now,
                    &freshness,
                    &[(1, 1.0)],
                ),
                &mut allostasis,
            )
            .unwrap();

        assert!(report.metabolic_eligibility.adaptation_eligible);
        assert_eq!(
            report.cgroup_resource_feedback.state(),
            AllostaticResourceState::Pressure
        );
        assert_eq!(
            report.cycle.resource_feedback.state(),
            AllostaticResourceState::Pressure
        );
        assert_eq!(report.cgroup_resource_feedback.adaptation_rate_scale(), 0.5);
        assert_eq!(report.effective_adaptation_rate_scale, 0.5);
        assert_eq!(
            report
                .cycle
                .allostasis
                .temporal
                .unwrap()
                .adaptation_rate_scale,
            0.5
        );
    }

    #[test]
    fn global_headroom_never_overrides_cgroup_hard_scarcity() {
        let snapshot = snapshot(2 * GIB + 1, false);
        let configuration = evidence_configuration(true);
        let policy = cycle_policy();
        let active_initial = active_reference(1_000_000_000);
        let active_now = active_reference(1_100_000_000);
        let freshness = freshness_reference();
        let mut cycle = TemporalAdaptiveCycle::new(&active_initial).unwrap();
        let mut allostasis = allostasis_system();

        let report = cycle
            .step_with_provider_evidence(
                input(
                    &snapshot,
                    &configuration,
                    &policy,
                    &active_now,
                    &freshness,
                    &[(1, 1.0)],
                ),
                &mut allostasis,
            )
            .unwrap();

        assert!(report.metabolic_eligibility.adaptation_eligible);
        assert_eq!(
            report.cgroup_resource_feedback.state(),
            AllostaticResourceState::Scarcity
        );
        assert_eq!(
            report.cycle.resource_feedback.state(),
            AllostaticResourceState::Scarcity
        );
        assert_eq!(report.effective_adaptation_rate_scale, 0.0);
    }

    #[test]
    fn multiple_ram_domains_are_not_summed_and_may_be_selected_explicitly() {
        let snapshot = snapshot(512 * MIB, true);
        let configuration = evidence_configuration(true);
        let mut policy = cycle_policy();
        policy.metabolic_eligibility.memory = MemoryBudgetRequirement::Required {
            device_id: None,
            minimum_bytes: 256 * MIB,
        };
        let active_initial = active_reference(1_000_000_000);
        let active_now = active_reference(1_100_000_000);
        let freshness = freshness_reference();
        let mut cycle = TemporalAdaptiveCycle::new(&active_initial).unwrap();
        let mut allostasis = allostasis_system();

        let ambiguous = cycle
            .step_with_provider_evidence(
                input(
                    &snapshot,
                    &configuration,
                    &policy,
                    &active_now,
                    &freshness,
                    &[(1, 1.0)],
                ),
                &mut allostasis,
            )
            .unwrap();
        assert!(matches!(
            ambiguous.metabolic_budget.memory_aggregation,
            crate::metabolic_model::TemporalMemoryAggregation::MultipleQualifiedDomains { .. }
        ));
        assert_eq!(
            ambiguous.metabolic_eligibility.memory,
            MetabolicDimensionEligibility::Unavailable
        );
        assert_eq!(ambiguous.effective_adaptation_rate_scale, 0.0);

        policy.metabolic_eligibility.memory = MemoryBudgetRequirement::Required {
            device_id: Some("ram:host".to_owned()),
            minimum_bytes: 256 * MIB,
        };
        let active_initial = active_reference(1_000_000_000);
        let active_now = active_reference(1_100_000_000);
        let mut selected_cycle = TemporalAdaptiveCycle::new(&active_initial).unwrap();
        let mut selected_allostasis = allostasis_system();
        let selected = selected_cycle
            .step_with_provider_evidence(
                input(
                    &snapshot,
                    &configuration,
                    &policy,
                    &active_now,
                    &freshness,
                    &[(1, 1.0)],
                ),
                &mut selected_allostasis,
            )
            .unwrap();
        assert_eq!(selected.effective_adaptation_rate_scale, 1.0);
        assert!(selected.metabolic_eligibility.adaptation_eligible);
    }

    #[test]
    fn switching_cycle_input_modes_requires_explicit_reset() {
        let snapshot = snapshot(512 * MIB, false);
        let configuration = evidence_configuration(true);
        let policy = cycle_policy();
        let active_initial = active_reference(1_000_000_000);
        let active_now = active_reference(1_100_000_000);
        let freshness = freshness_reference();
        let mut cycle = TemporalAdaptiveCycle::new(&active_initial).unwrap();
        let mut allostasis = allostasis_system();

        cycle
            .step_with_provider_evidence(
                input(
                    &snapshot,
                    &configuration,
                    &policy,
                    &active_now,
                    &freshness,
                    &[(1, 1.0)],
                ),
                &mut allostasis,
            )
            .unwrap();

        let cycle_before = cycle.clone();
        let allostasis_before = allostasis.clone();
        let legacy_policy = TemporalAdaptiveCyclePolicy {
            metabolic: policy.cycle.metabolic,
            freshness: policy.cycle.freshness,
            feedback: policy.cycle.feedback,
            hysteresis: policy.cycle.hysteresis,
            step: policy.cycle.step,
        };
        let legacy_batches = snapshot.batches.clone();
        assert_eq!(
            cycle.step(
                TemporalAdaptiveCycleInput {
                    batches: &legacy_batches,
                    freshness_reference: &freshness,
                    active_reference: &active_reference(1_200_000_000),
                    cgroup_device_id: "cgroup:self",
                    policy: &legacy_policy,
                    desired_targets: &[(1, 1.0)],
                },
                &mut allostasis,
            ),
            Err(TemporalAdaptiveCycleError::InputModeConflict)
        );
        assert_eq!(cycle, cycle_before);
        assert_eq!(allostasis, allostasis_before);
    }

    #[test]
    fn downstream_failure_rolls_back_provider_guard_hysteresis_clock_and_allostasis() {
        let snapshot = snapshot(512 * MIB, false);
        let configuration = evidence_configuration(true);
        let policy = cycle_policy();
        let active_initial = active_reference(1_000_000_000);
        let active_now = active_reference(1_100_000_000);
        let freshness = freshness_reference();
        let mut cycle = TemporalAdaptiveCycle::new(&active_initial).unwrap();
        let mut allostasis = allostasis_system();
        let cycle_before = cycle.clone();
        let allostasis_before = allostasis.clone();

        let failed = cycle.step_with_provider_evidence(
            input(
                &snapshot,
                &configuration,
                &policy,
                &active_now,
                &freshness,
                &[(999, 1.0)],
            ),
            &mut allostasis,
        );
        assert_eq!(
            failed,
            Err(TemporalAdaptiveCycleError::Allostasis(
                AllostasisError::MissingRegion(999)
            ))
        );
        assert_eq!(cycle, cycle_before);
        assert_eq!(allostasis, allostasis_before);

        let retry = cycle
            .step_with_provider_evidence(
                input(
                    &snapshot,
                    &configuration,
                    &policy,
                    &active_now,
                    &freshness,
                    &[(1, 1.0)],
                ),
                &mut allostasis,
            )
            .unwrap();
        assert_eq!(retry.effective_adaptation_rate_scale, 1.0);
    }
}
