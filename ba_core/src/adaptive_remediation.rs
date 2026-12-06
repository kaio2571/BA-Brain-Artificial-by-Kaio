// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Pure, caller-owned Adaptive Remediation decision logic for Brain Artificial.
//!
//! Phase 5.5 deliberately has no actuator boundary. This module evaluates
//! evidence and creates typed shadow proposals only. It does not open files,
//! spawn processes, signal tasks, schedule work, or change host configuration.
//!
//! Target identity and delegated-scope fields are caller-supplied declarations.
//! They are useful for binding shadow evidence, but are not kernel attestations
//! and must never be treated as execution authorization.

use crate::cgroup_memory_budget::{CgroupCurrentState, CgroupLimitHeadroom, CgroupMemoryBudget};
use crate::hardware_telemetry::{
    MetricKind, MetricObservation, MetricScope, MetricUnit, ObservationStatus, SampleTime,
};
use crate::metabolic_model::{BudgetEnforcement, SelfModelComposition};
use crate::temporal_regulation::{
    assess_observation_with_policy, assess_sample, FreshnessPolicy, TemporalAssessment,
    TemporalReference,
};

const MAX_EXACT_F64_INTEGER: u64 = 1_u64 << 53;

/// Owner-declared workload category. Unknown is the mandatory default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkloadProfile {
    InteractiveCritical,
    BackgroundPreemptible,
    BatchRestartSafe,
    Unknown,
}

/// Caller-supplied target identity used to bind a profile to telemetry.
///
/// The diagnostic path is not an identity and is never used to resolve a
/// filesystem object. Immutable fields must be collected by a trusted host
/// adapter before a later phase can rely on them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CgroupTargetIdentity {
    pub boot_id: String,
    pub time_namespace_id: String,
    pub cgroup_mount_id: u64,
    pub cgroup_device_major: u32,
    pub cgroup_device_minor: u32,
    pub cgroup_inode: u64,
    pub diagnostic_path: String,
    /// Must match the device identifier used by the telemetry provider.
    pub telemetry_device_id: String,
    /// Operator declaration that this is a delegated non-root target.
    /// This is not independently verified by Phase 5.5.
    pub delegated_non_root: bool,
}

impl CgroupTargetIdentity {
    /// Verify that a temporal reference belongs to this exact Linux boot and
    /// time namespace. The process token remains part of the domain epoch.
    pub fn validate_temporal_reference(
        &self,
        reference: &TemporalReference,
    ) -> Result<(), AbstentionReason> {
        validate_target_clock_identity(self, reference)
    }

    fn validate(&self) -> Result<(), AbstentionReason> {
        if self.boot_id.trim().is_empty()
            || self.time_namespace_id.trim().is_empty()
            || self.cgroup_mount_id == 0
            || self.cgroup_inode == 0
            || self.telemetry_device_id.trim().is_empty()
            || !self.diagnostic_path.starts_with('/')
            || self.diagnostic_path == "/"
        {
            return Err(AbstentionReason::InvalidTargetIdentity);
        }
        if !self.delegated_non_root {
            return Err(AbstentionReason::TargetNotDeclaredDelegatedNonRoot);
        }
        Ok(())
    }
}

/// A workload declaration tied to one exact target identity.
///
/// Known profiles require a non-empty owner identifier and a non-zero
/// declaration version. A missing declaration must be represented as Unknown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkloadProfileDeclaration {
    pub profile: WorkloadProfile,
    pub owner_id: Option<String>,
    /// Exact provider identifier authorized by this owner declaration.
    pub application_provider_id: String,
    pub declaration_version: u32,
    pub target: CgroupTargetIdentity,
}

impl WorkloadProfileDeclaration {
    fn validate(&self) -> Result<(), AbstentionReason> {
        self.target.validate()?;
        if self.profile == WorkloadProfile::Unknown {
            return Err(AbstentionReason::UnknownWorkloadProfile);
        }
        if self
            .owner_id
            .as_ref()
            .map_or(true, |owner| owner.trim().is_empty())
            || self.application_provider_id.trim().is_empty()
            || self.declaration_version == 0
        {
            return Err(AbstentionReason::MissingWorkloadOwnerDeclaration);
        }
        match self.profile {
            WorkloadProfile::BackgroundPreemptible | WorkloadProfile::BatchRestartSafe => Ok(()),
            WorkloadProfile::InteractiveCritical => {
                Err(AbstentionReason::ProfileNotEligibleForInitialMemoryStrategy)
            }
            WorkloadProfile::Unknown => Err(AbstentionReason::UnknownWorkloadProfile),
        }
    }
}

/// Caller-owned in-memory registry. An absent target resolves to Unknown;
/// registration is versioned and cannot silently change declaration ownership.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkloadProfileRegistry {
    declarations: Vec<WorkloadProfileDeclaration>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkloadProfileRegistryError {
    InvalidTargetIdentity,
    UnknownProfilesAreImplicit,
    MissingOwnerDeclaration,
    OwnerConflict,
    StaleDeclarationVersion,
}

impl WorkloadProfileRegistry {
    pub fn register(
        &mut self,
        declaration: WorkloadProfileDeclaration,
    ) -> Result<(), WorkloadProfileRegistryError> {
        declaration
            .target
            .validate()
            .map_err(|_| WorkloadProfileRegistryError::InvalidTargetIdentity)?;
        if declaration.profile == WorkloadProfile::Unknown {
            return Err(WorkloadProfileRegistryError::UnknownProfilesAreImplicit);
        }
        let owner = declaration
            .owner_id
            .as_ref()
            .filter(|owner| !owner.trim().is_empty())
            .ok_or(WorkloadProfileRegistryError::MissingOwnerDeclaration)?;
        if declaration.declaration_version == 0
            || declaration.application_provider_id.trim().is_empty()
        {
            return Err(WorkloadProfileRegistryError::MissingOwnerDeclaration);
        }
        if let Some(existing) = self
            .declarations
            .iter_mut()
            .find(|existing| existing.target == declaration.target)
        {
            if existing.owner_id.as_deref() != Some(owner.as_str()) {
                return Err(WorkloadProfileRegistryError::OwnerConflict);
            }
            if declaration.declaration_version <= existing.declaration_version {
                return Err(WorkloadProfileRegistryError::StaleDeclarationVersion);
            }
            *existing = declaration;
        } else {
            self.declarations.push(declaration);
        }
        Ok(())
    }

    pub fn resolve(&self, target: &CgroupTargetIdentity) -> Option<&WorkloadProfileDeclaration> {
        self.declarations
            .iter()
            .find(|declaration| declaration.target == *target)
    }

    pub fn resolve_or_unknown(&self, target: &CgroupTargetIdentity) -> WorkloadProfileDeclaration {
        self.resolve(target)
            .cloned()
            .unwrap_or_else(|| WorkloadProfileDeclaration {
                profile: WorkloadProfile::Unknown,
                owner_id: None,
                application_provider_id: String::new(),
                declaration_version: 0,
                target: target.clone(),
            })
    }

    pub fn len(&self) -> usize {
        self.declarations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.declarations.is_empty()
    }
}

/// Application-level performance sample supplied by the workload owner/runtime.
///
/// The sequence is provider-owned and must equal SampleTime.sequence. The
/// metrics are deliberately separate from host/cgroup telemetry.
#[derive(Clone, Debug, PartialEq)]
pub struct ApplicationPerformanceSnapshot {
    pub provider_id: String,
    /// Owner and declaration version that authorized this instrumented stream.
    pub workload_owner_id: String,
    pub workload_declaration_version: u32,
    /// Stable cgroup telemetry identity to which the application metrics belong.
    pub target_telemetry_device_id: String,
    pub sample_time: SampleTime,
    pub sequence: u64,
    pub window_duration_ns: u64,
    pub p99_latency_ms: f64,
    pub throughput_per_second: f64,
    pub error_fraction: f64,
}

impl ApplicationPerformanceSnapshot {
    fn validate(&self) -> Result<(), AbstentionReason> {
        if self.provider_id.trim().is_empty()
            || self.workload_owner_id.trim().is_empty()
            || self.workload_declaration_version == 0
            || self.target_telemetry_device_id.trim().is_empty()
            || self.window_duration_ns == 0
            || self.sequence == 0
            || self.sample_time.validate().is_err()
            || self.sample_time.sequence != Some(self.sequence)
            || !self.p99_latency_ms.is_finite()
            || self.p99_latency_ms <= 0.0
            || !self.throughput_per_second.is_finite()
            || self.throughput_per_second <= 0.0
            || !self.error_fraction.is_finite()
            || !(0.0..=1.0).contains(&self.error_fraction)
        {
            return Err(AbstentionReason::InvalidApplicationPerformanceEvidence);
        }
        Ok(())
    }
}

/// Explicit policy for the first memory-pressure shadow hypothesis.
///
/// This policy cannot authorize execution. It only limits the size and
/// lifetime proposed in an auditable shadow record.
#[derive(Clone, Debug, PartialEq)]
pub struct AdaptiveRemediationPolicy {
    pub policy_id: String,
    pub version: u32,
    pub freshness: FreshnessPolicy,
    pub maximum_cross_source_skew_ns: u64,
    pub minimum_memory_pressure_some_fraction: f64,
    pub maximum_p99_latency_ms: f64,
    pub minimum_throughput_per_second: f64,
    pub maximum_error_fraction: f64,
    pub maximum_memory_high_increase_bytes: u64,
    pub minimum_hard_headroom_after_proposal_bytes: u64,
    pub maximum_proposal_duration_ms: u64,
    /// Persisted by the caller; rejects replayed application snapshots.
    pub last_accepted_application_sequence: u64,
}

impl AdaptiveRemediationPolicy {
    pub fn validate(&self) -> Result<(), DecisionEngineError> {
        if self.policy_id.trim().is_empty() || self.version == 0 {
            return Err(DecisionEngineError::InvalidPolicy("policy_identity"));
        }
        if self.freshness.validate().is_err() {
            return Err(DecisionEngineError::InvalidPolicy("freshness"));
        }
        if self.maximum_cross_source_skew_ns == 0
            || !self.minimum_memory_pressure_some_fraction.is_finite()
            || !(0.0..=1.0).contains(&self.minimum_memory_pressure_some_fraction)
            || !self.maximum_p99_latency_ms.is_finite()
            || self.maximum_p99_latency_ms <= 0.0
            || !self.minimum_throughput_per_second.is_finite()
            || self.minimum_throughput_per_second <= 0.0
            || !self.maximum_error_fraction.is_finite()
            || !(0.0..=1.0).contains(&self.maximum_error_fraction)
            || self.maximum_memory_high_increase_bytes == 0
            || self.minimum_hard_headroom_after_proposal_bytes == 0
            || self.maximum_proposal_duration_ms == 0
        {
            return Err(DecisionEngineError::InvalidPolicy("policy_bounds"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionMode {
    Shadow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowDecisionStatus {
    EligibleForShadowEvaluation,
    Abstained,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AbstentionReason {
    InvalidTargetIdentity,
    TargetNotDeclaredDelegatedNonRoot,
    TargetTelemetryIdentityMismatch,
    TargetBootEpochMismatch,
    TargetTimeNamespaceMismatch,
    TargetClockSourceMismatch,
    UnknownWorkloadProfile,
    MissingWorkloadOwnerDeclaration,
    ProfileNotEligibleForInitialMemoryStrategy,
    CgroupBudgetNotTemporallyQualified,
    CgroupBudgetNotAdvisory,
    MissingCgroupObservation(MetricKind),
    InvalidCgroupObservation(MetricKind),
    CgroupObservationNotFresh(MetricKind),
    CgroupObservationSequenceMissing(MetricKind),
    CgroupObservationProvenanceMismatch,
    BudgetObservationMismatch,
    HardLimitUnavailableOrUnbounded,
    ExistingHardLimitExceeded,
    NoFiniteSoftPressureEvidence,
    MemoryUsageNotAboveHigh,
    MemoryPressureBelowPolicy,
    InvalidApplicationPerformanceEvidence,
    ApplicationClockDomainMismatch,
    ApplicationEvidenceNotFresh,
    ApplicationEvidenceSequenceReplay,
    CrossSourceSkewExceeded,
    ApplicationPerformanceGuardrailExceeded,
    ApplicationThroughputBelowPolicy,
    ApplicationProviderMismatch,
    ApplicationWorkloadOwnerMismatch,
    ApplicationWorkloadTargetMismatch,
    ApplicationWorkloadDeclarationVersionMismatch,
    ApplicationWindowDoesNotCoverCgroupEvidence,
    NoSafeMemoryHighProposal,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecisionEngineError {
    InvalidPolicy(&'static str),
    InvalidDecisionIdentity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShadowHypothesis {
    MayReduceMemoryHighReclaimThrottling,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShadowRisk {
    MayIncreaseCgroupMemoryConsumption,
    MayReduceRemainingHardLimitHeadroom,
    MayIncreasePressureAtAncestorCgroups,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShadowOperation {
    /// A diagnostic candidate that makes no host or workload change.
    ContinueObserving,
    /// Typed proposal only; it is not an executable command or file operation.
    RaiseMemoryHigh { proposed_value_bytes: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowCandidate {
    pub candidate_id: String,
    pub operation: ShadowOperation,
    pub hypothesis: ShadowHypothesis,
    pub risks: Vec<ShadowRisk>,
    pub maximum_duration_ms: u64,
    pub evidence_ids: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceKind {
    CgroupTelemetry,
    ApplicationPerformance,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceReference {
    pub id: String,
    pub kind: EvidenceKind,
    pub provider_id: String,
    pub metric: Option<MetricKind>,
    pub scope: MetricScope,
    pub device_id: Option<String>,
    pub sample_time: SampleTime,
    pub temporal_assessment: TemporalAssessment,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MemoryPressureDiagnosis {
    pub current_bytes: u64,
    pub memory_high_bytes: u64,
    pub memory_max_bytes: u64,
    pub memory_pressure_some_fraction: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowDecisionRecord {
    pub decision_id: String,
    pub run_id: String,
    pub policy_id: String,
    pub policy_version: u32,
    pub target: CgroupTargetIdentity,
    pub workload_profile: WorkloadProfile,
    pub workload_owner_id: Option<String>,
    pub execution_mode: ExecutionMode,
    pub action_applied: bool,
    pub status: ShadowDecisionStatus,
    pub abstention_reason: Option<AbstentionReason>,
    pub diagnosis: Option<MemoryPressureDiagnosis>,
    pub application_performance: Option<ApplicationPerformanceSnapshot>,
    pub candidate: Option<ShadowCandidate>,
    pub evidence: Vec<EvidenceReference>,
}

/// Borrowed inputs keep this evaluator deterministic and caller-owned.
pub struct ShadowDecisionRequest<'a> {
    pub decision_id: &'a str,
    pub run_id: &'a str,
    pub profile_registry: &'a WorkloadProfileRegistry,
    pub target: &'a CgroupTargetIdentity,
    pub self_model: &'a SelfModelComposition,
    pub cgroup_budget: &'a CgroupMemoryBudget,
    pub application_performance: &'a ApplicationPerformanceSnapshot,
    pub temporal_reference: &'a TemporalReference,
    pub policy: &'a AdaptiveRemediationPolicy,
}

/// Pure decision evaluator. It has no host-facing or actuator dependencies.
pub struct AdaptiveRemediationDecisionEngine;

impl AdaptiveRemediationDecisionEngine {
    pub fn evaluate(
        request: ShadowDecisionRequest<'_>,
    ) -> Result<ShadowDecisionRecord, DecisionEngineError> {
        request.policy.validate()?;
        if request.decision_id.trim().is_empty() || request.run_id.trim().is_empty() {
            return Err(DecisionEngineError::InvalidDecisionIdentity);
        }

        let resolved_profile = request.profile_registry.resolve_or_unknown(request.target);
        let mut record = ShadowDecisionRecord {
            decision_id: request.decision_id.to_owned(),
            run_id: request.run_id.to_owned(),
            policy_id: request.policy.policy_id.clone(),
            policy_version: request.policy.version,
            target: request.target.clone(),
            workload_profile: resolved_profile.profile,
            workload_owner_id: resolved_profile.owner_id.clone(),
            execution_mode: ExecutionMode::Shadow,
            action_applied: false,
            status: ShadowDecisionStatus::Abstained,
            abstention_reason: None,
            diagnosis: None,
            application_performance: None,
            candidate: None,
            evidence: Vec::new(),
        };

        if let Err(reason) = resolved_profile.validate() {
            return Ok(abstain(record, reason));
        }
        if let Err(reason) = resolved_profile
            .target
            .validate_temporal_reference(request.temporal_reference)
        {
            return Ok(abstain(record, reason));
        }
        if resolved_profile.target.telemetry_device_id != request.cgroup_budget.device_id() {
            return Ok(abstain(
                record,
                AbstentionReason::TargetTelemetryIdentityMismatch,
            ));
        }

        let temporal = request.cgroup_budget.temporal_assessment();
        if request.cgroup_budget.enforcement() != BudgetEnforcement::AdvisoryOnly
            || !temporal.all_fresh()
            || !temporal.is_sequence_qualified()
        {
            return Ok(abstain(
                record,
                AbstentionReason::CgroupBudgetNotTemporallyQualified,
            ));
        }

        let current_observation = match find_qualified_cgroup_observation(
            request.self_model,
            MetricKind::CgroupMemoryCurrent,
            &resolved_profile.target.telemetry_device_id,
            request.temporal_reference,
            request.policy,
            None,
        ) {
            Ok(observation) => observation,
            Err(reason) => return Ok(abstain(record, reason)),
        };
        let current_sample = current_observation
            .sampled_at
            .as_ref()
            .expect("qualified observations always carry sample time");
        let provider_id = current_observation.provider_id.as_str();

        let high_observation = match find_qualified_cgroup_observation(
            request.self_model,
            MetricKind::CgroupMemoryHigh,
            &resolved_profile.target.telemetry_device_id,
            request.temporal_reference,
            request.policy,
            Some((provider_id, current_sample)),
        ) {
            Ok(observation) => observation,
            Err(reason) => return Ok(abstain(record, reason)),
        };
        let max_observation = match find_qualified_cgroup_observation(
            request.self_model,
            MetricKind::CgroupMemoryLimit,
            &resolved_profile.target.telemetry_device_id,
            request.temporal_reference,
            request.policy,
            Some((provider_id, current_sample)),
        ) {
            Ok(observation) => observation,
            Err(reason) => return Ok(abstain(record, reason)),
        };
        if max_observation.status == ObservationStatus::Unbounded {
            return Ok(abstain(
                record,
                AbstentionReason::HardLimitUnavailableOrUnbounded,
            ));
        }
        if high_observation.status == ObservationStatus::Unbounded {
            return Ok(abstain(
                record,
                AbstentionReason::NoFiniteSoftPressureEvidence,
            ));
        }

        let pressure_observation = match find_qualified_cgroup_observation(
            request.self_model,
            MetricKind::CgroupMemoryPressureSome,
            &resolved_profile.target.telemetry_device_id,
            request.temporal_reference,
            request.policy,
            Some((provider_id, current_sample)),
        ) {
            Ok(observation) => observation,
            Err(reason) => return Ok(abstain(record, reason)),
        };

        let current_bytes = match exact_u64(current_observation) {
            Some(value) => value,
            None => {
                return Ok(abstain(
                    record,
                    AbstentionReason::InvalidCgroupObservation(MetricKind::CgroupMemoryCurrent),
                ))
            }
        };
        let high_bytes = match exact_u64(high_observation) {
            Some(value) => value,
            None => {
                return Ok(abstain(
                    record,
                    AbstentionReason::InvalidCgroupObservation(MetricKind::CgroupMemoryHigh),
                ))
            }
        };
        let max_bytes = match exact_u64(max_observation) {
            Some(value) => value,
            None => {
                return Ok(abstain(
                    record,
                    AbstentionReason::InvalidCgroupObservation(MetricKind::CgroupMemoryLimit),
                ))
            }
        };
        let pressure_fraction = match pressure_observation.value {
            Some(value)
                if value.is_finite()
                    && (0.0..=1.0).contains(&value)
                    && pressure_observation.unit == MetricUnit::Fraction =>
            {
                value
            }
            _ => {
                return Ok(abstain(
                    record,
                    AbstentionReason::InvalidCgroupObservation(
                        MetricKind::CgroupMemoryPressureSome,
                    ),
                ))
            }
        };

        record.evidence.extend([
            evidence_from_observation(
                current_observation,
                request.temporal_reference,
                request.policy.freshness,
            ),
            evidence_from_observation(
                high_observation,
                request.temporal_reference,
                request.policy.freshness,
            ),
            evidence_from_observation(
                max_observation,
                request.temporal_reference,
                request.policy.freshness,
            ),
            evidence_from_observation(
                pressure_observation,
                request.temporal_reference,
                request.policy.freshness,
            ),
        ]);

        let budget_current_bytes = match request.cgroup_budget.current() {
            CgroupCurrentState::Available { bytes, .. } => bytes,
            CgroupCurrentState::Unavailable(_) => {
                return Ok(abstain(record, AbstentionReason::BudgetObservationMismatch))
            }
        };
        let hard_headroom_bytes = match request.cgroup_budget.hard_limit() {
            CgroupLimitHeadroom::Finite {
                headroom_bytes,
                exceeded_by_bytes: 0,
                ..
            } => headroom_bytes,
            CgroupLimitHeadroom::Finite { .. } => {
                return Ok(abstain(record, AbstentionReason::ExistingHardLimitExceeded))
            }
            CgroupLimitHeadroom::Unbounded | CgroupLimitHeadroom::Unavailable(_) => {
                return Ok(abstain(
                    record,
                    AbstentionReason::HardLimitUnavailableOrUnbounded,
                ))
            }
        };
        let soft_exceeded_by_bytes = match request.cgroup_budget.soft_pressure_threshold() {
            CgroupLimitHeadroom::Finite {
                exceeded_by_bytes, ..
            } => exceeded_by_bytes,
            CgroupLimitHeadroom::Unbounded | CgroupLimitHeadroom::Unavailable(_) => {
                return Ok(abstain(
                    record,
                    AbstentionReason::NoFiniteSoftPressureEvidence,
                ))
            }
        };

        if budget_current_bytes != current_bytes
            || current_bytes > max_bytes
            || max_bytes <= high_bytes
            || soft_exceeded_by_bytes != current_bytes.saturating_sub(high_bytes)
        {
            return Ok(abstain(record, AbstentionReason::BudgetObservationMismatch));
        }
        if current_bytes <= high_bytes || soft_exceeded_by_bytes == 0 {
            return Ok(abstain(record, AbstentionReason::MemoryUsageNotAboveHigh));
        }

        record.diagnosis = Some(MemoryPressureDiagnosis {
            current_bytes,
            memory_high_bytes: high_bytes,
            memory_max_bytes: max_bytes,
            memory_pressure_some_fraction: pressure_fraction,
        });

        if pressure_fraction < request.policy.minimum_memory_pressure_some_fraction {
            return Ok(abstain(record, AbstentionReason::MemoryPressureBelowPolicy));
        }

        let application = request.application_performance;
        if let Err(reason) = application.validate() {
            return Ok(abstain(record, reason));
        }
        if application.provider_id != resolved_profile.application_provider_id {
            return Ok(abstain(
                record,
                AbstentionReason::ApplicationProviderMismatch,
            ));
        }
        if application.workload_owner_id != resolved_profile.owner_id.as_deref().unwrap_or("") {
            return Ok(abstain(
                record,
                AbstentionReason::ApplicationWorkloadOwnerMismatch,
            ));
        }
        if application.workload_declaration_version != resolved_profile.declaration_version {
            return Ok(abstain(
                record,
                AbstentionReason::ApplicationWorkloadDeclarationVersionMismatch,
            ));
        }
        if application.target_telemetry_device_id != resolved_profile.target.telemetry_device_id {
            return Ok(abstain(
                record,
                AbstentionReason::ApplicationWorkloadTargetMismatch,
            ));
        }
        record.application_performance = Some(application.clone());
        if application.sequence <= request.policy.last_accepted_application_sequence {
            return Ok(abstain(
                record,
                AbstentionReason::ApplicationEvidenceSequenceReplay,
            ));
        }
        if application.sample_time.clock_domain != request.temporal_reference.domain.encoded() {
            return Ok(abstain(
                record,
                AbstentionReason::ApplicationClockDomainMismatch,
            ));
        }
        let application_temporal = assess_sample(
            &application.sample_time,
            request.temporal_reference,
            Some(request.policy.freshness),
        );
        if !application_temporal.is_usable() {
            return Ok(abstain(
                record,
                AbstentionReason::ApplicationEvidenceNotFresh,
            ));
        }
        let application_tick = application.sample_time.monotonic_ticks;
        let resource_tick = current_sample.monotonic_ticks;
        let application_window_start =
            application_tick.saturating_sub(u128::from(application.window_duration_ns));
        if resource_tick < application_window_start || resource_tick > application_tick {
            return Ok(abstain(
                record,
                AbstentionReason::ApplicationWindowDoesNotCoverCgroupEvidence,
            ));
        }
        let skew = application_tick.abs_diff(resource_tick);
        if skew > u128::from(request.policy.maximum_cross_source_skew_ns) {
            return Ok(abstain(record, AbstentionReason::CrossSourceSkewExceeded));
        }
        record.evidence.push(EvidenceReference {
            id: format!(
                "{}|application-performance|owner:{}|declaration:{}|target:{}|{}|{}|{}",
                application.provider_id,
                application.workload_owner_id,
                application.workload_declaration_version,
                application.target_telemetry_device_id,
                application.sample_time.clock_domain,
                application.sample_time.monotonic_ticks,
                application.sequence
            ),
            kind: EvidenceKind::ApplicationPerformance,
            provider_id: application.provider_id.clone(),
            metric: None,
            scope: MetricScope::Cgroup,
            device_id: Some(resolved_profile.target.telemetry_device_id.clone()),
            sample_time: application.sample_time.clone(),
            temporal_assessment: application_temporal,
        });

        if application.throughput_per_second < request.policy.minimum_throughput_per_second {
            return Ok(abstain(
                record,
                AbstentionReason::ApplicationThroughputBelowPolicy,
            ));
        }
        if application.p99_latency_ms > request.policy.maximum_p99_latency_ms
            || application.error_fraction > request.policy.maximum_error_fraction
        {
            return Ok(abstain(
                record,
                AbstentionReason::ApplicationPerformanceGuardrailExceeded,
            ));
        }

        let maximum_allowed_high = match max_bytes
            .checked_sub(request.policy.minimum_hard_headroom_after_proposal_bytes)
        {
            Some(value) => value,
            None => return Ok(abstain(record, AbstentionReason::NoSafeMemoryHighProposal)),
        };
        let policy_limited_high =
            high_bytes.saturating_add(request.policy.maximum_memory_high_increase_bytes);
        let proposed_high = policy_limited_high.min(maximum_allowed_high);
        let proposed_delta = proposed_high.saturating_sub(high_bytes);
        if proposed_delta == 0 || proposed_delta > hard_headroom_bytes {
            return Ok(abstain(record, AbstentionReason::NoSafeMemoryHighProposal));
        }

        let evidence_ids = record
            .evidence
            .iter()
            .map(|evidence| evidence.id.clone())
            .collect();
        record.candidate = Some(ShadowCandidate {
            candidate_id: format!("{}:memory-high-shadow-v1", record.decision_id),
            operation: ShadowOperation::RaiseMemoryHigh {
                proposed_value_bytes: proposed_high,
            },
            hypothesis: ShadowHypothesis::MayReduceMemoryHighReclaimThrottling,
            risks: vec![
                ShadowRisk::MayIncreaseCgroupMemoryConsumption,
                ShadowRisk::MayReduceRemainingHardLimitHeadroom,
                ShadowRisk::MayIncreasePressureAtAncestorCgroups,
            ],
            maximum_duration_ms: request.policy.maximum_proposal_duration_ms,
            evidence_ids,
        });
        record.status = ShadowDecisionStatus::EligibleForShadowEvaluation;
        Ok(record)
    }
}

fn abstain(mut record: ShadowDecisionRecord, reason: AbstentionReason) -> ShadowDecisionRecord {
    record.status = ShadowDecisionStatus::Abstained;
    record.abstention_reason = Some(reason);
    record.candidate = None;
    record.action_applied = false;
    record
}

/// Match the complete target boot/time-namespace identity against the actual
/// Linux BOOTTIME domain. The epoch also carries a process token so sequence
/// numbers cannot silently restart inside the same provider stream.
fn validate_target_clock_identity(
    target: &CgroupTargetIdentity,
    reference: &TemporalReference,
) -> Result<(), AbstentionReason> {
    if reference.domain.source != "linux-clock-boottime" {
        return Err(AbstentionReason::TargetClockSourceMismatch);
    }

    let after_boot = reference
        .domain
        .epoch
        .strip_prefix(&target.boot_id)
        .ok_or(AbstentionReason::TargetBootEpochMismatch)?;
    let after_time = after_boot
        .strip_prefix(":time-")
        .ok_or(AbstentionReason::TargetTimeNamespaceMismatch)?;
    let (namespace_id, process_epoch) = after_time
        .split_once(':')
        .ok_or(AbstentionReason::TargetTimeNamespaceMismatch)?;

    let expected_namespace_id = target
        .time_namespace_id
        .strip_prefix("time:[")
        .and_then(|value| value.strip_suffix(']'))
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .ok_or(AbstentionReason::TargetTimeNamespaceMismatch)?;

    if namespace_id != expected_namespace_id || process_epoch.trim().is_empty() {
        return Err(AbstentionReason::TargetTimeNamespaceMismatch);
    }

    Ok(())
}

fn find_qualified_cgroup_observation<'a>(
    composition: &'a SelfModelComposition,
    metric: MetricKind,
    device_id: &str,
    reference: &TemporalReference,
    policy: &AdaptiveRemediationPolicy,
    expected_provenance: Option<(&'a str, &'a SampleTime)>,
) -> Result<&'a MetricObservation<f64>, AbstentionReason> {
    let observation = composition
        .find(metric, MetricScope::Cgroup, Some(device_id))
        .ok_or(AbstentionReason::MissingCgroupObservation(metric))?;
    let status_is_qualified = observation.status == ObservationStatus::Measured
        || (observation.status == ObservationStatus::Unbounded
            && matches!(
                metric,
                MetricKind::CgroupMemoryHigh | MetricKind::CgroupMemoryLimit
            ));
    if !status_is_qualified
        || observation.unit != metric.expected_unit()
        || observation.validate_numeric_value().is_err()
    {
        return Err(AbstentionReason::InvalidCgroupObservation(metric));
    }
    let sample = observation
        .sampled_at
        .as_ref()
        .ok_or(AbstentionReason::CgroupObservationSequenceMissing(metric))?;
    if sample.sequence.is_none() {
        return Err(AbstentionReason::CgroupObservationSequenceMissing(metric));
    }
    if !assess_observation_with_policy(observation, reference, Some(policy.freshness)).is_usable() {
        return Err(AbstentionReason::CgroupObservationNotFresh(metric));
    }
    if let Some((provider_id, expected_sample)) = expected_provenance {
        if observation.provider_id != provider_id || sample != expected_sample {
            return Err(AbstentionReason::CgroupObservationProvenanceMismatch);
        }
    }
    Ok(observation)
}

fn exact_u64(observation: &MetricObservation<f64>) -> Option<u64> {
    let value = observation.value?;
    if !value.is_finite()
        || value < 0.0
        || value.fract() != 0.0
        || value > MAX_EXACT_F64_INTEGER as f64
    {
        return None;
    }
    Some(value as u64)
}

fn evidence_from_observation(
    observation: &MetricObservation<f64>,
    reference: &TemporalReference,
    freshness: FreshnessPolicy,
) -> EvidenceReference {
    let sample_time = observation
        .sampled_at
        .as_ref()
        .expect("qualified observations always carry sample time");
    EvidenceReference {
        id: format!(
            "{}|{:?}|{:?}|{}|{}|{}",
            observation.provider_id,
            observation.metric,
            observation.scope,
            observation.device_id.as_deref().unwrap_or(""),
            sample_time.clock_domain,
            sample_time.sequence.unwrap_or_default()
        ),
        kind: EvidenceKind::CgroupTelemetry,
        provider_id: observation.provider_id.clone(),
        metric: Some(observation.metric),
        scope: observation.scope,
        device_id: observation.device_id.clone(),
        sample_time: sample_time.clone(),
        temporal_assessment: assess_observation_with_policy(
            observation,
            reference,
            Some(freshness),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cgroup_memory_budget::{
        advisory_cgroup_memory_budget_with_temporal_sequence, CgroupBudgetFreshnessPolicy,
    };
    use crate::hardware_telemetry::TelemetryBatch;
    use crate::metabolic_model::{MetabolicBudgetPolicy, SelfModelSnapshot};
    use crate::temporal_regulation::{ClockDomain, SuspendSemantics, TemporalSequenceGuard};

    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * MIB;
    const DEVICE: &str = "cgroup:self";
    const PROVIDER: &str = "test-cgroup-provider";

    struct Fixture {
        composition: SelfModelComposition,
        budget: CgroupMemoryBudget,
        profile: WorkloadProfileDeclaration,
        profile_registry: WorkloadProfileRegistry,
        application: ApplicationPerformanceSnapshot,
        reference: TemporalReference,
        policy: AdaptiveRemediationPolicy,
    }

    fn sample_time(ticks: u128, sequence: u64) -> SampleTime {
        SampleTime {
            clock_domain: "linux-clock-boottime@boot-test-1:time-123:pid-42:process-wall-ns-1700000000000000000".to_owned(),
            monotonic_ticks: ticks,
            resolution_ns: Some(1_000_000),
            sequence: Some(sequence),
        }
    }

    fn metric(metric: MetricKind, value: f64, sample: &SampleTime) -> MetricObservation<f64> {
        MetricObservation {
            metric,
            value: Some(value),
            unit: metric.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: PROVIDER.to_owned(),
            device_id: Some(DEVICE.to_owned()),
            scope: MetricScope::Cgroup,
            sampled_at: Some(sample.clone()),
            confidence: None,
            freshness_limit_ms: Some(2_000),
            estimation_method: None,
        }
    }

    fn fixture(profile: WorkloadProfile) -> Fixture {
        let resource_sample = sample_time(9_000_000_000, 1);
        let observations = vec![
            metric(
                MetricKind::CgroupMemoryCurrent,
                (800 * MIB) as f64,
                &resource_sample,
            ),
            metric(
                MetricKind::CgroupMemoryLimit,
                (2 * GIB) as f64,
                &resource_sample,
            ),
            metric(
                MetricKind::CgroupMemoryHigh,
                (700 * MIB) as f64,
                &resource_sample,
            ),
            metric(MetricKind::CgroupMemoryPressureSome, 0.25, &resource_sample),
        ];
        let batch = TelemetryBatch {
            provider_id: PROVIDER.to_owned(),
            captured_at: resource_sample.clone(),
            observations,
        };
        let snapshot = SelfModelSnapshot::from_telemetry(&batch).unwrap();
        let composition = SelfModelComposition::from_snapshots([snapshot]).unwrap();
        let domain = ClockDomain {
            source: "linux-clock-boottime".to_owned(),
            epoch: "boot-test-1:time-123:pid-42:process-wall-ns-1700000000000000000".to_owned(),
        };
        let reference = TemporalReference {
            domain,
            ticks_ns: 10_000_000_000,
            resolution_ns: 1_000_000,
            suspend_semantics: SuspendSemantics::IncludesSuspend,
        };
        let freshness = FreshnessPolicy {
            max_age_ns: 2_000_000_000,
        };
        let budget_policy = MetabolicBudgetPolicy {
            cpu_reserve_fraction: 0.1,
            max_evolution_cpu_fraction: 0.2,
            memory_reserve_bytes: 128 * MIB,
            max_evolution_memory_bytes: GIB,
            minimum_estimate_confidence: 0.7,
        };
        let mut sequence_guard = TemporalSequenceGuard::default();
        let budget = advisory_cgroup_memory_budget_with_temporal_sequence(
            &composition,
            DEVICE,
            &budget_policy,
            &reference,
            &CgroupBudgetFreshnessPolicy {
                current: freshness,
                hard_limit: freshness,
                soft_pressure_threshold: freshness,
            },
            &mut sequence_guard,
        )
        .unwrap();
        let profile = WorkloadProfileDeclaration {
            profile,
            owner_id: (profile != WorkloadProfile::Unknown).then(|| "operator-test".to_owned()),
            application_provider_id: "test-application-instrumentation".to_owned(),
            declaration_version: if profile != WorkloadProfile::Unknown {
                1
            } else {
                0
            },
            target: CgroupTargetIdentity {
                boot_id: "boot-test-1".to_owned(),
                time_namespace_id: "time:[123]".to_owned(),
                cgroup_mount_id: 42,
                cgroup_device_major: 0,
                cgroup_device_minor: 42,
                cgroup_inode: 1001,
                diagnostic_path: "/delegated/ba-test".to_owned(),
                telemetry_device_id: DEVICE.to_owned(),
                delegated_non_root: true,
            },
        };
        let mut profile_registry = WorkloadProfileRegistry::default();
        if profile.profile != WorkloadProfile::Unknown {
            profile_registry.register(profile.clone()).unwrap();
        }
        let application_sample = sample_time(9_500_000_000, 20);
        let application = ApplicationPerformanceSnapshot {
            provider_id: "test-application-instrumentation".to_owned(),
            workload_owner_id: "operator-test".to_owned(),
            workload_declaration_version: 1,
            target_telemetry_device_id: DEVICE.to_owned(),
            sample_time: application_sample,
            sequence: 20,
            window_duration_ns: 1_000_000_000,
            p99_latency_ms: 40.0,
            throughput_per_second: 400.0,
            error_fraction: 0.001,
        };
        let policy = AdaptiveRemediationPolicy {
            policy_id: "shadow-memory-policy".to_owned(),
            version: 1,
            freshness,
            maximum_cross_source_skew_ns: 1_000_000_000,
            minimum_memory_pressure_some_fraction: 0.10,
            maximum_p99_latency_ms: 50.0,
            minimum_throughput_per_second: 100.0,
            maximum_error_fraction: 0.01,
            maximum_memory_high_increase_bytes: 128 * MIB,
            minimum_hard_headroom_after_proposal_bytes: 256 * MIB,
            maximum_proposal_duration_ms: 30_000,
            last_accepted_application_sequence: 19,
        };
        Fixture {
            composition,
            budget,
            profile,
            profile_registry,
            application,
            reference,
            policy,
        }
    }

    fn fixture_with_unbounded_limit(high_unbounded: bool, max_unbounded: bool) -> Fixture {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        let resource_sample = sample_time(9_000_000_000, 1);
        let mut observations = vec![
            metric(
                MetricKind::CgroupMemoryCurrent,
                (800 * MIB) as f64,
                &resource_sample,
            ),
            metric(MetricKind::CgroupMemoryPressureSome, 0.25, &resource_sample),
        ];

        for (kind, unbounded, finite_value) in [
            (MetricKind::CgroupMemoryHigh, high_unbounded, 700 * MIB),
            (MetricKind::CgroupMemoryLimit, max_unbounded, 2 * GIB),
        ] {
            if unbounded {
                observations.push(MetricObservation {
                    metric: kind,
                    value: None,
                    unit: MetricUnit::Bytes,
                    status: ObservationStatus::Unbounded,
                    provider_id: PROVIDER.to_owned(),
                    device_id: Some(DEVICE.to_owned()),
                    scope: MetricScope::Cgroup,
                    sampled_at: Some(resource_sample.clone()),
                    confidence: None,
                    freshness_limit_ms: Some(2_000),
                    estimation_method: None,
                });
            } else {
                observations.push(metric(kind, finite_value as f64, &resource_sample));
            }
        }

        let batch = TelemetryBatch {
            provider_id: PROVIDER.to_owned(),
            captured_at: resource_sample,
            observations,
        };
        fixture.composition = SelfModelComposition::from_batches(&[batch]).unwrap();
        let budget_policy = MetabolicBudgetPolicy {
            cpu_reserve_fraction: 0.1,
            max_evolution_cpu_fraction: 0.2,
            memory_reserve_bytes: 128 * MIB,
            max_evolution_memory_bytes: GIB,
            minimum_estimate_confidence: 0.7,
        };
        let freshness = fixture.policy.freshness;
        let mut sequence_guard = TemporalSequenceGuard::default();
        fixture.budget = advisory_cgroup_memory_budget_with_temporal_sequence(
            &fixture.composition,
            DEVICE,
            &budget_policy,
            &fixture.reference,
            &CgroupBudgetFreshnessPolicy {
                current: freshness,
                hard_limit: freshness,
                soft_pressure_threshold: freshness,
            },
            &mut sequence_guard,
        )
        .unwrap();
        fixture
    }

    fn evaluate(fixture: &Fixture) -> ShadowDecisionRecord {
        AdaptiveRemediationDecisionEngine::evaluate(ShadowDecisionRequest {
            decision_id: "decision-001",
            run_id: "run-001",
            profile_registry: &fixture.profile_registry,
            target: &fixture.profile.target,
            self_model: &fixture.composition,
            cgroup_budget: &fixture.budget,
            application_performance: &fixture.application,
            temporal_reference: &fixture.reference,
            policy: &fixture.policy,
        })
        .unwrap()
    }

    #[test]
    fn qualified_background_pressure_produces_only_a_bounded_shadow_candidate() {
        let fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        let record = evaluate(&fixture);
        assert_eq!(
            record.status,
            ShadowDecisionStatus::EligibleForShadowEvaluation
        );
        assert_eq!(record.execution_mode, ExecutionMode::Shadow);
        assert!(!record.action_applied);
        assert!(record.abstention_reason.is_none());
        assert_eq!(record.evidence.len(), 5);
        let candidate = record.candidate.unwrap();
        assert_eq!(
            candidate.operation,
            ShadowOperation::RaiseMemoryHigh {
                proposed_value_bytes: 828 * MIB,
            }
        );
        assert_eq!(candidate.maximum_duration_ms, 30_000);
        assert_eq!(
            candidate.hypothesis,
            ShadowHypothesis::MayReduceMemoryHighReclaimThrottling
        );
    }

    #[test]
    fn unbounded_memory_max_abstains_with_hard_limit_reason() {
        let fixture = fixture_with_unbounded_limit(false, true);
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::HardLimitUnavailableOrUnbounded)
        );
        assert!(record.candidate.is_none());
        assert!(!record.action_applied);
    }

    #[test]
    fn unbounded_memory_high_abstains_with_soft_pressure_reason() {
        let fixture = fixture_with_unbounded_limit(true, false);
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::NoFiniteSoftPressureEvidence)
        );
        assert!(record.candidate.is_none());
        assert!(!record.action_applied);
    }

    #[test]
    fn unknown_workload_profile_always_abstains() {
        let fixture = fixture(WorkloadProfile::Unknown);
        let record = evaluate(&fixture);
        assert_eq!(record.status, ShadowDecisionStatus::Abstained);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::UnknownWorkloadProfile)
        );
        assert!(record.candidate.is_none());
        assert!(!record.action_applied);
    }

    #[test]
    fn unregistered_target_resolves_unknown_and_cannot_bypass_the_registry() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.profile_registry = WorkloadProfileRegistry::default();
        let record = evaluate(&fixture);
        assert_eq!(record.workload_profile, WorkloadProfile::Unknown);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::UnknownWorkloadProfile)
        );
        assert!(record.candidate.is_none());
        assert!(!record.action_applied);
    }

    #[test]
    fn interactive_critical_profile_is_not_eligible_for_initial_memory_strategy() {
        let fixture = fixture(WorkloadProfile::InteractiveCritical);
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::ProfileNotEligibleForInitialMemoryStrategy)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn application_performance_guardrail_prevents_candidate_generation() {
        let mut fixture = fixture(WorkloadProfile::BatchRestartSafe);
        fixture.application.p99_latency_ms = 80.0;
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::ApplicationPerformanceGuardrailExceeded)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn replayed_application_sequence_is_rejected() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.policy.last_accepted_application_sequence = 20;
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::ApplicationEvidenceSequenceReplay)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn target_time_namespace_must_match_the_temporal_domain() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.profile.target.time_namespace_id = "time:[999]".to_owned();
        fixture.profile_registry = WorkloadProfileRegistry::default();
        fixture
            .profile_registry
            .register(fixture.profile.clone())
            .unwrap();

        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::TargetTimeNamespaceMismatch)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn target_clock_source_must_be_linux_boottime() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.reference.domain.source = "linux-clock-monotonic".to_owned();

        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::TargetClockSourceMismatch)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn target_boot_epoch_must_match_the_temporal_domain() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.profile.target.boot_id = "different-boot".to_owned();
        fixture.profile_registry = WorkloadProfileRegistry::default();
        fixture
            .profile_registry
            .register(fixture.profile.clone())
            .unwrap();
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::TargetBootEpochMismatch)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn target_must_match_the_budget_telemetry_identity() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.profile.target.telemetry_device_id = "cgroup:other".to_owned();
        fixture.profile_registry = WorkloadProfileRegistry::default();
        fixture
            .profile_registry
            .register(fixture.profile.clone())
            .unwrap();
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::TargetTelemetryIdentityMismatch)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn candidate_is_rejected_when_hard_headroom_reserve_cannot_be_preserved() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.policy.minimum_hard_headroom_after_proposal_bytes = 2 * GIB;
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::NoSafeMemoryHighProposal)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn application_provider_must_match_owner_registered_provider() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.application.provider_id = "unregistered-application-provider".to_owned();
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::ApplicationProviderMismatch)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn application_owner_must_match_workload_declaration() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.application.workload_owner_id = "other-owner".to_owned();
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::ApplicationWorkloadOwnerMismatch)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn application_declaration_version_must_match_workload_registry() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.application.workload_declaration_version = 2;
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::ApplicationWorkloadDeclarationVersionMismatch)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn application_metrics_must_match_exact_cgroup_telemetry_identity() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.application.target_telemetry_device_id = "cgroup2:other".to_owned();
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::ApplicationWorkloadTargetMismatch)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn stale_or_incomparable_application_sample_abstains() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.application.sample_time.clock_domain =
            "linux-clock-monotonic@boot-test-1".to_owned();
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::ApplicationClockDomainMismatch)
        );
        assert!(record.candidate.is_none());
    }

    #[test]
    fn invalid_policy_is_an_error_not_a_shadow_decision() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.policy.maximum_memory_high_increase_bytes = 0;
        let result = AdaptiveRemediationDecisionEngine::evaluate(ShadowDecisionRequest {
            decision_id: "decision-001",
            run_id: "run-001",
            profile_registry: &fixture.profile_registry,
            target: &fixture.profile.target,
            self_model: &fixture.composition,
            cgroup_budget: &fixture.budget,
            application_performance: &fixture.application,
            temporal_reference: &fixture.reference,
            policy: &fixture.policy,
        });
        assert_eq!(
            result,
            Err(DecisionEngineError::InvalidPolicy("policy_bounds"))
        );
    }

    #[test]
    fn workload_profile_registry_defaults_unknown_and_requires_monotonic_owner_versions() {
        let fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        let target = fixture.profile.target.clone();
        let mut registry = WorkloadProfileRegistry::default();

        let implicit = registry.resolve_or_unknown(&target);
        assert_eq!(implicit.profile, WorkloadProfile::Unknown);
        assert_eq!(implicit.owner_id, None);
        assert_eq!(registry.len(), 0);

        registry.register(fixture.profile.clone()).unwrap();
        assert_eq!(registry.resolve(&target), Some(&fixture.profile));

        assert_eq!(
            registry.register(fixture.profile.clone()),
            Err(WorkloadProfileRegistryError::StaleDeclarationVersion)
        );

        let mut owner_conflict = fixture.profile.clone();
        owner_conflict.owner_id = Some("different-owner".to_owned());
        owner_conflict.declaration_version = 2;
        assert_eq!(
            registry.register(owner_conflict),
            Err(WorkloadProfileRegistryError::OwnerConflict)
        );

        let mut next_version = fixture.profile.clone();
        next_version.declaration_version = 2;
        registry.register(next_version.clone()).unwrap();
        assert_eq!(registry.resolve(&target), Some(&next_version));
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn throughput_guardrail_prevents_candidate_generation() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.application.throughput_per_second = 50.0;
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::ApplicationThroughputBelowPolicy)
        );
        assert!(record.candidate.is_none());
        assert_eq!(
            record.application_performance,
            Some(fixture.application.clone())
        );
    }

    #[test]
    fn shadow_record_preserves_application_and_temporal_evidence() {
        let fixture = fixture(WorkloadProfile::BatchRestartSafe);
        let record = evaluate(&fixture);
        assert_eq!(
            record.status,
            ShadowDecisionStatus::EligibleForShadowEvaluation
        );
        assert_eq!(
            record.application_performance,
            Some(fixture.application.clone())
        );
        assert_eq!(record.evidence.len(), 5);
        for evidence in record.evidence.iter() {
            assert!(matches!(
                evidence.temporal_assessment,
                TemporalAssessment::Fresh { .. }
            ));
        }
        assert!(matches!(
            record.evidence[4].temporal_assessment,
            TemporalAssessment::Fresh { .. }
        ));
    }

    #[test]
    fn application_window_must_cover_the_cgroup_sample() {
        let mut fixture = fixture(WorkloadProfile::BackgroundPreemptible);
        fixture.application.window_duration_ns = 100_000_000;
        let record = evaluate(&fixture);
        assert_eq!(
            record.abstention_reason,
            Some(AbstentionReason::ApplicationWindowDoesNotCoverCgroupEvidence)
        );
        assert!(record.candidate.is_none());
    }
}
