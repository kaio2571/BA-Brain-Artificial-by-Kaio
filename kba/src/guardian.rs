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
use std::collections::BTreeSet;
use std::fmt::{Debug, Display, Formatter};
use std::sync::Arc;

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
            .any(|kind| !valid_identifier(kind, 64))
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
    HumanApprovalRequired,
    IrreversibleActionDenied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardianDecision {
    pub outcome: GuardianOutcome,
    pub reason: GuardianReason,
    pub policy_id: String,
    pub policy_version: u32,
}

/// Trusted application boundary for authenticating evidence attached to a proposal.
///
/// Implementations must verify the issuer, signature/attestation, subject action,
/// snapshot, scope and validity window. Do not implement this trait by trusting
/// fields supplied by a model, request, plugin or untrusted caller.
pub trait EvidenceAuthority: Debug + Send + Sync {
    fn verify(&self, proposal: &ActionProposal) -> bool;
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

    /// Evaluate a proposal without performing any side effect.
    ///
    /// A fresh evidence state is accepted only when both verifier and snapshot
    /// references are present. The Guardian validates reference shape, not the
    /// verifier's identity or signature; that remains an integration responsibility.
    pub fn evaluate(&self, proposal: &ActionProposal) -> GuardianDecision {
        let deny = |reason| self.decision(GuardianOutcome::Deny, reason);
        let require_human = |reason| self.decision(GuardianOutcome::RequireHuman, reason);

        if !valid_identifier(&proposal.action_id, 128)
            || !valid_identifier(&proposal.action_kind, 64)
            || proposal
                .target_id
                .as_deref()
                .is_some_and(|target| !valid_identifier(target, 128))
            || proposal.requested_duration_ms == 0
        {
            return deny(GuardianReason::InvalidProposal);
        }

        if self
            .policy
            .denied_action_kinds
            .contains(&proposal.action_kind)
        {
            return deny(GuardianReason::ActionDeniedByPolicy);
        }

        if !self.policy.allowed_action_kinds.is_empty()
            && !self
                .policy
                .allowed_action_kinds
                .contains(&proposal.action_kind)
        {
            return deny(GuardianReason::ActionNotAllowed);
        }

        if !proposal
            .resources
            .fits_within(&self.policy.maximum_resources)
        {
            return deny(GuardianReason::ResourceBudgetExceeded);
        }

        if proposal.requested_duration_ms > self.policy.maximum_duration_ms {
            return deny(GuardianReason::DurationExceeded);
        }

        if proposal.risk == ActionRisk::Irreversible {
            return deny(GuardianReason::IrreversibleActionDenied);
        }

        if proposal.risk >= self.policy.human_approval_from
            || proposal.risk > self.policy.automatic_max_risk
        {
            return require_human(GuardianReason::HumanApprovalRequired);
        }

        if proposal.risk > ActionRisk::Observational {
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
                return deny(GuardianReason::EvidenceNotFresh);
            }

            let Some(authority) = &self.evidence_authority else {
                return deny(GuardianReason::EvidenceAuthorityUnavailable);
            };
            if !authority.verify(proposal) {
                return deny(GuardianReason::EvidenceNotAuthenticated);
            }
        }

        self.decision(GuardianOutcome::Permit, GuardianReason::Authorized)
    }

    fn decision(&self, outcome: GuardianOutcome, reason: GuardianReason) -> GuardianDecision {
        GuardianDecision {
            outcome,
            reason,
            policy_id: self.policy.policy_id.clone(),
            policy_version: self.policy.version,
        }
    }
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
        fn verify(&self, proposal: &ActionProposal) -> bool {
            proposal.evidence.freshness == EvidenceFreshness::Fresh
                && proposal.evidence.verifier_ref.as_deref() == Some("verifier-run-001")
                && proposal.evidence.snapshot_ref.as_deref() == Some("snapshot-001")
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
            fn verify(&self, _proposal: &ActionProposal) -> bool {
                false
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
