// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only
//! Typed, advisory-only memory admission bridge from BA Core to K.BA.
//!
//! The bridge does not collect telemetry. Callers must first obtain a validated
//! BA Core CgroupMemoryBudget from a SelfModelComposition. Only the RAM dimension
//! is reduced; CPU/GPU/NPU values are never inferred from memory measurements.

use ba_core::allostatic_resource_feedback::AllostaticResourceState;
use ba_core::cgroup_memory_budget::{
    advisory_cgroup_memory_budget_with_temporal_sequence, CgroupBudgetFreshnessPolicy,
    CgroupBudgetTemporalAssessment, CgroupBudgetUnavailableReason, CgroupCurrentState,
    CgroupLimitHeadroom, CgroupMemoryBudget,
};
use ba_core::developmental_memory::{
    DevelopmentalEpisode, DevelopmentalIdentityManifest, DevelopmentalPillar,
};
use ba_core::hardware_telemetry::{MetricKind, MetricScope};
use ba_core::metabolic_model::{
    BudgetEnforcement, EvidenceQuality, MetabolicBudgetPolicy, SelfModelComposition, SelfModelError,
};
use ba_core::temporal_adaptive_cycle::TemporalAdaptiveCycleProviderReport;
use ba_core::temporal_evidence::TemporalSequenceAssessment;
use ba_core::temporal_regulation::{TemporalReference, TemporalSequenceGuard};
use kba_cognitive_runtime::{
    ActionEvidence, ActionProposal, ActionRisk, CognitiveRuntime, DecisionJournal,
    EvidenceFreshness, ExecutionLedger, Guardian, GuardianOutcome, JournalEventInput,
    JournalEventKind, ResourceBudget, ResourceError, ResourceSnapshot, ResourceVector,
    RuntimeError,
};
use std::fmt::{Display, Formatter};

// Internal BA Core ↔ K.BA persistence adapter; not an operation of the read-only browser bridge protocol.
mod developmental_snapshot;
pub use developmental_snapshot::*;
mod developmental_restore;
pub use developmental_restore::*;
mod environmental_archive;
pub use environmental_archive::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryAdmissionError {
    InvalidBaseSnapshot(ResourceError),
    InvalidRequestedBudget(ResourceError),
    CurrentUsageUnavailable(CgroupBudgetUnavailableReason),
    HardLimitUnavailable(CgroupBudgetUnavailableReason),
    SoftPressureUnavailable(CgroupBudgetUnavailableReason),
    InvalidExpectedCgroupIdentity,
    CgroupIdentityMismatch {
        expected: String,
        actual: String,
    },
    UnsupportedEnforcementMode,
    TemporalEvidenceUnqualified {
        assessment: CgroupBudgetTemporalAssessment,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemoryAdmissionEvidence {
    pub cgroup_device_id: String,
    pub cgroup_current_bytes: u64,
    pub current_evidence: EvidenceQuality,
    pub hard_limit_headroom_bytes: Option<u64>,
    pub hard_limit_evidence: Option<EvidenceQuality>,
    pub soft_pressure_headroom_bytes: Option<u64>,
    pub soft_pressure_evidence: Option<EvidenceQuality>,
    /// Minimum of finite hard/soft headrooms; None means both were explicitly
    /// unbounded, not that any numeric amount of memory is free.
    /// Advisory ceiling for optional evolutionary work, not general host RAM availability.
    pub applied_evolution_memory_cap_bytes: Option<u64>,
    /// Original environmental snapshot availability; deliberately preserved.
    pub snapshot_ram_available_bytes: u64,
    pub original_budget_ram_bytes: u64,
    pub admitted_budget_ram_bytes: u64,
    pub enforcement: BudgetEnforcement,
    /// Exact Phase 5.3 temporal verdict required for this admission.
    pub temporal_assessment: CgroupBudgetTemporalAssessment,
}

#[derive(Debug, Clone, PartialEq)]
struct MemoryAdmission {
    pub resource_snapshot: ResourceSnapshot,
    pub resource_budget: ResourceBudget,
    pub evidence: MemoryAdmissionEvidence,
}

/// Failure while applying qualified BA Core admission to an existing runtime.
#[derive(Debug, Clone, PartialEq)]
pub enum RuntimeResourceRefreshError {
    EvidenceEpoch(ResourceEpochError),
    BudgetDerivation(SelfModelError),
    Admission(MemoryAdmissionError),
    Runtime(RuntimeError),
}

impl Display for RuntimeResourceRefreshError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EvidenceEpoch(error) => {
                write!(formatter, "cgroup evidence epoch rejected: {error}")
            }
            Self::BudgetDerivation(error) => {
                write!(
                    formatter,
                    "BA Core cgroup budget derivation failed: {error:?}"
                )
            }
            Self::Admission(error) => write!(formatter, "resource admission failed: {error:?}"),
            Self::Runtime(error) => write!(formatter, "runtime resource refresh failed: {error}"),
        }
    }
}

impl std::error::Error for RuntimeResourceRefreshError {}

fn headroom(
    limit: CgroupLimitHeadroom,
    unavailable: fn(CgroupBudgetUnavailableReason) -> MemoryAdmissionError,
) -> Result<(Option<u64>, Option<EvidenceQuality>), MemoryAdmissionError> {
    match limit {
        CgroupLimitHeadroom::Finite {
            headroom_bytes,
            evidence,
            ..
        } => Ok((Some(headroom_bytes), Some(evidence))),
        CgroupLimitHeadroom::Unbounded => Ok((None, None)),
        CgroupLimitHeadroom::Unavailable(reason) => Err(unavailable(reason)),
    }
}

/// Constrain an optional evolutionary-work budget using BA Core cgroup evidence.
///
/// The supplied CgroupMemoryBudget is derived under MetabolicBudgetPolicy.
/// Finite headrooms are capped by max_evolution_memory_bytes; explicit
/// Unbounded states remain unbounded. This bridge adds only a finite
/// cgroup-derived ceiling. Callers must provide a requested budget that
/// already reflects any independent evolution policy.
/// This is not general or system-wide available RAM and must not constrain
/// ordinary foreground cognition.
///
/// The expected cgroup identity must match the evidence identity. For optional
/// work, the bridge applies the minimum finite hard-limit and soft-pressure
/// headroom as a conservative advisory ceiling. Unbounded limits add no numeric
/// cap; unavailable evidence is rejected.
///
/// The environmental ResourceSnapshot is validated and preserved unchanged;
/// only ResourceBudget.max.ram_bytes is reduced. This does not create kernel
/// quotas, change cgroup files, allocate memory, or control hardware.
fn constrain_optional_evolution_admission(
    base_snapshot: &ResourceSnapshot,
    requested_budget: &ResourceBudget,
    cgroup: &CgroupMemoryBudget,
    expected_cgroup_device_id: &str,
) -> Result<MemoryAdmission, MemoryAdmissionError> {
    if expected_cgroup_device_id.trim().is_empty() {
        return Err(MemoryAdmissionError::InvalidExpectedCgroupIdentity);
    }
    if cgroup.device_id() != expected_cgroup_device_id {
        return Err(MemoryAdmissionError::CgroupIdentityMismatch {
            expected: expected_cgroup_device_id.to_owned(),
            actual: cgroup.device_id().to_owned(),
        });
    }

    let temporal_assessment = cgroup.temporal_assessment();
    if !temporal_assessment.all_fresh() || !temporal_assessment.is_sequence_qualified() {
        return Err(MemoryAdmissionError::TemporalEvidenceUnqualified {
            assessment: temporal_assessment,
        });
    }

    base_snapshot
        .validate()
        .map_err(MemoryAdmissionError::InvalidBaseSnapshot)?;
    ResourceBudget::new(requested_budget.max, base_snapshot)
        .map_err(MemoryAdmissionError::InvalidRequestedBudget)?;

    if cgroup.enforcement() != BudgetEnforcement::AdvisoryOnly {
        return Err(MemoryAdmissionError::UnsupportedEnforcementMode);
    }

    let (current_bytes, current_evidence) = match cgroup.current() {
        CgroupCurrentState::Available { bytes, evidence } => (bytes, evidence),
        CgroupCurrentState::Unavailable(reason) => {
            return Err(MemoryAdmissionError::CurrentUsageUnavailable(reason));
        }
    };

    let (hard_limit_headroom_bytes, hard_limit_evidence) = headroom(
        cgroup.hard_limit(),
        MemoryAdmissionError::HardLimitUnavailable,
    )?;
    let (soft_pressure_headroom_bytes, soft_pressure_evidence) = headroom(
        cgroup.soft_pressure_threshold(),
        MemoryAdmissionError::SoftPressureUnavailable,
    )?;

    let applied_evolution_memory_cap_bytes =
        match (hard_limit_headroom_bytes, soft_pressure_headroom_bytes) {
            (Some(hard), Some(soft)) => Some(hard.min(soft)),
            (Some(hard), None) => Some(hard),
            (None, Some(soft)) => Some(soft),
            (None, None) => None,
        };

    // ResourceSnapshot describes environmental availability. The BA Core
    // policy cap applies only to the logical budget for optional evolution.
    let snapshot_ram_available_bytes = base_snapshot.available.ram_bytes;
    let original_budget_ram_bytes = requested_budget.max.ram_bytes;
    let mut admitted_max = requested_budget.max;
    admitted_max.ram_bytes = applied_evolution_memory_cap_bytes
        .map_or(original_budget_ram_bytes, |cap| {
            original_budget_ram_bytes.min(cap)
        })
        .min(snapshot_ram_available_bytes);

    let resource_snapshot = base_snapshot.clone();
    let resource_budget = ResourceBudget::new(admitted_max, base_snapshot)
        .map_err(MemoryAdmissionError::InvalidRequestedBudget)?;

    Ok(MemoryAdmission {
        resource_snapshot,
        resource_budget,
        evidence: MemoryAdmissionEvidence {
            cgroup_device_id: cgroup.device_id().to_owned(),
            cgroup_current_bytes: current_bytes,
            current_evidence,
            hard_limit_headroom_bytes,
            hard_limit_evidence,
            soft_pressure_headroom_bytes,
            soft_pressure_evidence,
            applied_evolution_memory_cap_bytes,
            snapshot_ram_available_bytes,
            original_budget_ram_bytes,
            admitted_budget_ram_bytes: resource_budget.max.ram_bytes,
            enforcement: cgroup.enforcement(),
            temporal_assessment,
        },
    })
}

/// Atomically refresh an existing K.BA runtime from an already-qualified
/// environmental snapshot, requested optional-work budget and BA Core cgroup
/// evidence.
///
/// This is the typed orchestration path for repeated resource epochs:
/// admission is fully derived first; only after it succeeds is the runtime's
/// logical resource state replaced. A rejected admission leaves the runtime
/// untouched. The cognitive network, learned feedback, connection weights and
/// executor registry are not replaced.
///
/// This function does not poll providers or authenticate telemetry provenance
/// and freshness. The coordinator must build the `ResourceSnapshot` and
/// `CgroupMemoryBudget` from qualified, current evidence before calling it.
/// The runtime performs its own atomic snapshot/budget validation. Callers that
/// use `execute_with_control` must also provide a lease manager compatible
/// with the newly installed budget.
fn refresh_optional_evolution_runtime(
    runtime: &mut CognitiveRuntime,
    base_snapshot: &ResourceSnapshot,
    requested_budget: &ResourceBudget,
    cgroup: &CgroupMemoryBudget,
    expected_cgroup_device_id: &str,
) -> Result<MemoryAdmissionEvidence, RuntimeResourceRefreshError> {
    let admission = constrain_optional_evolution_admission(
        base_snapshot,
        requested_budget,
        cgroup,
        expected_cgroup_device_id,
    )
    .map_err(RuntimeResourceRefreshError::Admission)?;

    let MemoryAdmission {
        resource_snapshot,
        resource_budget,
        evidence,
    } = admission;

    runtime
        .replace_resource_state(resource_snapshot, resource_budget)
        .map_err(RuntimeResourceRefreshError::Runtime)?;

    Ok(evidence)
}

/// Outcome of evaluating one already-computed BA Core cycle without executing an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowAdaptiveCycleReceipt {
    pub cycle_id: String,
    pub cgroup_device_id: String,
    pub accepted_for_shadow_comparison: bool,
    pub reason: String,
    pub provider_count: usize,
    pub observation_count: usize,
    pub qualified_observation_count: usize,
    pub adaptation_rate_basis_points: u16,
    pub journal_first_sequence: i64,
    pub journal_last_sequence: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShadowAdaptiveCycleError {
    InvalidCycleId,
    InvalidCgroupIdentity,
    CgroupIdentityMismatch { expected: String, actual: String },
    InvalidAdaptationRate,
    Journal(String),
}

impl Display for ShadowAdaptiveCycleError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ShadowAdaptiveCycleError {}

/// Evaluate a completed BA Core provider-evidence cycle in K.BA Shadow Mode.
///
/// This function consumes a real TemporalAdaptiveCycleProviderReport, binds the
/// observation to the policy-controlled ba_temporal_shadow_evaluation action kind,
/// records its decision and outcome atomically, and never invokes a ComponentExecutor,
/// changes the K.BA resource state, writes cgroups, or applies the suggested rate.
/// AdaptationAccepted means only that the candidate passed the shadow criteria.
pub fn record_shadow_adaptive_cycle(
    guardian: &Guardian,
    ledger: &mut ExecutionLedger,
    journal: &DecisionJournal,
    cycle_id: &str,
    expected_cgroup_device_id: &str,
    report: &TemporalAdaptiveCycleProviderReport,
) -> Result<ShadowAdaptiveCycleReceipt, ShadowAdaptiveCycleError> {
    if cycle_id.is_empty()
        || cycle_id.len() > 128
        || !cycle_id.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':')
        })
    {
        return Err(ShadowAdaptiveCycleError::InvalidCycleId);
    }

    if expected_cgroup_device_id.trim().is_empty() {
        return Err(ShadowAdaptiveCycleError::InvalidCgroupIdentity);
    }
    let actual_cgroup_device_id = report.cycle.cgroup_budget.device_id();
    if actual_cgroup_device_id != expected_cgroup_device_id {
        return Err(ShadowAdaptiveCycleError::CgroupIdentityMismatch {
            expected: expected_cgroup_device_id.to_owned(),
            actual: actual_cgroup_device_id.to_owned(),
        });
    }

    let scale = report.effective_adaptation_rate_scale;
    if !scale.is_finite() || !(0.0..=1.0).contains(&scale) {
        return Err(ShadowAdaptiveCycleError::InvalidAdaptationRate);
    }

    let provider_count = report.cycle.provider_count;
    let observation_count = report.provider_evidence.observations.len();
    let qualified_observation_count = report
        .provider_evidence
        .observations
        .iter()
        .filter(|item| {
            item.temporal_assessment.is_usable()
                && item.sequence_assessment == TemporalSequenceAssessment::Qualified
        })
        .count();
    let evidence_provider_ids = report
        .provider_evidence
        .observations
        .iter()
        .map(|item| item.observation.provider_id.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let provider_reports_cover_evidence = evidence_provider_ids.iter().all(|provider_id| {
        report
            .provider_evidence
            .provider_reports
            .iter()
            .any(|provider| provider.provider_id == *provider_id)
    });
    let provider_report_consistent = report.cycle.provider_count > 0
        && report.cycle.provider_count <= report.provider_evidence.provider_reports.len()
        && evidence_provider_ids.len() <= report.cycle.provider_count
        && provider_reports_cover_evidence
        && report.cycle.observation_count == observation_count
        && report.cycle.sequenced_observation_count >= qualified_observation_count
        && report.cycle.sequenced_observation_count <= observation_count;
    let reported_cycle_rate = report.cycle.resource_feedback.adaptation_rate_scale();
    let cycle_rate_consistent =
        reported_cycle_rate.is_finite() && reported_cycle_rate.to_bits() == scale.to_bits();
    // Only the six observations that directly govern this cycle are admission
    // evidence. Providers may also report optional pressure/swap/storage telemetry;
    // those observations remain in the report and Journal counts, but an absent
    // freshness policy for an unrelated metric must not veto valid CPU/RAM/cgroup data.
    const REQUIRED_OBSERVATIONS: [(&str, MetricKind, MetricScope, Option<&str>); 6] = [
        (
            "linux-procfs-v1",
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
        ),
        (
            "linux-procfs-v1",
            MetricKind::MemoryUsed,
            MetricScope::MemoryDomain,
            Some("memory:ram"),
        ),
        (
            "linux-procfs-v1",
            MetricKind::MemoryCapacity,
            MetricScope::MemoryDomain,
            Some("memory:ram"),
        ),
        (
            "linux-process-cgroup-memory-v1",
            MetricKind::CgroupMemoryCurrent,
            MetricScope::Cgroup,
            Some("cgroup:self"),
        ),
        (
            "linux-process-cgroup-memory-v1",
            MetricKind::CgroupMemoryLimit,
            MetricScope::Cgroup,
            Some("cgroup:self"),
        ),
        (
            "linux-process-cgroup-memory-v1",
            MetricKind::CgroupMemoryHigh,
            MetricScope::Cgroup,
            Some("cgroup:self"),
        ),
    ];
    let mut required_observation_count = 0;
    let mut required_qualified_observation_count = 0;
    for (provider_id, metric, scope, device_id) in REQUIRED_OBSERVATIONS {
        let mut matching = report.provider_evidence.observations.iter().filter(|item| {
            item.observation.provider_id == provider_id
                && item.observation.metric == metric
                && item.observation.scope == scope
                && item.observation.device_id.as_deref() == device_id
        });
        if let Some(item) = matching.next() {
            if matching.next().is_none() {
                required_observation_count += 1;
                if item.temporal_assessment.is_usable()
                    && item.sequence_assessment == TemporalSequenceAssessment::Qualified
                {
                    required_qualified_observation_count += 1;
                }
            }
        }
    }
    let required_evidence_qualified = required_observation_count == REQUIRED_OBSERVATIONS.len()
        && required_qualified_observation_count == REQUIRED_OBSERVATIONS.len();
    let provider_evidence_qualified = provider_report_consistent && required_evidence_qualified;
    let cgroup_temporal = report.cycle.cgroup_budget.temporal_assessment();
    let cgroup_evidence_qualified =
        cgroup_temporal.all_fresh() && cgroup_temporal.is_sequence_qualified();
    let state = report.cycle.resource_feedback.state();
    let resource_state_eligible = matches!(
        state,
        AllostaticResourceState::Available | AllostaticResourceState::Pressure
    );
    let metabolic_eligible = report.metabolic_eligibility.adaptation_eligible;
    let collected = &report.provider_evidence.collected_at;
    let snapshot_ref = format!(
        "shadow-{}-{}",
        collected.monotonic_ticks,
        collected.clock_domain.replace('@', ":")
    );

    // This fixed internal action represents recording/evaluating a shadow candidate,
    // not applying a resource adaptation. Its explicit policy floor is observational.
    let proposal = ActionProposal {
        action_id: cycle_id.to_owned(),
        action_kind: "ba_temporal_shadow_evaluation".to_owned(),
        target_id: Some("ba-core".to_owned()),
        risk: ActionRisk::Observational,
        resources: ResourceVector::default(),
        requested_duration_ms: 1,
        evidence: ActionEvidence {
            freshness: if provider_evidence_qualified && cgroup_evidence_qualified {
                EvidenceFreshness::Fresh
            } else {
                EvidenceFreshness::Unknown
            },
            verifier_ref: Some("ba-core-temporal-cycle".to_owned()),
            snapshot_ref: Some(snapshot_ref),
        },
    };
    let decision = guardian.evaluate(&proposal);
    let accepted = decision.outcome == GuardianOutcome::Permit
        && provider_evidence_qualified
        && cycle_rate_consistent
        && cgroup_evidence_qualified
        && metabolic_eligible
        && resource_state_eligible
        && scale > 0.0;

    let reason = if decision.outcome != GuardianOutcome::Permit {
        format!("guardian_{:?}", decision.reason).to_lowercase()
    } else if !provider_report_consistent {
        "provider_report_inconsistent".to_owned()
    } else if !provider_evidence_qualified {
        "provider_evidence_unqualified".to_owned()
    } else if !cycle_rate_consistent {
        "cycle_rate_mismatch".to_owned()
    } else if !cgroup_evidence_qualified {
        "cgroup_evidence_unqualified".to_owned()
    } else if !metabolic_eligible {
        "metabolic_budget_ineligible".to_owned()
    } else if !resource_state_eligible {
        match state {
            AllostaticResourceState::Scarcity => "resource_scarcity".to_owned(),
            AllostaticResourceState::Unknown(_) => "resource_state_unknown".to_owned(),
            AllostaticResourceState::Available | AllostaticResourceState::Pressure => {
                "resource_state_ineligible".to_owned()
            }
        }
    } else if scale <= 0.0 {
        "zero_adaptation_rate".to_owned()
    } else {
        "shadow_candidate_accepted".to_owned()
    };

    let rate_basis_points = (scale * 10_000.0).round() as u16;
    let current_bytes = match report.cycle.cgroup_budget.current() {
        CgroupCurrentState::Available { bytes, .. } => Some(bytes),
        CgroupCurrentState::Unavailable(_) => None,
    };
    let hard_headroom_bytes = match report.cycle.cgroup_budget.hard_limit() {
        CgroupLimitHeadroom::Finite { headroom_bytes, .. } => Some(headroom_bytes),
        CgroupLimitHeadroom::Unbounded | CgroupLimitHeadroom::Unavailable(_) => None,
    };
    let soft_headroom_bytes = match report.cycle.cgroup_budget.soft_pressure_threshold() {
        CgroupLimitHeadroom::Finite { headroom_bytes, .. } => Some(headroom_bytes),
        CgroupLimitHeadroom::Unbounded | CgroupLimitHeadroom::Unavailable(_) => None,
    };
    let region_count = report.cycle.allostasis.regions.len();
    let changed_region_count = report
        .cycle
        .allostasis
        .regions
        .iter()
        .filter(|region| region.target_change != 0.0)
        .count();
    let mut evaluation_details = std::collections::BTreeMap::new();
    evaluation_details.insert(
        "cgroup_device_id".to_owned(),
        report.cycle.cgroup_budget.device_id().to_owned(),
    );
    evaluation_details.insert(
        "cgroup_current_bytes".to_owned(),
        current_bytes.map_or_else(|| "unknown".to_owned(), |value| value.to_string()),
    );
    evaluation_details.insert(
        "hard_headroom_bytes".to_owned(),
        hard_headroom_bytes.map_or_else(|| "unknown".to_owned(), |value| value.to_string()),
    );
    evaluation_details.insert(
        "soft_headroom_bytes".to_owned(),
        soft_headroom_bytes.map_or_else(|| "unknown".to_owned(), |value| value.to_string()),
    );
    evaluation_details.insert(
        "cgroup_temporal_fresh".to_owned(),
        cgroup_temporal.all_fresh().to_string(),
    );
    evaluation_details.insert(
        "cgroup_sequence_qualified".to_owned(),
        cgroup_temporal.is_sequence_qualified().to_string(),
    );
    evaluation_details.insert(
        "provider_report_consistent".to_owned(),
        provider_report_consistent.to_string(),
    );
    evaluation_details.insert(
        "evidence_provider_count".to_owned(),
        evidence_provider_ids.len().to_string(),
    );
    evaluation_details.insert(
        "cycle_rate_consistent".to_owned(),
        cycle_rate_consistent.to_string(),
    );
    evaluation_details.insert("provider_count".to_owned(), provider_count.to_string());
    evaluation_details.insert(
        "observation_count".to_owned(),
        observation_count.to_string(),
    );
    evaluation_details.insert(
        "qualified_observation_count".to_owned(),
        qualified_observation_count.to_string(),
    );
    evaluation_details.insert(
        "required_observation_count".to_owned(),
        required_observation_count.to_string(),
    );
    evaluation_details.insert(
        "required_qualified_observation_count".to_owned(),
        required_qualified_observation_count.to_string(),
    );
    evaluation_details.insert(
        "metabolic_eligible".to_owned(),
        metabolic_eligible.to_string(),
    );
    evaluation_details.insert(
        "resource_state".to_owned(),
        match state {
            AllostaticResourceState::Available => "available",
            AllostaticResourceState::Pressure => "pressure",
            AllostaticResourceState::Scarcity => "scarcity",
            AllostaticResourceState::Unknown(_) => "unknown",
        }
        .to_owned(),
    );
    evaluation_details.insert(
        "adaptation_rate_basis_points".to_owned(),
        rate_basis_points.to_string(),
    );
    evaluation_details.insert(
        "allostasis_region_count".to_owned(),
        region_count.to_string(),
    );
    evaluation_details.insert(
        "changed_region_count".to_owned(),
        changed_region_count.to_string(),
    );
    evaluation_details.insert(
        "clock_domain".to_owned(),
        collected.clock_domain.replace('@', ":"),
    );
    evaluation_details.insert(
        "clock_ticks_ns".to_owned(),
        collected.monotonic_ticks.to_string(),
    );
    evaluation_details.insert("reason".to_owned(), reason.clone());

    let decision_kind = match decision.outcome {
        GuardianOutcome::Permit => JournalEventKind::ActionPermitted,
        GuardianOutcome::Deny => JournalEventKind::ActionDenied,
        GuardianOutcome::RequireHuman => JournalEventKind::HumanApprovalRequired,
    };
    let events = vec![
        JournalEventInput {
            subject_id: cycle_id.to_owned(),
            correlation_id: Some(cycle_id.to_owned()),
            kind: JournalEventKind::ActionProposed,
            details: std::collections::BTreeMap::from([
                (
                    "action_kind".to_owned(),
                    "ba_temporal_shadow_evaluation".to_owned(),
                ),
                ("risk".to_owned(), "observational".to_owned()),
            ]),
        },
        JournalEventInput {
            subject_id: cycle_id.to_owned(),
            correlation_id: Some(cycle_id.to_owned()),
            kind: decision_kind,
            details: std::collections::BTreeMap::from([
                (
                    "outcome".to_owned(),
                    format!("{:?}", decision.outcome).to_lowercase(),
                ),
                (
                    "reason".to_owned(),
                    format!("{:?}", decision.reason).to_lowercase(),
                ),
                (
                    "effective_risk".to_owned(),
                    format!("{:?}", decision.effective_risk).to_lowercase(),
                ),
                ("policy_id".to_owned(), decision.policy_id.clone()),
                (
                    "policy_version".to_owned(),
                    decision.policy_version.to_string(),
                ),
            ]),
        },
        JournalEventInput {
            subject_id: cycle_id.to_owned(),
            correlation_id: Some(cycle_id.to_owned()),
            kind: JournalEventKind::AdaptationEvaluated,
            details: evaluation_details.clone(),
        },
        JournalEventInput {
            subject_id: cycle_id.to_owned(),
            correlation_id: Some(cycle_id.to_owned()),
            kind: if accepted {
                JournalEventKind::AdaptationAccepted
            } else {
                JournalEventKind::AdaptationRejected
            },
            details: evaluation_details,
        },
    ];
    let appended = journal
        .append_batch(ledger, events)
        .map_err(|error| ShadowAdaptiveCycleError::Journal(error.to_string()))?;
    let first = appended
        .first()
        .ok_or_else(|| ShadowAdaptiveCycleError::Journal("empty journal batch".to_owned()))?;
    let last = appended
        .last()
        .ok_or_else(|| ShadowAdaptiveCycleError::Journal("empty journal batch".to_owned()))?;

    Ok(ShadowAdaptiveCycleReceipt {
        cycle_id: cycle_id.to_owned(),
        cgroup_device_id: report.cycle.cgroup_budget.device_id().to_owned(),
        accepted_for_shadow_comparison: accepted,
        reason,
        provider_count,
        observation_count,
        qualified_observation_count,
        adaptation_rate_basis_points: rate_basis_points,
        journal_first_sequence: first.sequence,
        journal_last_sequence: last.sequence,
    })
}

/// Durable receipt for one developmental episode recorded in the K.BA Journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevelopmentalEpisodeJournalReceipt {
    pub episode_id: String,
    pub source_shadow_cycle_id: String,
    pub integrated_cycle_sequence: i64,
    pub first_sequence: i64,
    pub last_sequence: i64,
}

/// Errors returned while linking a developmental episode to accepted Shadow evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevelopmentalJournalError {
    InvalidIdentity(String),
    InvalidEpisode(String),
    IdentityMismatch,
    AcceptedShadowCycleMissing(String),
    IntegratedAdaptiveCycleMissing(String),
    DuplicateEpisode(String),
    Journal(String),
}

impl Display for DevelopmentalJournalError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for DevelopmentalJournalError {}

/// Persist a metadata-only developmental episode after finding both its accepted
/// Shadow source and integrated-cycle record in the same integrity-checked Journal.
///
/// This records an experimental result. It does not promote a phenotype,
/// mutate NeuralDNA/NeuralStem/BACKBONE, create a descendant, execute a
/// component or authorize runtime changes.
pub fn record_developmental_episode(
    ledger: &mut ExecutionLedger,
    journal: &DecisionJournal,
    identity: &DevelopmentalIdentityManifest,
    episode: &DevelopmentalEpisode,
) -> Result<DevelopmentalEpisodeJournalReceipt, DevelopmentalJournalError> {
    identity
        .validate()
        .map_err(|error| DevelopmentalJournalError::InvalidIdentity(error.to_string()))?;
    episode
        .validate()
        .map_err(|error| DevelopmentalJournalError::InvalidEpisode(error.to_string()))?;
    if identity.identity_id != episode.identity_id
        || identity.active_phenotype_snapshot_ref != episode.phenotype_snapshot_before
    {
        return Err(DevelopmentalJournalError::IdentityMismatch);
    }

    ledger
        .verify_integrity()
        .map_err(|error| DevelopmentalJournalError::Journal(error.to_string()))?;

    let mut after_sequence = 0_i64;
    let mut accepted_source_sequence = None;
    let mut integrated_cycle_sequence = None;
    let mut episode_already_recorded = false;
    loop {
        let page = journal
            .list_page(ledger, after_sequence, 100)
            .map_err(|error| DevelopmentalJournalError::Journal(error.to_string()))?;
        for event in &page.events {
            if event.payload.subject_id == episode.source_shadow_cycle_id
                && event.payload.kind == JournalEventKind::AdaptationAccepted
                && event.payload.details.get("reason").map(String::as_str)
                    == Some("shadow_candidate_accepted")
            {
                accepted_source_sequence.get_or_insert(event.sequence);
            }
            if event.payload.subject_id == episode.source_shadow_cycle_id
                && event.payload.kind == JournalEventKind::AdaptationEvaluated
                && event.payload.details.get("record_type").map(String::as_str)
                    == Some("integrated_adaptive_cycle")
                && event
                    .payload
                    .details
                    .get("shadow_cycle_id")
                    .map(String::as_str)
                    == Some(episode.source_shadow_cycle_id.as_str())
                && event.payload.details.get("source_kind").map(String::as_str)
                    == Some("live_linux_shadow_report")
                && event
                    .payload
                    .details
                    .get("component_executor_invoked")
                    .map(String::as_str)
                    == Some("false")
                && event
                    .payload
                    .details
                    .get("host_resource_mutations")
                    .map(String::as_str)
                    == Some("none")
                && event
                    .payload
                    .details
                    .get("dt_ns")
                    .and_then(|value| value.parse::<u128>().ok())
                    .map_or(false, |dt_ns| dt_ns > 0)
            {
                integrated_cycle_sequence.get_or_insert(event.sequence);
            }
            if event.payload.subject_id == episode.episode_id
                && event.payload.kind == JournalEventKind::AdaptationEvaluated
                && event.payload.details.get("record_type").map(String::as_str)
                    == Some("developmental_episode_recorded")
            {
                episode_already_recorded = true;
            }
        }
        match page.next_after_sequence {
            Some(next) => after_sequence = next,
            None => break,
        }
    }

    if episode_already_recorded {
        return Err(DevelopmentalJournalError::DuplicateEpisode(
            episode.episode_id.clone(),
        ));
    }

    let source_sequence = accepted_source_sequence.ok_or_else(|| {
        DevelopmentalJournalError::AcceptedShadowCycleMissing(
            episode.source_shadow_cycle_id.clone(),
        )
    })?;
    let integrated_sequence = integrated_cycle_sequence.ok_or_else(|| {
        DevelopmentalJournalError::IntegratedAdaptiveCycleMissing(
            episode.source_shadow_cycle_id.clone(),
        )
    })?;
    if integrated_sequence <= source_sequence {
        return Err(DevelopmentalJournalError::IntegratedAdaptiveCycleMissing(
            episode.source_shadow_cycle_id.clone(),
        ));
    }

    let evaluation = episode.connectome_evaluation;
    let mut candidate_details = std::collections::BTreeMap::new();
    candidate_details.insert(
        "record_type".to_owned(),
        "connectome_candidate_evaluated".to_owned(),
    );
    candidate_details.insert("episode_id".to_owned(), episode.episode_id.clone());
    candidate_details.insert("identity_id".to_owned(), episode.identity_id.clone());
    candidate_details.insert(
        "source_shadow_cycle_id".to_owned(),
        episode.source_shadow_cycle_id.clone(),
    );
    candidate_details.insert(
        "source_shadow_sequence".to_owned(),
        source_sequence.to_string(),
    );
    candidate_details.insert(
        "integrated_cycle_sequence".to_owned(),
        integrated_sequence.to_string(),
    );
    candidate_details.insert(
        "connectome_base_revision".to_owned(),
        evaluation.base_revision.to_string(),
    );
    candidate_details.insert(
        "connectome_candidate_revision".to_owned(),
        evaluation.candidate_revision.to_string(),
    );
    candidate_details.insert(
        "plasticity_decision".to_owned(),
        format!("{:?}", evaluation.decision).to_lowercase(),
    );
    candidate_details.insert(
        "training_case_count".to_owned(),
        evaluation.training_case_count.to_string(),
    );
    candidate_details.insert(
        "validation_case_count".to_owned(),
        evaluation.validation.case_count.to_string(),
    );
    candidate_details.insert(
        "baseline_mean_squared_error".to_owned(),
        evaluation.baseline.mean_squared_error.to_string(),
    );
    candidate_details.insert(
        "candidate_mean_squared_error".to_owned(),
        evaluation.validation.mean_squared_error.to_string(),
    );
    candidate_details.insert(
        "baseline_worst_case_squared_error".to_owned(),
        evaluation.baseline.worst_case_squared_error.to_string(),
    );
    candidate_details.insert(
        "candidate_worst_case_squared_error".to_owned(),
        evaluation.validation.worst_case_squared_error.to_string(),
    );
    candidate_details.insert(
        "mean_error_improvement".to_owned(),
        evaluation.mean_error_improvement.to_string(),
    );
    candidate_details.insert(
        "worst_case_regression".to_owned(),
        evaluation.worst_case_regression.to_string(),
    );
    candidate_details.insert(
        "minimum_mean_error_improvement".to_owned(),
        evaluation.minimum_mean_error_improvement.to_string(),
    );
    candidate_details.insert(
        "maximum_worst_case_regression".to_owned(),
        evaluation.maximum_worst_case_regression.to_string(),
    );

    // Keep the two journal records complementary instead of duplicating all
    // connectome metrics in the episode record. Journal metadata has a strict
    // 32-entry limit; the candidate event above owns the evaluation metrics,
    // while this event owns developmental identity and snapshot provenance.
    let mut episode_details = std::collections::BTreeMap::new();
    episode_details.insert(
        "record_type".to_owned(),
        "developmental_episode_recorded".to_owned(),
    );
    episode_details.insert("episode_id".to_owned(), episode.episode_id.clone());
    episode_details.insert("identity_id".to_owned(), episode.identity_id.clone());
    episode_details.insert(
        "source_shadow_cycle_id".to_owned(),
        episode.source_shadow_cycle_id.clone(),
    );
    episode_details.insert(
        "source_shadow_sequence".to_owned(),
        source_sequence.to_string(),
    );
    episode_details.insert(
        "integrated_cycle_sequence".to_owned(),
        integrated_sequence.to_string(),
    );
    episode_details.insert(
        "adaptive_cycle_tick".to_owned(),
        episode.adaptive_cycle_tick.to_string(),
    );
    episode_details.insert(
        "phenotype_snapshot_before".to_owned(),
        episode.phenotype_snapshot_before.clone(),
    );
    episode_details.insert(
        "phenotype_snapshot_candidate".to_owned(),
        episode.phenotype_snapshot_candidate.clone(),
    );
    episode_details.insert("active_phenotype_promoted".to_owned(), "false".to_owned());
    episode_details.insert("hereditary_state_mutated".to_owned(), "false".to_owned());

    for pillar in [
        DevelopmentalPillar::NeuralDna,
        DevelopmentalPillar::NeuralStem,
        DevelopmentalPillar::Backbone,
    ] {
        let reference = identity.pillar(pillar).ok_or_else(|| {
            DevelopmentalJournalError::InvalidIdentity(format!("missing pillar {pillar:?}"))
        })?;
        let prefix = format!("pillar_{:?}", pillar).to_lowercase();
        episode_details.insert(
            format!("{prefix}_maturity"),
            format!("{:?}", reference.maturity).to_lowercase(),
        );
        episode_details.insert(format!("{prefix}_revision"), reference.revision.clone());
        episode_details.insert(format!("{prefix}_source_ref"), reference.source_ref.clone());
        if let Some(digest) = &reference.content_sha256 {
            // The Ledger intentionally rejects metadata keys containing
            // "content"; retain the SHA-256 provenance under a policy-safe key.
            episode_details.insert(format!("{prefix}_sha256"), digest.clone());
        }
        if let Some(validation_ref) = &reference.validation_ref {
            episode_details.insert(format!("{prefix}_validation_ref"), validation_ref.clone());
        }
    }

    let appended = journal
        .append_batch(
            ledger,
            vec![
                JournalEventInput {
                    subject_id: episode.episode_id.clone(),
                    correlation_id: Some(episode.source_shadow_cycle_id.clone()),
                    kind: JournalEventKind::AdaptationEvaluated,
                    details: candidate_details,
                },
                JournalEventInput {
                    subject_id: episode.episode_id.clone(),
                    correlation_id: Some(episode.source_shadow_cycle_id.clone()),
                    kind: JournalEventKind::AdaptationEvaluated,
                    details: episode_details,
                },
            ],
        )
        .map_err(|error| DevelopmentalJournalError::Journal(error.to_string()))?;

    ledger
        .verify_integrity()
        .map_err(|error| DevelopmentalJournalError::Journal(error.to_string()))?;

    let first = appended
        .first()
        .ok_or_else(|| DevelopmentalJournalError::Journal("empty journal batch".to_owned()))?;
    let last = appended
        .last()
        .ok_or_else(|| DevelopmentalJournalError::Journal("empty journal batch".to_owned()))?;

    Ok(DevelopmentalEpisodeJournalReceipt {
        episode_id: episode.episode_id.clone(),
        source_shadow_cycle_id: episode.source_shadow_cycle_id.clone(),
        integrated_cycle_sequence: integrated_sequence,
        first_sequence: first.sequence,
        last_sequence: last.sequence,
    })
}

/// Provider-scoped monotonic identity for one validated cgroup evidence sample.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CgroupEvidenceEpoch {
    pub provider_id: String,
    pub device_id: String,
    pub clock_domain: String,
    pub monotonic_ticks: u128,
}

/// Rejects duplicate, replayed or out-of-order cgroup samples within one
/// coordinator lifetime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceEpochError {
    InvalidDeviceIdentity,
    MissingObservation(String),
    MissingSampleTime(String),
    InvalidSampleTime(String),
    ProviderMismatch,
    ClockDomainMismatch,
    SampleTickMismatch,
    ProviderChanged {
        previous: String,
        current: String,
    },
    DeviceChanged {
        previous: String,
        current: String,
    },
    ClockDomainChanged {
        previous: String,
        current: String,
    },
    NonMonotonicSample {
        previous_tick: u128,
        current_tick: u128,
    },
}

impl Display for ResourceEpochError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ResourceEpochError {}

/// Successful runtime update plus the exact source epoch and admission evidence.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeResourceRefreshReceipt {
    pub epoch: CgroupEvidenceEpoch,
    pub cgroup_budget: CgroupMemoryBudget,
    pub evidence: MemoryAdmissionEvidence,
}

/// Complete, caller-owned inputs for one atomic resource refresh.
///
/// All references must describe one coherent collection cycle. The Bridge validates
/// cgroup identity, temporal compatibility, freshness and per-stream sequence before
/// changing the K.BA resource state.
pub struct ResourceRefreshInput<'a> {
    pub base_snapshot: &'a ResourceSnapshot,
    pub requested_budget: &'a ResourceBudget,
    pub composition: &'a SelfModelComposition,
    pub policy: &'a MetabolicBudgetPolicy,
    pub reference: &'a TemporalReference,
    pub freshness: &'a CgroupBudgetFreshnessPolicy,
    pub expected_cgroup_device_id: &'a str,
}

/// Stateful guard for ordered resource refreshes of one K.BA runtime/cgroup.
///
/// The per-stream sequence guard is owned here rather than passed by callers,
/// preventing each refresh from accidentally starting with an empty replay history.
/// The coordinator does not poll sensors. It derives the budget through the
/// Phase 5.3 temporal builder, requiring all current/hard/soft observations to
/// be Fresh under caller-supplied policy and sequence-qualified in one provider,
/// cgroup identity, clock domain and sample epoch. Only after atomic runtime
/// replacement does it commit the sequence and epoch guards. Calls for one
/// runtime must be serialized; the coordinator is not a sensor or scheduler.
///
/// A new coordinator has no replay history. After a provider/process restart
/// changes the clock domain, call `reset_after_source_restart` only after the
/// caller has independently confirmed the source restart and is ready to
/// establish a new monotonic epoch baseline.
#[derive(Debug, Clone, Default)]
pub struct ResourceRefreshCoordinator {
    last_epoch: Option<CgroupEvidenceEpoch>,
    sequence_guard: TemporalSequenceGuard,
}

impl ResourceRefreshCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn last_epoch(&self) -> Option<&CgroupEvidenceEpoch> {
        self.last_epoch.as_ref()
    }

    /// Explicitly discard the prior monotonic baseline after a confirmed source restart.
    pub fn reset_after_source_restart(&mut self) -> Option<CgroupEvidenceEpoch> {
        let previous = self.last_epoch.take();
        self.sequence_guard = TemporalSequenceGuard::default();
        previous
    }

    /// Derive and install a non-regressing epoch; equal ticks require a newer provider sequence.
    ///
    /// The epoch baseline is committed only after BA Core derivation, bridge
    /// admission and K.BA runtime replacement all succeed. Any error leaves
    /// both the runtime resource state and this coordinator's last accepted
    /// epoch unchanged.
    pub fn refresh_from_composition(
        &mut self,
        runtime: &mut CognitiveRuntime,
        input: ResourceRefreshInput<'_>,
    ) -> Result<RuntimeResourceRefreshReceipt, RuntimeResourceRefreshError> {
        let ResourceRefreshInput {
            base_snapshot,
            requested_budget,
            composition,
            policy,
            reference,
            freshness,
            expected_cgroup_device_id,
        } = input;

        // Validate the shared provider/device/clock/sample identity before deriving
        // any budget. This also rejects missing cgroup evidence.
        let epoch = cgroup_evidence_epoch(composition, expected_cgroup_device_id)
            .map_err(RuntimeResourceRefreshError::EvidenceEpoch)?;
        self.ensure_newer_epoch(&epoch)
            .map_err(RuntimeResourceRefreshError::EvidenceEpoch)?;

        // Work on a candidate copy. Stale, mixed, replayed or rejected evidence
        // must not advance the coordinator's accepted sequence state.
        let mut candidate_sequence_guard = self.sequence_guard.clone();
        let cgroup = advisory_cgroup_memory_budget_with_temporal_sequence(
            composition,
            expected_cgroup_device_id,
            policy,
            reference,
            freshness,
            &mut candidate_sequence_guard,
        )
        .map_err(RuntimeResourceRefreshError::BudgetDerivation)?;

        let temporal_assessment = cgroup.temporal_assessment();
        if !temporal_assessment.all_fresh() || !temporal_assessment.is_sequence_qualified() {
            return Err(RuntimeResourceRefreshError::Admission(
                MemoryAdmissionError::TemporalEvidenceUnqualified {
                    assessment: temporal_assessment,
                },
            ));
        }

        // This performs complete admission first, then atomically installs only
        // the logical snapshot/budget. It does not mutate the cognitive network.
        let evidence = refresh_optional_evolution_runtime(
            runtime,
            base_snapshot,
            requested_budget,
            &cgroup,
            expected_cgroup_device_id,
        )?;

        // Commit both replay baselines only after successful runtime replacement.
        self.last_epoch = Some(epoch.clone());
        self.sequence_guard = candidate_sequence_guard;
        Ok(RuntimeResourceRefreshReceipt {
            epoch,
            cgroup_budget: cgroup,
            evidence,
        })
    }

    fn ensure_newer_epoch(
        &self,
        candidate: &CgroupEvidenceEpoch,
    ) -> Result<(), ResourceEpochError> {
        let Some(previous) = &self.last_epoch else {
            return Ok(());
        };
        if candidate.provider_id != previous.provider_id {
            return Err(ResourceEpochError::ProviderChanged {
                previous: previous.provider_id.clone(),
                current: candidate.provider_id.clone(),
            });
        }
        if candidate.device_id != previous.device_id {
            return Err(ResourceEpochError::DeviceChanged {
                previous: previous.device_id.clone(),
                current: candidate.device_id.clone(),
            });
        }
        if candidate.clock_domain != previous.clock_domain {
            return Err(ResourceEpochError::ClockDomainChanged {
                previous: previous.clock_domain.clone(),
                current: candidate.clock_domain.clone(),
            });
        }
        // Equal clock ticks are allowed only because the per-stream sequence
        // guard above independently proves a strictly newer provider sequence.
        if candidate.monotonic_ticks < previous.monotonic_ticks {
            return Err(ResourceEpochError::NonMonotonicSample {
                previous_tick: previous.monotonic_ticks,
                current_tick: candidate.monotonic_ticks,
            });
        }
        Ok(())
    }
}

fn cgroup_evidence_epoch(
    composition: &SelfModelComposition,
    expected_device_id: &str,
) -> Result<CgroupEvidenceEpoch, ResourceEpochError> {
    if expected_device_id.trim().is_empty() {
        return Err(ResourceEpochError::InvalidDeviceIdentity);
    }

    let required = [
        (MetricKind::CgroupMemoryCurrent, "CgroupMemoryCurrent"),
        (MetricKind::CgroupMemoryLimit, "CgroupMemoryLimit"),
        (MetricKind::CgroupMemoryHigh, "CgroupMemoryHigh"),
    ];
    let mut epoch: Option<CgroupEvidenceEpoch> = None;

    for (metric, label) in required {
        let observation = composition
            .find(metric, MetricScope::Cgroup, Some(expected_device_id))
            .ok_or_else(|| ResourceEpochError::MissingObservation(label.to_owned()))?;
        let sampled_at = observation
            .sampled_at
            .as_ref()
            .ok_or_else(|| ResourceEpochError::MissingSampleTime(label.to_owned()))?;
        sampled_at
            .validate()
            .map_err(|_| ResourceEpochError::InvalidSampleTime(label.to_owned()))?;

        if let Some(current) = &epoch {
            if observation.provider_id != current.provider_id {
                return Err(ResourceEpochError::ProviderMismatch);
            }
            if sampled_at.clock_domain != current.clock_domain {
                return Err(ResourceEpochError::ClockDomainMismatch);
            }
            if sampled_at.monotonic_ticks != current.monotonic_ticks {
                return Err(ResourceEpochError::SampleTickMismatch);
            }
        } else {
            epoch = Some(CgroupEvidenceEpoch {
                provider_id: observation.provider_id.clone(),
                device_id: expected_device_id.to_owned(),
                clock_domain: sampled_at.clock_domain.clone(),
                monotonic_ticks: sampled_at.monotonic_ticks,
            });
        }
    }

    epoch.ok_or(ResourceEpochError::MissingObservation(
        "cgroup evidence set".to_owned(),
    ))
}
