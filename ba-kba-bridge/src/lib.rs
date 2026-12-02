// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only
//! Typed, advisory-only memory admission bridge from BA Core to K.BA.
//!
//! The bridge does not collect telemetry. Callers must first obtain a validated
//! BA Core CgroupMemoryBudget from a SelfModelComposition. Only the RAM dimension
//! is reduced; CPU/GPU/NPU values are never inferred from memory measurements.

use ba_core::cgroup_memory_budget::{
    advisory_cgroup_memory_budget_with_temporal_sequence, CgroupBudgetFreshnessPolicy,
    CgroupBudgetTemporalAssessment, CgroupBudgetUnavailableReason, CgroupCurrentState,
    CgroupLimitHeadroom, CgroupMemoryBudget,
};
use ba_core::hardware_telemetry::{MetricKind, MetricScope};
use ba_core::metabolic_model::{
    BudgetEnforcement, EvidenceQuality, MetabolicBudgetPolicy, SelfModelComposition, SelfModelError,
};
use ba_core::temporal_regulation::{TemporalReference, TemporalSequenceGuard};
use kba_cognitive_runtime::{
    CognitiveRuntime, ResourceBudget, ResourceError, ResourceSnapshot, RuntimeError,
};
use std::fmt::{Display, Formatter};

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
