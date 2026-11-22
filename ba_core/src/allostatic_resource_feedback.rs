// Copyright © 2026 K410Sh4. All rights reserved.
// SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

//! Conservative bridge from advisory cgroup memory budgets to allostatic eligibility.
//!
//! This module does not convert bytes into energy, mutate the operating system,
//! or execute adaptation. It emits a bounded advisory rate scale for a caller
//! to apply explicitly. Unknown hard-limit evidence fails closed.

use crate::cgroup_memory_budget::{
    CgroupBudgetUnavailableReason, CgroupLimitHeadroom, CgroupMemoryBudget,
};
use crate::metabolic_model::BudgetEnforcement;

/// Explicit thresholds for translating memory headroom into adaptation eligibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AllostaticResourceFeedbackPolicy {
    /// At or below this finite hard headroom, optional adaptation is blocked.
    pub hard_scarcity_threshold_bytes: u64,
    /// At or below this finite soft headroom, adaptation is rate-limited.
    pub soft_pressure_threshold_bytes: u64,
    /// Rate multiplier while under soft pressure; must be in [0, 1).
    pub pressure_rate_scale_basis_points: u16,
}

impl AllostaticResourceFeedbackPolicy {
    pub fn validate(&self) -> Result<(), AllostaticResourceFeedbackError> {
        if self.pressure_rate_scale_basis_points >= 10_000 {
            return Err(AllostaticResourceFeedbackError::InvalidPolicy(
                "pressure_rate_scale_basis_points",
            ));
        }
        Ok(())
    }

    fn pressure_rate_scale(&self) -> f64 {
        f64::from(self.pressure_rate_scale_basis_points) / 10_000.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllostaticResourceFeedbackUnavailable {
    HardLimitUnbounded,
    HardLimitUnavailable(CgroupBudgetUnavailableReason),
    SoftPressureUnavailable(CgroupBudgetUnavailableReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllostaticResourceState {
    /// Finite hard headroom and no active soft-pressure constraint.
    Available,
    /// Soft threshold is near/exceeded; adaptation remains eligible at a reduced rate.
    Pressure,
    /// Hard headroom is near/exceeded; optional adaptation is not eligible.
    Scarcity,
    /// Evidence is insufficient to make a safe resource decision.
    Unknown(AllostaticResourceFeedbackUnavailable),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AllostaticResourceFeedback {
    // Only the evidence-qualified feedback function may construct this value.
    // Public getters expose the decision without allowing callers to forge it.
    pub(crate) state: AllostaticResourceState,
    /// Advisory multiplier for the caller's existing adaptation rate.
    /// Unknown and scarcity always produce zero.
    pub(crate) adaptation_rate_scale: f64,
    pub(crate) hard_headroom_bytes: Option<u64>,
    pub(crate) soft_headroom_bytes: Option<u64>,
    pub(crate) enforcement: BudgetEnforcement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllostaticResourceFeedbackError {
    InvalidPolicy(&'static str),
}

impl AllostaticResourceFeedback {
    pub fn state(&self) -> AllostaticResourceState {
        self.state
    }

    pub fn adaptation_rate_scale(&self) -> f64 {
        self.adaptation_rate_scale
    }

    pub fn hard_headroom_bytes(&self) -> Option<u64> {
        self.hard_headroom_bytes
    }

    pub fn soft_headroom_bytes(&self) -> Option<u64> {
        self.soft_headroom_bytes
    }

    pub fn enforcement(&self) -> BudgetEnforcement {
        self.enforcement
    }

    pub fn adaptation_eligible(&self) -> bool {
        matches!(
            self.state,
            AllostaticResourceState::Available | AllostaticResourceState::Pressure
        )
    }
}

/// Derive allostatic resource feedback from an already-qualified cgroup budget.
///
/// A finite hard limit is required. An unbounded hard limit is not interpreted as
/// free memory. An unbounded soft threshold means no finite soft threshold was
/// configured and therefore does not itself create pressure. A missing/faulted
/// soft observation remains unknown and fails closed.
///
/// The resulting scale is advisory only; this function never changes an
/// AllostasisSystem or applies the scale automatically.
pub fn allostatic_resource_feedback(
    budget: &CgroupMemoryBudget,
    policy: &AllostaticResourceFeedbackPolicy,
) -> Result<AllostaticResourceFeedback, AllostaticResourceFeedbackError> {
    policy.validate()?;

    let (hard_headroom_bytes, hard_exceeded) = match budget.hard_limit {
        CgroupLimitHeadroom::Finite {
            headroom_bytes,
            exceeded_by_bytes,
            ..
        } => (Some(headroom_bytes), exceeded_by_bytes > 0),
        CgroupLimitHeadroom::Unbounded => {
            return Ok(unknown(
                AllostaticResourceFeedbackUnavailable::HardLimitUnbounded,
            ));
        }
        CgroupLimitHeadroom::Unavailable(reason) => {
            return Ok(unknown(
                AllostaticResourceFeedbackUnavailable::HardLimitUnavailable(reason),
            ));
        }
    };

    if hard_exceeded
        || hard_headroom_bytes.expect("finite hard headroom")
            <= policy.hard_scarcity_threshold_bytes
    {
        return Ok(feedback(
            AllostaticResourceState::Scarcity,
            0.0,
            hard_headroom_bytes,
            None,
        ));
    }

    match budget.soft_pressure_threshold {
        CgroupLimitHeadroom::Finite {
            headroom_bytes,
            exceeded_by_bytes,
            ..
        } => {
            if exceeded_by_bytes > 0 || headroom_bytes <= policy.soft_pressure_threshold_bytes {
                Ok(feedback(
                    AllostaticResourceState::Pressure,
                    policy.pressure_rate_scale(),
                    hard_headroom_bytes,
                    Some(headroom_bytes),
                ))
            } else {
                Ok(feedback(
                    AllostaticResourceState::Available,
                    1.0,
                    hard_headroom_bytes,
                    Some(headroom_bytes),
                ))
            }
        }
        CgroupLimitHeadroom::Unbounded => Ok(feedback(
            AllostaticResourceState::Available,
            1.0,
            hard_headroom_bytes,
            None,
        )),
        CgroupLimitHeadroom::Unavailable(reason) => Ok(unknown(
            AllostaticResourceFeedbackUnavailable::SoftPressureUnavailable(reason),
        )),
    }
}

fn feedback(
    state: AllostaticResourceState,
    adaptation_rate_scale: f64,
    hard_headroom_bytes: Option<u64>,
    soft_headroom_bytes: Option<u64>,
) -> AllostaticResourceFeedback {
    AllostaticResourceFeedback {
        state,
        adaptation_rate_scale,
        hard_headroom_bytes,
        soft_headroom_bytes,
        enforcement: BudgetEnforcement::AdvisoryOnly,
    }
}

fn unknown(reason: AllostaticResourceFeedbackUnavailable) -> AllostaticResourceFeedback {
    feedback(AllostaticResourceState::Unknown(reason), 0.0, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cgroup_memory_budget::CgroupCurrentState;
    use crate::metabolic_model::EvidenceQuality;

    fn policy() -> AllostaticResourceFeedbackPolicy {
        AllostaticResourceFeedbackPolicy {
            hard_scarcity_threshold_bytes: 128,
            soft_pressure_threshold_bytes: 256,
            pressure_rate_scale_basis_points: 2_500,
        }
    }

    fn budget(
        hard_limit: CgroupLimitHeadroom,
        soft_pressure_threshold: CgroupLimitHeadroom,
    ) -> CgroupMemoryBudget {
        CgroupMemoryBudget {
            device_id: "cgroup:test".to_owned(),
            current: CgroupCurrentState::Available {
                bytes: 512,
                evidence: EvidenceQuality::Measured,
            },
            hard_limit,
            soft_pressure_threshold,
            enforcement: BudgetEnforcement::AdvisoryOnly,
        }
    }

    fn finite(headroom_bytes: u64, exceeded_by_bytes: u64) -> CgroupLimitHeadroom {
        CgroupLimitHeadroom::Finite {
            headroom_bytes,
            exceeded_by_bytes,
            evidence: EvidenceQuality::Measured,
        }
    }

    #[test]
    fn healthy_headroom_preserves_full_adaptation_rate() {
        let result =
            allostatic_resource_feedback(&budget(finite(2_048, 0), finite(1_024, 0)), &policy())
                .unwrap();
        assert_eq!(result.state, AllostaticResourceState::Available);
        assert_eq!(result.adaptation_rate_scale, 1.0);
        assert!(result.adaptation_eligible());
    }

    #[test]
    fn soft_pressure_reduces_rate_without_blocking_adaptation() {
        let result =
            allostatic_resource_feedback(&budget(finite(2_048, 0), finite(128, 0)), &policy())
                .unwrap();
        assert_eq!(result.state, AllostaticResourceState::Pressure);
        assert_eq!(result.adaptation_rate_scale, 0.25);
        assert!(result.adaptation_eligible());
    }

    #[test]
    fn exceeded_soft_threshold_is_pressure_even_with_positive_headroom() {
        let result =
            allostatic_resource_feedback(&budget(finite(2_048, 0), finite(1, 8)), &policy())
                .unwrap();
        assert_eq!(result.state, AllostaticResourceState::Pressure);
        assert_eq!(result.adaptation_rate_scale, 0.25);
    }

    #[test]
    fn hard_scarcity_blocks_optional_adaptation() {
        let result =
            allostatic_resource_feedback(&budget(finite(64, 0), finite(512, 0)), &policy())
                .unwrap();
        assert_eq!(result.state, AllostaticResourceState::Scarcity);
        assert_eq!(result.adaptation_rate_scale, 0.0);
        assert!(!result.adaptation_eligible());
    }

    #[test]
    fn hard_limit_overage_blocks_even_when_saturating_headroom_is_zero() {
        let result =
            allostatic_resource_feedback(&budget(finite(0, 64), finite(512, 0)), &policy())
                .unwrap();
        assert_eq!(result.state, AllostaticResourceState::Scarcity);
        assert_eq!(result.adaptation_rate_scale, 0.0);
    }

    #[test]
    fn unbounded_hard_limit_is_unknown_not_free_capacity() {
        let result = allostatic_resource_feedback(
            &budget(CgroupLimitHeadroom::Unbounded, finite(512, 0)),
            &policy(),
        )
        .unwrap();
        assert!(matches!(
            result.state,
            AllostaticResourceState::Unknown(
                AllostaticResourceFeedbackUnavailable::HardLimitUnbounded
            )
        ));
        assert_eq!(result.adaptation_rate_scale, 0.0);
        assert!(!result.adaptation_eligible());
    }

    #[test]
    fn unbounded_soft_threshold_does_not_invent_pressure_or_capacity() {
        let result = allostatic_resource_feedback(
            &budget(finite(2_048, 0), CgroupLimitHeadroom::Unbounded),
            &policy(),
        )
        .unwrap();
        assert_eq!(result.state, AllostaticResourceState::Available);
        assert_eq!(result.soft_headroom_bytes, None);
        assert_eq!(result.adaptation_rate_scale, 1.0);
    }

    #[test]
    fn unavailable_soft_evidence_fails_closed() {
        let result = allostatic_resource_feedback(
            &budget(
                finite(2_048, 0),
                CgroupLimitHeadroom::Unavailable(CgroupBudgetUnavailableReason::MissingObservation),
            ),
            &policy(),
        )
        .unwrap();
        assert!(matches!(
            result.state,
            AllostaticResourceState::Unknown(
                AllostaticResourceFeedbackUnavailable::SoftPressureUnavailable(
                    CgroupBudgetUnavailableReason::MissingObservation
                )
            )
        ));
        assert_eq!(result.adaptation_rate_scale, 0.0);
    }

    #[test]
    fn pressure_rate_scale_must_be_strictly_below_one() {
        let mut invalid = policy();
        invalid.pressure_rate_scale_basis_points = 10_000;
        assert_eq!(
            allostatic_resource_feedback(&budget(finite(2_048, 0), finite(1_024, 0)), &invalid,),
            Err(AllostaticResourceFeedbackError::InvalidPolicy(
                "pressure_rate_scale_basis_points"
            ))
        );
    }

    #[test]
    fn every_feedback_is_advisory_only() {
        let result =
            allostatic_resource_feedback(&budget(finite(2_048, 0), finite(1_024, 0)), &policy())
                .unwrap();
        assert_eq!(result.enforcement, BudgetEnforcement::AdvisoryOnly);
    }
}
