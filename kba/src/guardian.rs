// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic policy gate for proposed operational actions.
//!
//! The Guardian decides whether an action may proceed. It does not execute the
//! action, verify external evidence, or grant operating-system/hardware authority.
//! Evidence references are claims from the caller and must be produced by a
//! separately trusted verifier before this API is used for consequential actions.

use crate::ResourceVector;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Debug, Display, Formatter};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionRisk {
    Observational,
    Reversible,
    Privileged,
    Irreversible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceFreshness {
    Fresh,
    Stale,
    Missing,
    Unknown,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionEvidence {
    pub freshness: EvidenceFreshness,
    /// Stable reference to the independent verifier's result, not the evidence body.
    pub verifier_ref: Option<String>,
    /// Snapshot or environment revision to which the evidence applies.
    pub snapshot_ref: Option<String>,
}

impl Default for ActionEvidence {
    fn default() -> Self {
        Self {
            freshness: EvidenceFreshness::Unknown,
            verifier_ref: None,
            snapshot_ref: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionProposal {
    pub action_id: String,
    pub action_kind: String,
    pub target_id: Option<String>,
    pub risk: ActionRisk,
    pub resources: ResourceVector,
    pub requested_duration_ms: u64,
    pub evidence: ActionEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardianPolicy {
    pub policy_id: String,
    pub version: u32,
    pub automatic_max_risk: ActionRisk,
    pub human_approval_from: ActionRisk,
    pub maximum_resources: ResourceVector,
    pub maximum_duration_ms: u64,
    /// Empty means no positive allowlist; denylist still applies.
    pub allowed_action_kinds: BTreeSet<String>,
    pub denied_action_kinds: BTreeSet<String>,
    /// Trusted minimum risk for each known action kind. Unregistered kinds fail closed.
    pub action_risk_floors: BTreeMap<String, ActionRisk>,
    /// Trusted minimum risk by selected K.BA component ID. Missing IDs default to Privileged.
    pub component_risk_floors: BTreeMap<String, ActionRisk>,
}

impl GuardianPolicy {
    /// Conservative default for the first integrated middleware generation.
    /// Irreversible actions are always denied by this Guardian v0.1 contract.
    pub fn conservative(maximum_resources: ResourceVector, maximum_duration_ms: u64) -> Self {
        Self {
            policy_id: "guardian-default".to_owned(),
            version: 1,
            automatic_max_risk: ActionRisk::Reversible,
            human_approval_from: ActionRisk::Privileged,
            maximum_resources,
            maximum_duration_ms,
            allowed_action_kinds: BTreeSet::new(),
            denied_action_kinds: BTreeSet::new(),
            action_risk_floors: BTreeMap::from([
                ("cognitive_execution".to_owned(), ActionRisk::Reversible),
                (
                    "ba_temporal_shadow_evaluation".to_owned(),
                    ActionRisk::Observational,
                ),
            ]),
            component_risk_floors: BTreeMap::new(),
        }
    }

    fn validate(&self) -> Result<(), GuardianConfigurationError> {
        if !valid_identifier(&self.policy_id, 64)
            || self.version == 0
            || self.maximum_duration_ms == 0
            || self.automatic_max_risk >= self.human_approval_from
            || self.human_approval_from == ActionRisk::Observational
        {
            return Err(GuardianConfigurationError::InvalidPolicy);
        }

        if self
            .allowed_action_kinds
            .iter()
            .chain(self.denied_action_kinds.iter())
            .chain(self.action_risk_floors.keys())
            .any(|kind| !valid_identifier(kind, 64))
            || self
                .component_risk_floors
                .keys()
                .any(|id| !valid_identifier(id, 128))
        {
            return Err(GuardianConfigurationError::InvalidPolicy);
        }

        if self
            .allowed_action_kinds
            .iter()
            .any(|kind| self.denied_action_kinds.contains(kind))
        {
            return Err(GuardianConfigurationError::ConflictingActionRules);
        }

        Ok(())
    }

    /// Unregistered components receive the most conservative risk by default.
    pub fn component_risk_floor(&self, component_id: &str) -> ActionRisk {
        self.component_risk_floors
            .get(component_id)
            .copied()
            .unwrap_or(ActionRisk::Privileged)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardianConfigurationError {
    InvalidPolicy,
    ConflictingActionRules,
}

impl Display for GuardianConfigurationError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for GuardianConfigurationError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardianOutcome {
    Permit,
    Deny,
    RequireHuman,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardianReason {
    Authorized,
    InvalidProposal,
    ActionNotAllowed,
    ActionDeniedByPolicy,
    ResourceBudgetExceeded,
    DurationExceeded,
    EvidenceNotFresh,
    EvidenceAuthorityUnavailable,
    EvidenceNotAuthenticated,
    EvidenceSnapshotMismatch,
    EvidenceScopeMismatch,
    EvidenceNotYetValid,
    EvidenceExpired,
    EvidenceRevoked,
    HumanApprovalRequired,
    HumanApprovalAuthorityUnavailable,
    HumanApprovalInvalid,
    HumanApprovalScopeMismatch,
    HumanApprovalNotYetValid,
    HumanApprovalExpired,
    HumanApprovalRevoked,
    UnknownActionKind,
    IrreversibleActionDenied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardianDecision {
    pub outcome: GuardianOutcome,
    pub reason: GuardianReason,
    pub policy_id: String,
    pub policy_version: u32,
    /// Risk after applying the trusted action-kind floor.
    pub effective_risk: ActionRisk,
    /// Present only when a separately verified approval authorized this proposal.
    pub approval_id: Option<String>,
}

/// Typed failures returned by the trusted evidence verifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceVerificationError {
    Unavailable,
    UnknownIssuer,
    InvalidSignature,
    Malformed,
    SubjectMismatch,
    ActionKindMismatch,
    TargetMismatch,
    SnapshotMismatch,
    NotYetValid,
    Expired,
    Revoked,
}

/// Claims returned only after the injected authority verifies the receipt signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedEvidence {
    pub evidence_id: String,
    pub issuer_id: String,
    pub subject_id: String,
    pub action_kind: String,
    pub target_id: Option<String>,
    pub snapshot_ref: String,
    pub issued_at_unix_ms: i64,
    pub expires_at_unix_ms: i64,
}

/// Trusted application boundary for authenticating evidence attached to a proposal.
/// Implementations must verify issuer identity, signature/attestation, action, target,
/// snapshot, scope, validity and revocation. They must not trust model/caller claims.
pub trait EvidenceAuthority: Debug + Send + Sync {
    fn verify(
        &self,
        proposal: &ActionProposal,
    ) -> Result<VerifiedEvidence, EvidenceVerificationError>;
}

/// Human approval is a scoped, expiring credential, not a boolean supplied by a caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HumanApprovalReceipt {
    pub approval_id: String,
    pub approver_id: String,
    pub action_id: String,
    pub action_kind: String,
    pub target_id: Option<String>,
    pub snapshot_ref: String,
    pub policy_id: String,
    pub policy_version: u32,
    pub issued_at_unix_ms: i64,
    pub expires_at_unix_ms: i64,
}

/// Claims independently authenticated by the approval authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedHumanApproval {
    pub approval_id: String,
    pub approver_id: String,
    pub action_id: String,
    pub action_kind: String,
    pub target_id: Option<String>,
    pub snapshot_ref: String,
    pub policy_id: String,
    pub policy_version: u32,
    pub issued_at_unix_ms: i64,
    pub expires_at_unix_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HumanApprovalVerificationError {
    Unavailable,
    UnknownApprover,
    InvalidSignature,
    Malformed,
    ScopeMismatch,
    NotYetValid,
    Expired,
    Revoked,
}

/// Verifies identity, signature, scope, policy revision, expiry and revocation.
pub trait HumanApprovalAuthority: Debug + Send + Sync {
    fn verify(
        &self,
        approval: &HumanApprovalReceipt,
        proposal: &ActionProposal,
        policy: &GuardianPolicy,
    ) -> Result<VerifiedHumanApproval, HumanApprovalVerificationError>;
}

#[derive(Debug, Clone)]
pub struct Guardian {
    policy: GuardianPolicy,
    evidence_authority: Option<Arc<dyn EvidenceAuthority>>,
}

impl Guardian {
    /// Construct a Guardian without an evidence authority.
    ///
    /// Observational actions remain eligible for automatic permission. Mutating
    /// actions fail closed until a trusted EvidenceAuthority is installed.
    pub fn new(policy: GuardianPolicy) -> Result<Self, GuardianConfigurationError> {
        policy.validate()?;
        Ok(Self {
            policy,
            evidence_authority: None,
        })
    }

    /// Construct a Guardian with an application-owned evidence authority.
    pub fn with_evidence_authority(
        policy: GuardianPolicy,
        evidence_authority: Arc<dyn EvidenceAuthority>,
    ) -> Result<Self, GuardianConfigurationError> {
        policy.validate()?;
        Ok(Self {
            policy,
            evidence_authority: Some(evidence_authority),
        })
    }

    pub fn policy(&self) -> &GuardianPolicy {
        &self.policy
    }

    /// Evaluate without an approval credential. Privileged actions remain blocked.
    pub fn evaluate(&self, proposal: &ActionProposal) -> GuardianDecision {
        self.evaluate_with_approval(proposal, None, None)
    }

    /// Evaluate a proposal using an optional, independently verified human approval.
    /// A caller-provided risk lower than the policy floor is never accepted.
    pub fn evaluate_with_approval(
        &self,
        proposal: &ActionProposal,
        approval: Option<&HumanApprovalReceipt>,
        approval_authority: Option<&dyn HumanApprovalAuthority>,
    ) -> GuardianDecision {
        self.evaluate_with_approval_and_floor(
            proposal,
            ActionRisk::Observational,
            approval,
            approval_authority,
        )
    }

    /// Evaluate with additional risk derived from the actual selected runtime components.
    /// This path is crate-private so untrusted callers cannot supply their own floor.
    pub(crate) fn evaluate_with_approval_and_floor(
        &self,
        proposal: &ActionProposal,
        trusted_component_floor: ActionRisk,
        approval: Option<&HumanApprovalReceipt>,
        approval_authority: Option<&dyn HumanApprovalAuthority>,
    ) -> GuardianDecision {
        let mut effective_risk = ActionRisk::Irreversible;
        let mut approval_id = None;

        if !valid_identifier(&proposal.action_id, 128)
            || !valid_identifier(&proposal.action_kind, 64)
            || proposal
                .target_id
                .as_deref()
                .is_some_and(|target| !valid_identifier(target, 128))
            || proposal.requested_duration_ms == 0
        {
            return self.decision(
                GuardianOutcome::Deny,
                GuardianReason::InvalidProposal,
                effective_risk,
                None,
            );
        }

        if self
            .policy
            .denied_action_kinds
            .contains(&proposal.action_kind)
        {
            return self.decision(
                GuardianOutcome::Deny,
                GuardianReason::ActionDeniedByPolicy,
                effective_risk,
                None,
            );
        }
        if !self.policy.allowed_action_kinds.is_empty()
            && !self
                .policy
                .allowed_action_kinds
                .contains(&proposal.action_kind)
        {
            return self.decision(
                GuardianOutcome::Deny,
                GuardianReason::ActionNotAllowed,
                effective_risk,
                None,
            );
        }

        let Some(risk_floor) = self.policy.action_risk_floors.get(&proposal.action_kind) else {
            return self.decision(
                GuardianOutcome::Deny,
                GuardianReason::UnknownActionKind,
                effective_risk,
                None,
            );
        };
        effective_risk = proposal.risk.max(*risk_floor).max(trusted_component_floor);

        if !proposal
            .resources
            .fits_within(&self.policy.maximum_resources)
        {
            return self.decision(
                GuardianOutcome::Deny,
                GuardianReason::ResourceBudgetExceeded,
                effective_risk,
                None,
            );
        }
        if proposal.requested_duration_ms > self.policy.maximum_duration_ms {
            return self.decision(
                GuardianOutcome::Deny,
                GuardianReason::DurationExceeded,
                effective_risk,
                None,
            );
        }
        if effective_risk == ActionRisk::Irreversible {
            return self.decision(
                GuardianOutcome::Deny,
                GuardianReason::IrreversibleActionDenied,
                effective_risk,
                None,
            );
        }

        if effective_risk >= self.policy.human_approval_from
            || effective_risk > self.policy.automatic_max_risk
        {
            let Some(approval) = approval else {
                return self.decision(
                    GuardianOutcome::RequireHuman,
                    GuardianReason::HumanApprovalRequired,
                    effective_risk,
                    None,
                );
            };
            let Some(authority) = approval_authority else {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::HumanApprovalAuthorityUnavailable,
                    effective_risk,
                    None,
                );
            };
            if approval.action_id != proposal.action_id
                || approval.action_kind != proposal.action_kind
                || approval.target_id != proposal.target_id
                || approval.snapshot_ref
                    != proposal
                        .evidence
                        .snapshot_ref
                        .as_deref()
                        .unwrap_or_default()
                || approval.policy_id != self.policy.policy_id
                || approval.policy_version != self.policy.version
            {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::HumanApprovalScopeMismatch,
                    effective_risk,
                    None,
                );
            }
            let verified = match authority.verify(approval, proposal, &self.policy) {
                Ok(verified) => verified,
                Err(error) => {
                    let reason = match error {
                        HumanApprovalVerificationError::Unavailable => {
                            GuardianReason::HumanApprovalAuthorityUnavailable
                        }
                        HumanApprovalVerificationError::UnknownApprover
                        | HumanApprovalVerificationError::InvalidSignature
                        | HumanApprovalVerificationError::Malformed => {
                            GuardianReason::HumanApprovalInvalid
                        }
                        HumanApprovalVerificationError::ScopeMismatch => {
                            GuardianReason::HumanApprovalScopeMismatch
                        }
                        HumanApprovalVerificationError::NotYetValid => {
                            GuardianReason::HumanApprovalNotYetValid
                        }
                        HumanApprovalVerificationError::Expired => {
                            GuardianReason::HumanApprovalExpired
                        }
                        HumanApprovalVerificationError::Revoked => {
                            GuardianReason::HumanApprovalRevoked
                        }
                    };
                    return self.decision(GuardianOutcome::Deny, reason, effective_risk, None);
                }
            };
            let Some(now) = unix_time_ms() else {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::HumanApprovalInvalid,
                    effective_risk,
                    None,
                );
            };
            if verified.approval_id != approval.approval_id
                || !valid_identifier(&verified.approval_id, 128)
                || verified.approver_id != approval.approver_id
                || !valid_identifier(&verified.approver_id, 128)
                || verified.action_id != proposal.action_id
                || verified.action_kind != proposal.action_kind
                || verified.target_id != proposal.target_id
                || verified.snapshot_ref
                    != proposal
                        .evidence
                        .snapshot_ref
                        .as_deref()
                        .unwrap_or_default()
                || verified.policy_id != self.policy.policy_id
                || verified.policy_version != self.policy.version
                || verified.issued_at_unix_ms != approval.issued_at_unix_ms
                || verified.expires_at_unix_ms != approval.expires_at_unix_ms
            {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::HumanApprovalScopeMismatch,
                    effective_risk,
                    None,
                );
            }
            if verified.issued_at_unix_ms > now {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::HumanApprovalNotYetValid,
                    effective_risk,
                    None,
                );
            }
            if verified.expires_at_unix_ms <= now {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::HumanApprovalExpired,
                    effective_risk,
                    None,
                );
            }
            if verified.expires_at_unix_ms <= verified.issued_at_unix_ms {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::HumanApprovalInvalid,
                    effective_risk,
                    None,
                );
            }
            approval_id = Some(verified.approval_id);
        }

        if effective_risk > ActionRisk::Observational {
            if proposal.evidence.freshness != EvidenceFreshness::Fresh
                || proposal
                    .evidence
                    .verifier_ref
                    .as_deref()
                    .map_or(true, |value| !valid_identifier(value, 128))
                || proposal
                    .evidence
                    .snapshot_ref
                    .as_deref()
                    .map_or(true, |value| !valid_identifier(value, 128))
            {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::EvidenceNotFresh,
                    effective_risk,
                    approval_id,
                );
            }
            let Some(authority) = &self.evidence_authority else {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::EvidenceAuthorityUnavailable,
                    effective_risk,
                    approval_id,
                );
            };
            let verified = match authority.verify(proposal) {
                Ok(verified) => verified,
                Err(error) => {
                    let reason = match error {
                        EvidenceVerificationError::Unavailable => {
                            GuardianReason::EvidenceAuthorityUnavailable
                        }
                        EvidenceVerificationError::UnknownIssuer
                        | EvidenceVerificationError::InvalidSignature
                        | EvidenceVerificationError::Malformed => {
                            GuardianReason::EvidenceNotAuthenticated
                        }
                        EvidenceVerificationError::SubjectMismatch
                        | EvidenceVerificationError::ActionKindMismatch
                        | EvidenceVerificationError::TargetMismatch => {
                            GuardianReason::EvidenceScopeMismatch
                        }
                        EvidenceVerificationError::SnapshotMismatch => {
                            GuardianReason::EvidenceSnapshotMismatch
                        }
                        EvidenceVerificationError::NotYetValid => {
                            GuardianReason::EvidenceNotYetValid
                        }
                        EvidenceVerificationError::Expired => GuardianReason::EvidenceExpired,
                        EvidenceVerificationError::Revoked => GuardianReason::EvidenceRevoked,
                    };
                    return self.decision(
                        GuardianOutcome::Deny,
                        reason,
                        effective_risk,
                        approval_id,
                    );
                }
            };
            let Some(now) = unix_time_ms() else {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::EvidenceNotAuthenticated,
                    effective_risk,
                    approval_id,
                );
            };
            if verified.evidence_id
                != proposal
                    .evidence
                    .verifier_ref
                    .as_deref()
                    .unwrap_or_default()
                || !valid_identifier(&verified.issuer_id, 128)
            {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::EvidenceNotAuthenticated,
                    effective_risk,
                    approval_id,
                );
            }
            if verified.subject_id != proposal.action_id
                || verified.action_kind != proposal.action_kind
                || verified.target_id != proposal.target_id
            {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::EvidenceScopeMismatch,
                    effective_risk,
                    approval_id,
                );
            }
            if verified.snapshot_ref
                != proposal
                    .evidence
                    .snapshot_ref
                    .as_deref()
                    .unwrap_or_default()
            {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::EvidenceSnapshotMismatch,
                    effective_risk,
                    approval_id,
                );
            }
            if verified.issued_at_unix_ms > now {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::EvidenceNotYetValid,
                    effective_risk,
                    approval_id,
                );
            }
            if verified.expires_at_unix_ms <= now {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::EvidenceExpired,
                    effective_risk,
                    approval_id,
                );
            }
            if verified.expires_at_unix_ms <= verified.issued_at_unix_ms {
                return self.decision(
                    GuardianOutcome::Deny,
                    GuardianReason::EvidenceNotAuthenticated,
                    effective_risk,
                    approval_id,
                );
            }
        }

        self.decision(
            GuardianOutcome::Permit,
            GuardianReason::Authorized,
            effective_risk,
            approval_id,
        )
    }

    fn decision(
        &self,
        outcome: GuardianOutcome,
        reason: GuardianReason,
        effective_risk: ActionRisk,
        approval_id: Option<String>,
    ) -> GuardianDecision {
        GuardianDecision {
            outcome,
            reason,
            policy_id: self.policy.policy_id.clone(),
            policy_version: self.policy.version,
            effective_risk,
            approval_id,
        }
    }
}

fn unix_time_ms() -> Option<i64> {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(elapsed.as_millis()).ok()
}

fn valid_identifier(value: &str, maximum_length: usize) -> bool {
    !value.is_empty()
        && value.len() <= maximum_length
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':' | '/')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resources() -> ResourceVector {
        ResourceVector {
            cpu_millis: 2_000,
            ram_bytes: 2 * 1024 * 1024 * 1024,
            gpu_millis: 500,
            vram_bytes: 1024 * 1024 * 1024,
            npu_units: 0,
        }
    }

    #[derive(Debug)]
    struct TestEvidenceAuthority;

    impl EvidenceAuthority for TestEvidenceAuthority {
        fn verify(
            &self,
            proposal: &ActionProposal,
        ) -> Result<VerifiedEvidence, EvidenceVerificationError> {
            if proposal.evidence.freshness != EvidenceFreshness::Fresh {
                return Err(EvidenceVerificationError::Malformed);
            }
            if proposal.evidence.verifier_ref.as_deref() != Some("verifier-run-001") {
                return Err(EvidenceVerificationError::UnknownIssuer);
            }
            if proposal.evidence.snapshot_ref.as_deref() != Some("snapshot-001") {
                return Err(EvidenceVerificationError::SnapshotMismatch);
            }
            let now = unix_time_ms().ok_or(EvidenceVerificationError::Unavailable)?;
            Ok(VerifiedEvidence {
                evidence_id: proposal
                    .evidence
                    .verifier_ref
                    .clone()
                    .ok_or(EvidenceVerificationError::Malformed)?,
                issuer_id: "test-evidence-authority".to_owned(),
                subject_id: proposal.action_id.clone(),
                action_kind: proposal.action_kind.clone(),
                target_id: proposal.target_id.clone(),
                snapshot_ref: proposal
                    .evidence
                    .snapshot_ref
                    .clone()
                    .ok_or(EvidenceVerificationError::Malformed)?,
                issued_at_unix_ms: now.saturating_sub(1),
                expires_at_unix_ms: now.saturating_add(60_000),
            })
        }
    }

    fn guardian() -> Guardian {
        Guardian::new(GuardianPolicy::conservative(resources(), 30_000)).unwrap()
    }

    fn guardian_with_evidence_authority() -> Guardian {
        Guardian::with_evidence_authority(
            GuardianPolicy::conservative(resources(), 30_000),
            Arc::new(TestEvidenceAuthority),
        )
        .unwrap()
    }

    fn proposal(risk: ActionRisk) -> ActionProposal {
        ActionProposal {
            action_id: "task-001".to_owned(),
            action_kind: "cognitive_execution".to_owned(),
            target_id: Some("kba-runtime".to_owned()),
            risk,
            resources: ResourceVector {
                cpu_millis: 500,
                ram_bytes: 256 * 1024 * 1024,
                gpu_millis: 0,
                vram_bytes: 0,
                npu_units: 0,
            },
            requested_duration_ms: 5_000,
            evidence: ActionEvidence {
                freshness: EvidenceFreshness::Fresh,
                verifier_ref: Some("verifier-run-001".to_owned()),
                snapshot_ref: Some("snapshot-001".to_owned()),
            },
        }
    }

    #[test]
    fn permits_bounded_reversible_action_with_fresh_evidence() {
        let decision =
            guardian_with_evidence_authority().evaluate(&proposal(ActionRisk::Reversible));
        assert_eq!(decision.outcome, GuardianOutcome::Permit);
        assert_eq!(decision.reason, GuardianReason::Authorized);
    }

    #[test]
    fn mutating_action_fails_closed_without_trusted_evidence_authority() {
        let decision = guardian().evaluate(&proposal(ActionRisk::Reversible));
        assert_eq!(decision.outcome, GuardianOutcome::Deny);
        assert_eq!(
            decision.reason,
            GuardianReason::EvidenceAuthorityUnavailable
        );
    }

    #[test]
    fn evidence_authority_rejection_blocks_mutating_action() {
        #[derive(Debug)]
        struct RejectAll;

        impl EvidenceAuthority for RejectAll {
            fn verify(
                &self,
                _proposal: &ActionProposal,
            ) -> Result<VerifiedEvidence, EvidenceVerificationError> {
                Err(EvidenceVerificationError::InvalidSignature)
            }
        }

        let guardian = Guardian::with_evidence_authority(
            GuardianPolicy::conservative(resources(), 30_000),
            Arc::new(RejectAll),
        )
        .unwrap();
        let decision = guardian.evaluate(&proposal(ActionRisk::Reversible));
        assert_eq!(decision.outcome, GuardianOutcome::Deny);
        assert_eq!(decision.reason, GuardianReason::EvidenceNotAuthenticated);
    }

    #[test]
    fn observational_action_does_not_require_evidence() {
        let mut proposal = proposal(ActionRisk::Observational);
        proposal.action_kind = "ba_temporal_shadow_evaluation".to_owned();
        proposal.evidence = ActionEvidence::default();
        let decision = guardian().evaluate(&proposal);
        assert_eq!(decision.outcome, GuardianOutcome::Permit);
    }

    #[test]
    fn stale_or_unverifiable_evidence_fails_closed_for_mutations() {
        let mut proposal = proposal(ActionRisk::Reversible);
        proposal.evidence.freshness = EvidenceFreshness::Stale;
        let decision = guardian().evaluate(&proposal);
        assert_eq!(decision.outcome, GuardianOutcome::Deny);
        assert_eq!(decision.reason, GuardianReason::EvidenceNotFresh);

        proposal.evidence.freshness = EvidenceFreshness::Fresh;
        proposal.evidence.verifier_ref = None;
        assert_eq!(
            guardian().evaluate(&proposal).outcome,
            GuardianOutcome::Deny
        );
    }

    #[test]
    fn privileged_actions_require_human_approval() {
        let decision = guardian().evaluate(&proposal(ActionRisk::Privileged));
        assert_eq!(decision.outcome, GuardianOutcome::RequireHuman);
    }

    #[test]
    fn irreversible_actions_are_denied_in_v01() {
        let decision = guardian().evaluate(&proposal(ActionRisk::Irreversible));
        assert_eq!(decision.outcome, GuardianOutcome::Deny);
        assert_eq!(decision.reason, GuardianReason::IrreversibleActionDenied);
    }

    #[test]
    fn resource_and_duration_limits_are_enforced() {
        let mut proposal = proposal(ActionRisk::Reversible);
        proposal.resources.ram_bytes = resources().ram_bytes + 1;
        assert_eq!(
            guardian().evaluate(&proposal).reason,
            GuardianReason::ResourceBudgetExceeded
        );

        proposal.resources.ram_bytes = 1024;
        proposal.requested_duration_ms = 30_001;
        assert_eq!(
            guardian().evaluate(&proposal).reason,
            GuardianReason::DurationExceeded
        );
    }

    #[test]
    fn denylist_precedes_allowlist_and_policy_conflicts_are_rejected() {
        let mut policy = GuardianPolicy::conservative(resources(), 30_000);
        policy
            .allowed_action_kinds
            .insert("cognitive_execution".to_owned());
        policy
            .denied_action_kinds
            .insert("cognitive_execution".to_owned());
        assert_eq!(
            Guardian::new(policy).err(),
            Some(GuardianConfigurationError::ConflictingActionRules)
        );
    }

    #[test]
    fn caller_cannot_downgrade_the_policy_risk_floor() {
        let mut proposal = proposal(ActionRisk::Observational);
        let denied = guardian().evaluate(&proposal);
        assert_eq!(denied.outcome, GuardianOutcome::Deny);
        assert_eq!(denied.reason, GuardianReason::EvidenceAuthorityUnavailable);
        assert_eq!(denied.effective_risk, ActionRisk::Reversible);

        proposal.action_kind = "unregistered_action".to_owned();
        let unknown = guardian().evaluate(&proposal);
        assert_eq!(unknown.outcome, GuardianOutcome::Deny);
        assert_eq!(unknown.reason, GuardianReason::UnknownActionKind);
    }

    #[test]
    fn verified_evidence_is_bound_to_subject_snapshot_and_expiry() {
        let mut proposal = proposal(ActionRisk::Reversible);
        let guardian = guardian_with_evidence_authority();
        assert_eq!(
            guardian.evaluate(&proposal).outcome,
            GuardianOutcome::Permit
        );
        proposal.evidence.snapshot_ref = Some("other_snapshot".to_owned());
        let decision = guardian.evaluate(&proposal);
        assert_eq!(decision.outcome, GuardianOutcome::Deny);
        assert_eq!(decision.reason, GuardianReason::EvidenceSnapshotMismatch);
    }

    #[test]
    fn privileged_actions_require_a_scoped_human_approval() {
        #[derive(Debug)]
        struct ApprovalAuthority;
        impl HumanApprovalAuthority for ApprovalAuthority {
            fn verify(
                &self,
                approval: &HumanApprovalReceipt,
                proposal: &ActionProposal,
                policy: &GuardianPolicy,
            ) -> Result<VerifiedHumanApproval, HumanApprovalVerificationError> {
                Ok(VerifiedHumanApproval {
                    approval_id: approval.approval_id.clone(),
                    approver_id: approval.approver_id.clone(),
                    action_id: proposal.action_id.clone(),
                    action_kind: proposal.action_kind.clone(),
                    target_id: proposal.target_id.clone(),
                    snapshot_ref: proposal.evidence.snapshot_ref.clone().unwrap(),
                    policy_id: policy.policy_id.clone(),
                    policy_version: policy.version,
                    issued_at_unix_ms: approval.issued_at_unix_ms,
                    expires_at_unix_ms: approval.expires_at_unix_ms,
                })
            }
        }
        let guardian = guardian_with_evidence_authority();
        let mut proposal = proposal(ActionRisk::Privileged);
        assert_eq!(
            guardian.evaluate(&proposal).outcome,
            GuardianOutcome::RequireHuman
        );
        proposal.evidence.freshness = EvidenceFreshness::Fresh;
        let now = unix_time_ms().unwrap();
        let approval = HumanApprovalReceipt {
            approval_id: "approval-001".to_owned(),
            approver_id: "operator-001".to_owned(),
            action_id: proposal.action_id.clone(),
            action_kind: proposal.action_kind.clone(),
            target_id: proposal.target_id.clone(),
            snapshot_ref: proposal.evidence.snapshot_ref.clone().unwrap(),
            policy_id: guardian.policy().policy_id.clone(),
            policy_version: guardian.policy().version,
            issued_at_unix_ms: now.saturating_sub(1),
            expires_at_unix_ms: now.saturating_add(60_000),
        };
        let decision =
            guardian.evaluate_with_approval(&proposal, Some(&approval), Some(&ApprovalAuthority));
        assert_eq!(decision.outcome, GuardianOutcome::Permit);
        assert_eq!(decision.approval_id.as_deref(), Some("approval-001"));

        let expired = HumanApprovalReceipt {
            expires_at_unix_ms: now.saturating_sub(1),
            ..approval
        };
        let rejected =
            guardian.evaluate_with_approval(&proposal, Some(&expired), Some(&ApprovalAuthority));
        assert_eq!(rejected.outcome, GuardianOutcome::Deny);
        assert_eq!(rejected.reason, GuardianReason::HumanApprovalExpired);
    }

    #[test]
    fn unknown_action_kind_is_rejected_when_allowlist_is_configured() {
        let mut policy = GuardianPolicy::conservative(resources(), 30_000);
        policy
            .allowed_action_kinds
            .insert("cognitive_execution".to_owned());
        let guardian = Guardian::new(policy).unwrap();
        let mut proposal = proposal(ActionRisk::Observational);
        proposal.action_kind = "unknown_action".to_owned();
        assert_eq!(
            guardian.evaluate(&proposal).reason,
            GuardianReason::ActionNotAllowed
        );
    }
}
