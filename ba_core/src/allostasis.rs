// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Independent local allostatic adaptation experiment for the Brain Artificial (BA).
//!
//! This module changes defended regional targets only after persistent local mismatch.
//! It is intentionally isolated from homeostasis, signal ecology, phenotype, heredity,
//! NeuralDNA/NeuralStem and the K.BA runtime.

use crate::allostatic_resource_feedback::{AllostaticResourceFeedback, AllostaticResourceState};
use crate::cgroup_memory_budget::CgroupBudgetTemporalAssessment;
use crate::metabolic_model::BudgetEnforcement;
use crate::temporal_regulation::{
    TemporalError, TemporalReference, TemporalStepClock, TemporalStepPolicy,
};
use std::collections::{BTreeMap, BTreeSet};

pub type AllostasisRegionId = u32;

#[derive(Clone, Debug, PartialEq)]
pub struct AllostaticRegion {
    pub id: AllostasisRegionId,
    /// Current locally defended target.
    pub target: f64,
    /// Diagnostic reference used only to account for sustained displacement load.
    pub reference_target: f64,
    /// Last locally mapped desired target; this is not assumed to be a raw sensor value.
    pub desired_target: f64,
    pub lower_target_bound: f64,
    pub upper_target_bound: f64,
    /// Low-pass memory time constant.
    pub persistence_tau: f64,
    /// Signed low-pass memory of (desired_target - target).
    pub persistence_memory: f64,
    /// Enter adaptation at or above this absolute mismatch.
    pub activation_threshold: f64,
    /// Leave adaptation at or below this absolute mismatch.
    pub deactivation_threshold: f64,
    pub adaptation_active: bool,
    /// Proportional target adaptation gain (1/time).
    pub adaptation_gain: f64,
    /// Maximum absolute target-change rate (target units/time).
    pub max_target_change_rate: f64,
    /// Separate finite reserve for target adaptation.
    pub adaptation_reserve: f64,
    /// Energy units consumed per target unit moved.
    pub adaptation_cost_per_unit: f64,
    /// Accumulated allostatic maintenance burden; not an energy reserve.
    pub allostatic_load: f64,
    /// Load accrued per target-unit of displacement per unit time.
    pub maintenance_load_rate: f64,
    /// First-order load recovery rate (1/time).
    pub load_recovery_rate: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AllostasisStepReport {
    pub region_id: AllostasisRegionId,
    pub target_before: f64,
    pub target_after: f64,
    pub desired_target: f64,
    pub persistence_memory: f64,
    pub adaptation_active: bool,
    pub target_change: f64,
    pub adaptation_energy_spent: f64,
    pub adaptation_reserve_remaining: f64,
    pub load_accrued: f64,
    pub load_recovered: f64,
    pub allostatic_load_after: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AllostasisTemporalReport {
    pub clock_domain: crate::temporal_regulation::ClockDomain,
    pub clock_ticks_ns: u128,
    pub clock_resolution_ns: u64,
    pub dt_ns: u128,
    pub suspend_semantics: crate::temporal_regulation::SuspendSemantics,
    pub resource_state: AllostaticResourceState,
    pub adaptation_rate_scale: f64,
    pub resource_temporal_evidence: CgroupBudgetTemporalAssessment,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AllostasisSystemReport {
    pub regions: Vec<AllostasisStepReport>,
    pub temporal: Option<AllostasisTemporalReport>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AllostasisError {
    EmptySystem,
    InvalidValue(&'static str),
    DuplicateRegion(AllostasisRegionId),
    DuplicateDesiredTarget(AllostasisRegionId),
    MissingRegion(AllostasisRegionId),
    NumericOverflow(AllostasisRegionId),
    Temporal(TemporalError),
}

impl AllostaticRegion {
    pub fn validate(&self) -> Result<(), AllostasisError> {
        let values = [
            self.target,
            self.reference_target,
            self.desired_target,
            self.lower_target_bound,
            self.upper_target_bound,
            self.persistence_tau,
            self.persistence_memory,
            self.activation_threshold,
            self.deactivation_threshold,
            self.adaptation_gain,
            self.max_target_change_rate,
            self.adaptation_reserve,
            self.adaptation_cost_per_unit,
            self.allostatic_load,
            self.maintenance_load_rate,
            self.load_recovery_rate,
        ];
        if values.iter().any(|value| !value.is_finite())
            || self.lower_target_bound >= self.upper_target_bound
            || !(self.upper_target_bound - self.lower_target_bound).is_finite()
            || self.target < self.lower_target_bound
            || self.target > self.upper_target_bound
            || self.reference_target < self.lower_target_bound
            || self.reference_target > self.upper_target_bound
            || self.desired_target < self.lower_target_bound
            || self.desired_target > self.upper_target_bound
            || self.persistence_tau <= 0.0
            || self.activation_threshold <= 0.0
            || self.deactivation_threshold < 0.0
            || self.deactivation_threshold >= self.activation_threshold
            || self.adaptation_gain < 0.0
            || self.max_target_change_rate < 0.0
            || self.adaptation_reserve < 0.0
            || self.adaptation_cost_per_unit <= 0.0
            || self.allostatic_load < 0.0
            || self.maintenance_load_rate < 0.0
            || self.load_recovery_rate < 0.0
        {
            return Err(AllostasisError::InvalidValue("region_parameters"));
        }
        Ok(())
    }

    /// Advance one region using a locally mapped environmental desired target.
    pub fn step(
        &mut self,
        dt: f64,
        desired_target: f64,
    ) -> Result<AllostasisStepReport, AllostasisError> {
        self.step_with_rate_scale(dt, desired_target, 1.0)
    }

    fn step_with_rate_scale(
        &mut self,
        dt: f64,
        desired_target: f64,
        adaptation_rate_scale: f64,
    ) -> Result<AllostasisStepReport, AllostasisError> {
        self.validate()?;
        if !adaptation_rate_scale.is_finite() || !(0.0..=1.0).contains(&adaptation_rate_scale) {
            return Err(AllostasisError::InvalidValue("adaptation_rate_scale"));
        }
        if !dt.is_finite()
            || dt <= 0.0
            || !desired_target.is_finite()
            || desired_target < self.lower_target_bound
            || desired_target > self.upper_target_bound
        {
            return Err(AllostasisError::InvalidValue("step_parameters"));
        }

        let target_before = self.target;
        let mismatch = desired_target - target_before;
        if !mismatch.is_finite() {
            return Err(AllostasisError::NumericOverflow(self.id));
        }

        // Exact first-order low-pass update; exp_m1 preserves precision for small dt/tau.
        let memory_fraction = -(-dt / self.persistence_tau).exp_m1();
        let persistence_memory =
            self.persistence_memory + memory_fraction * (mismatch - self.persistence_memory);
        if !memory_fraction.is_finite() || !persistence_memory.is_finite() {
            return Err(AllostasisError::NumericOverflow(self.id));
        }

        let mut adaptation_active = self.adaptation_active;
        if adaptation_active {
            // Keep the controller engaged through a sign reversal in delayed memory.
            // Release only when the current local residual enters the lower deadband.
            if mismatch.abs() <= self.deactivation_threshold {
                adaptation_active = false;
            }
        } else if persistence_memory.abs() >= self.activation_threshold {
            adaptation_active = true;
        }

        let requested_rate = self.adaptation_gain * persistence_memory;
        if !requested_rate.is_finite() {
            return Err(AllostasisError::NumericOverflow(self.id));
        }
        // Resource feedback scales the already-bounded controller rate. Applying
        // the scale after the controller cap guarantees that even a saturated
        // controller responds proportionally to resource pressure.
        let bounded_rate = requested_rate
            .clamp(-self.max_target_change_rate, self.max_target_change_rate)
            * adaptation_rate_scale;
        let requested_amount = bounded_rate.abs() * dt;
        let rate_capacity_amount = self.max_target_change_rate * adaptation_rate_scale * dt;
        let affordable_amount = self.adaptation_reserve / self.adaptation_cost_per_unit;
        if !requested_amount.is_finite()
            || !rate_capacity_amount.is_finite()
            || !affordable_amount.is_finite()
        {
            return Err(AllostasisError::NumericOverflow(self.id));
        }

        let directional_bound = if bounded_rate >= 0.0 {
            self.upper_target_bound - target_before
        } else {
            target_before - self.lower_target_bound
        };
        // Persistence memory is intentionally delayed; this additional local
        // gap cap prevents stale memory from carrying the target past its cue.
        let desired_gap = if bounded_rate >= 0.0 {
            (desired_target - target_before).max(0.0)
        } else {
            (target_before - desired_target).max(0.0)
        };
        let mut applied_amount = if adaptation_active {
            requested_amount
                .min(rate_capacity_amount)
                .min(affordable_amount)
                .min(directional_bound)
                .min(desired_gap)
        } else {
            0.0
        };
        if !applied_amount.is_finite() {
            return Err(AllostasisError::NumericOverflow(self.id));
        }

        let signed_change = applied_amount.copysign(bounded_rate);
        let target_after =
            (target_before + signed_change).clamp(self.lower_target_bound, self.upper_target_bound);
        let target_change = target_after - target_before;
        if !target_after.is_finite() || !target_change.is_finite() {
            return Err(AllostasisError::NumericOverflow(self.id));
        }
        applied_amount = target_change.abs();

        // Charge only the movement that was actually applied.
        let adaptation_energy_spent =
            (applied_amount * self.adaptation_cost_per_unit).min(self.adaptation_reserve);
        let adaptation_reserve_remaining =
            (self.adaptation_reserve - adaptation_energy_spent).max(0.0);

        // Load is a separate burden ledger, not spendable energy.
        let load_recovery_fraction = -(-self.load_recovery_rate * dt).exp_m1();
        let load_recovered = self.allostatic_load * load_recovery_fraction;
        let load_accrued =
            self.maintenance_load_rate * (target_after - self.reference_target).abs() * dt;
        let allostatic_load_after = self.allostatic_load - load_recovered + load_accrued;
        if !adaptation_energy_spent.is_finite()
            || !adaptation_reserve_remaining.is_finite()
            || !load_recovery_fraction.is_finite()
            || !load_recovered.is_finite()
            || !load_accrued.is_finite()
            || !allostatic_load_after.is_finite()
            || allostatic_load_after < 0.0
        {
            return Err(AllostasisError::NumericOverflow(self.id));
        }

        self.desired_target = desired_target;
        self.persistence_memory = persistence_memory;
        self.adaptation_active = adaptation_active;
        self.target = target_after;
        self.adaptation_reserve = adaptation_reserve_remaining;
        self.allostatic_load = allostatic_load_after;

        Ok(AllostasisStepReport {
            region_id: self.id,
            target_before,
            target_after,
            desired_target,
            persistence_memory,
            adaptation_active,
            target_change,
            adaptation_energy_spent,
            adaptation_reserve_remaining,
            load_accrued,
            load_recovered,
            allostatic_load_after,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AllostasisSystem {
    pub regions: Vec<AllostaticRegion>,
}

impl AllostasisSystem {
    pub fn validate(&self) -> Result<(), AllostasisError> {
        self.validated_region_ids().map(|_| ())
    }

    fn validated_region_ids(&self) -> Result<BTreeSet<AllostasisRegionId>, AllostasisError> {
        if self.regions.is_empty() {
            return Err(AllostasisError::EmptySystem);
        }
        let mut ids = BTreeSet::new();
        for region in &self.regions {
            if !ids.insert(region.id) {
                return Err(AllostasisError::DuplicateRegion(region.id));
            }
            region.validate()?;
        }
        Ok(ids)
    }

    /// Advance all regions atomically. Omitted desired-target updates reuse the last local value.
    pub fn step(
        &mut self,
        dt: f64,
        desired_targets: &[(AllostasisRegionId, f64)],
    ) -> Result<AllostasisSystemReport, AllostasisError> {
        self.step_with_rate_scale(dt, desired_targets, 1.0)
    }

    /// Advance all regions atomically using an explicit advisory resource feedback.
    ///
    /// The feedback scales the bounded target-change rate only. It does not convert
    /// memory bytes into adaptation energy, change reserve accounting, or enforce
    /// operating-system resource limits.
    pub fn step_with_resource_feedback(
        &mut self,
        dt: f64,
        desired_targets: &[(AllostasisRegionId, f64)],
        feedback: &AllostaticResourceFeedback,
    ) -> Result<AllostasisSystemReport, AllostasisError> {
        let rate_scale = validated_resource_rate_scale(feedback)?;
        self.step_with_rate_scale(dt, desired_targets, rate_scale)
    }

    /// Advance from a validated active-clock interval and commit clock state atomically.
    ///
    /// The candidate clock is committed only after the allostatic state transition
    /// succeeds. A rejected target update therefore cannot consume elapsed time.
    pub fn step_with_temporal_resource_feedback(
        &mut self,
        clock: &mut TemporalStepClock,
        reference: &TemporalReference,
        step_policy: TemporalStepPolicy,
        desired_targets: &[(AllostasisRegionId, f64)],
        feedback: &AllostaticResourceFeedback,
    ) -> Result<AllostasisSystemReport, AllostasisError> {
        let mut candidate_clock = clock.clone();
        let previous_ticks_ns = candidate_clock
            .last_ticks_ns()
            .ok_or(AllostasisError::Temporal(TemporalError::InvalidClockDomain))?;
        let dt = candidate_clock
            .advance(reference, step_policy)
            .map_err(AllostasisError::Temporal)?;
        let dt_ns = reference.ticks_ns - previous_ticks_ns;
        let mut report = self.step_with_resource_feedback(dt, desired_targets, feedback)?;
        report.temporal = Some(AllostasisTemporalReport {
            clock_domain: reference.domain.clone(),
            clock_ticks_ns: reference.ticks_ns,
            clock_resolution_ns: reference.resolution_ns,
            dt_ns,
            suspend_semantics: reference.suspend_semantics,
            resource_state: feedback.state(),
            adaptation_rate_scale: feedback.adaptation_rate_scale(),
            resource_temporal_evidence: feedback.temporal_evidence(),
        });
        *clock = candidate_clock;
        Ok(report)
    }

    fn step_with_rate_scale(
        &mut self,
        dt: f64,
        desired_targets: &[(AllostasisRegionId, f64)],
        adaptation_rate_scale: f64,
    ) -> Result<AllostasisSystemReport, AllostasisError> {
        let region_ids = self.validated_region_ids()?;
        if !dt.is_finite() || dt <= 0.0 {
            return Err(AllostasisError::InvalidValue("time_step"));
        }

        let mut supplied = BTreeMap::new();
        for (id, target) in desired_targets {
            if !target.is_finite() {
                return Err(AllostasisError::InvalidValue("desired_target"));
            }
            if !region_ids.contains(id) {
                return Err(AllostasisError::MissingRegion(*id));
            }
            if supplied.insert(*id, *target).is_some() {
                return Err(AllostasisError::DuplicateDesiredTarget(*id));
            }
        }

        // Compute on a cloned candidate state; commit only if every region succeeds.
        let mut candidate = self.regions.clone();
        let mut reports = Vec::with_capacity(candidate.len());
        for region in &mut candidate {
            let desired_target = supplied
                .get(&region.id)
                .copied()
                .unwrap_or(region.desired_target);
            reports.push(region.step_with_rate_scale(dt, desired_target, adaptation_rate_scale)?);
        }
        self.regions = candidate;
        Ok(AllostasisSystemReport {
            regions: reports,
            temporal: None,
        })
    }
}

fn validated_resource_rate_scale(
    feedback: &AllostaticResourceFeedback,
) -> Result<f64, AllostasisError> {
    let scale = feedback.adaptation_rate_scale;
    let state_matches_scale = match feedback.state {
        AllostaticResourceState::Available => scale == 1.0,
        AllostaticResourceState::Pressure => scale.is_finite() && (0.0..1.0).contains(&scale),
        AllostaticResourceState::Scarcity | AllostaticResourceState::Unknown(_) => scale == 0.0,
    };

    if feedback.enforcement != BudgetEnforcement::AdvisoryOnly
        || !scale.is_finite()
        || !(0.0..=1.0).contains(&scale)
        || !state_matches_scale
    {
        return Err(AllostasisError::InvalidValue("resource_feedback"));
    }

    Ok(scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(id: u32, target: f64) -> AllostaticRegion {
        AllostaticRegion {
            id,
            target,
            reference_target: target,
            desired_target: target,
            lower_target_bound: -2.0,
            upper_target_bound: 2.0,
            persistence_tau: 5.0,
            persistence_memory: 0.0,
            activation_threshold: 0.5,
            deactivation_threshold: 0.05,
            adaptation_active: false,
            adaptation_gain: 0.5,
            max_target_change_rate: 0.1,
            adaptation_reserve: 10.0,
            adaptation_cost_per_unit: 0.25,
            allostatic_load: 0.0,
            maintenance_load_rate: 0.02,
            load_recovery_rate: 0.05,
        }
    }

    fn resource_feedback(state: AllostaticResourceState, scale: f64) -> AllostaticResourceFeedback {
        AllostaticResourceFeedback {
            state,
            adaptation_rate_scale: scale,
            hard_headroom_bytes: Some(2_048),
            soft_headroom_bytes: Some(1_024),
            enforcement: BudgetEnforcement::AdvisoryOnly,
            temporal_evidence: CgroupBudgetTemporalAssessment {
                current: crate::temporal_regulation::TemporalAssessment::Fresh { age_ns: 0 },
                hard_limit: crate::temporal_regulation::TemporalAssessment::Fresh { age_ns: 0 },
                soft_pressure_threshold: crate::temporal_regulation::TemporalAssessment::Fresh {
                    age_ns: 0,
                },
                sequence_qualified: true,
            },
        }
    }

    fn adapting_system() -> AllostasisSystem {
        let mut r = region(1, 0.0);
        r.persistence_memory = 1.0;
        r.adaptation_active = true;
        AllostasisSystem { regions: vec![r] }
    }

    fn control_reference(ticks_ns: u128) -> TemporalReference {
        TemporalReference {
            domain: crate::temporal_regulation::ClockDomain {
                source: "linux-monotonic-test".to_owned(),
                epoch: "boot-test:process-test".to_owned(),
            },
            ticks_ns,
            resolution_ns: 1,
            suspend_semantics: crate::temporal_regulation::SuspendSemantics::ExcludesSuspend,
        }
    }

    fn control_step_policy() -> TemporalStepPolicy {
        TemporalStepPolicy {
            max_step_ns: 1_000_000_000,
        }
    }

    #[test]
    fn temporal_allostasis_commits_clock_only_after_successful_state_transition() {
        let mut system = adapting_system();
        let mut clock = TemporalStepClock::default();
        clock.reset(&control_reference(1_000)).unwrap();
        let next = control_reference(100_001_000);
        let feedback = resource_feedback(AllostaticResourceState::Available, 1.0);

        assert_eq!(
            system.step_with_temporal_resource_feedback(
                &mut clock,
                &next,
                control_step_policy(),
                &[(999, 1.0)],
                &feedback,
            ),
            Err(AllostasisError::MissingRegion(999))
        );

        let report = system
            .step_with_temporal_resource_feedback(
                &mut clock,
                &next,
                control_step_policy(),
                &[(1, 1.0)],
                &feedback,
            )
            .unwrap();
        let temporal = report.temporal.as_ref().unwrap();
        assert_eq!(temporal.clock_domain, next.domain);
        assert_eq!(temporal.clock_ticks_ns, next.ticks_ns);
        assert_eq!(temporal.dt_ns, 100_000_000);
        assert_eq!(temporal.resource_state, feedback.state());
        assert_eq!(
            temporal.resource_temporal_evidence,
            feedback.temporal_evidence()
        );
        assert!(temporal.resource_temporal_evidence.is_sequence_qualified());
        assert_eq!(
            clock.advance(&next, control_step_policy()),
            Err(TemporalError::ZeroStep)
        );
    }

    #[test]
    fn temporal_allostasis_rejects_suspend_inclusive_control_clock() {
        let mut system = adapting_system();
        let mut clock = TemporalStepClock::default();
        clock.reset(&control_reference(1_000)).unwrap();
        let mut resumed = control_reference(2_000);
        resumed.suspend_semantics = crate::temporal_regulation::SuspendSemantics::IncludesSuspend;
        assert_eq!(
            system.step_with_temporal_resource_feedback(
                &mut clock,
                &resumed,
                control_step_policy(),
                &[(1, 1.0)],
                &resource_feedback(AllostaticResourceState::Available, 1.0)
            ),
            Err(AllostasisError::Temporal(
                TemporalError::SuspendIncludedInControlClock
            ))
        );
    }

    #[test]
    fn full_resource_scale_is_equivalent_to_legacy_step() {
        let mut legacy = adapting_system();
        let mut feedback_path = adapting_system();
        let desired = [(1, 1.0)];
        let legacy_report = legacy.step(0.1, &desired).unwrap();
        let feedback_report = feedback_path
            .step_with_resource_feedback(
                0.1,
                &desired,
                &resource_feedback(AllostaticResourceState::Available, 1.0),
            )
            .unwrap();

        assert_eq!(legacy_report, feedback_report);
        assert_eq!(legacy, feedback_path);
    }

    #[test]
    fn pressure_scales_even_a_rate_saturated_controller() {
        let mut full_rate = adapting_system();
        let mut pressured = adapting_system();
        full_rate.regions[0].adaptation_gain = 10.0;
        pressured.regions[0].adaptation_gain = 10.0;

        let full = full_rate.step(0.1, &[(1, 1.0)]).unwrap();
        let reduced = pressured
            .step_with_resource_feedback(
                0.1,
                &[(1, 1.0)],
                &resource_feedback(AllostaticResourceState::Pressure, 0.25),
            )
            .unwrap();

        assert!(
            (reduced.regions[0].target_change - full.regions[0].target_change * 0.25).abs() < 1e-12
        );
        assert!(
            (reduced.regions[0].adaptation_energy_spent
                - full.regions[0].adaptation_energy_spent * 0.25)
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn scarcity_and_unknown_feedback_block_target_adaptation_without_spending_reserve() {
        for (state, scale) in [
            (AllostaticResourceState::Scarcity, 0.0),
            (
                AllostaticResourceState::Unknown(
                    crate::allostatic_resource_feedback::AllostaticResourceFeedbackUnavailable::HardLimitUnbounded,
                ),
                0.0,
            ),
        ] {
            let mut system = adapting_system();
            let reserve_before = system.regions[0].adaptation_reserve;
            let report = system
                .step_with_resource_feedback(
                    0.1,
                    &[(1, 1.0)],
                    &resource_feedback(state, scale),
                )
                .unwrap();

            assert_eq!(report.regions[0].target_change, 0.0);
            assert_eq!(report.regions[0].adaptation_energy_spent, 0.0);
            assert_eq!(system.regions[0].adaptation_reserve, reserve_before);
        }
    }

    #[test]
    fn inconsistent_resource_feedback_is_rejected_without_mutation() {
        let mut system = adapting_system();
        let before = system.clone();
        let invalid = resource_feedback(AllostaticResourceState::Scarcity, 0.5);

        assert_eq!(
            system.step_with_resource_feedback(0.1, &[(1, 1.0)], &invalid),
            Err(AllostasisError::InvalidValue("resource_feedback"))
        );
        assert_eq!(system, before);
    }

    #[test]
    fn non_finite_resource_feedback_is_rejected_without_mutation() {
        let mut system = adapting_system();
        let before = system.clone();
        let mut invalid = resource_feedback(AllostaticResourceState::Available, 1.0);
        invalid.adaptation_rate_scale = f64::NAN;

        assert_eq!(
            system.step_with_resource_feedback(0.1, &[(1, 1.0)], &invalid),
            Err(AllostasisError::InvalidValue("resource_feedback"))
        );
        assert_eq!(system, before);
    }

    #[test]
    fn resource_feedback_preserves_atomicity_when_a_later_region_fails() {
        let first = region(1, 0.0);
        let second = AllostaticRegion {
            reference_target: -2.0,
            persistence_memory: 1.0,
            adaptation_active: true,
            maintenance_load_rate: f64::MAX,
            ..region(2, 0.0)
        };
        let mut system = AllostasisSystem {
            regions: vec![first, second],
        };
        let before = system.clone();
        let feedback = resource_feedback(AllostaticResourceState::Pressure, 0.25);

        assert_eq!(
            system.step_with_resource_feedback(2.0, &[(1, 1.0), (2, 1.0)], &feedback),
            Err(AllostasisError::NumericOverflow(2))
        );
        assert_eq!(system, before);
    }

    #[test]
    fn desired_target_updates_match_region_ids_not_vector_order() {
        let mut system = AllostasisSystem {
            regions: vec![region(90, 0.5), region(10, 0.5), region(40, 0.5)],
        };
        let report = system.step(0.1, &[(40, 0.7), (90, 0.3)]).unwrap();

        assert_eq!(report.regions[0].region_id, 90);
        assert_eq!(report.regions[0].desired_target, 0.3);
        assert_eq!(report.regions[1].region_id, 10);
        assert_eq!(report.regions[1].desired_target, 0.5);
        assert_eq!(report.regions[2].region_id, 40);
        assert_eq!(report.regions[2].desired_target, 0.7);
    }

    #[test]
    fn short_transient_does_not_move_the_defended_target() {
        let mut r = region(1, 0.0);
        let report = r.step(0.1, 1.0).unwrap();
        assert!(!report.adaptation_active);
        assert_eq!(report.target_after, 0.0);
        assert!(report.persistence_memory.abs() < r.activation_threshold);
    }

    #[test]
    fn short_pulse_matrix_is_rejected_across_slow_persistence_settings() {
        for tau in [5.0, 8.0, 10.0] {
            for duration in [1.0, 3.0] {
                let mut r = region(1, 0.0);
                r.persistence_tau = tau;
                for _ in 0..(duration / 0.1) as usize {
                    r.step(0.1, 1.0).unwrap();
                }
                assert_eq!(r.target, 0.0, "tau={tau}, duration={duration}");
            }
        }
    }

    #[test]
    fn stationary_periodic_noise_does_not_trigger_allostatic_drift() {
        for amplitude in [0.05, 0.15, 0.30] {
            for period in [2.0, 5.0, 20.0, 50.0] {
                let mut r = region(1, 0.5);
                for step in 0..1000 {
                    let time = step as f64 * 0.1;
                    let desired =
                        0.5 + amplitude * (2.0 * std::f64::consts::PI * time / period).sin();
                    let report = r.step(0.1, desired).unwrap();
                    assert!(!report.adaptation_active);
                    assert!((report.target_after - 0.5).abs() < 1e-12);
                }
            }
        }
    }

    #[test]
    fn bounded_pseudorandom_noise_is_rejected_across_fixed_seeds() {
        for initial_seed in [1_u64, 7, 42, 2026] {
            for amplitude in [0.05, 0.15, 0.30] {
                let mut seed = initial_seed;
                let mut r = region(1, 0.5);
                for _ in 0..5000 {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let unit = (seed >> 11) as f64 / 9_007_199_254_740_992.0;
                    let desired = 0.5 + (2.0 * unit - 1.0) * amplitude;
                    let report = r.step(0.1, desired).unwrap();
                    assert!(!report.adaptation_active);
                    assert!((report.target_after - 0.5).abs() < 1e-12);
                }
            }
        }
    }

    #[test]
    fn timestep_refinement_preserves_long_horizon_target_tracking() {
        let mut final_targets = Vec::new();
        for dt in [0.1, 0.05, 0.025, 0.0125] {
            let mut r = region(1, 0.0);
            for _ in 0..(20.0 / dt) as usize {
                r.step(dt, 1.0).unwrap();
            }
            final_targets.push(r.target);
        }
        let minimum = final_targets.iter().copied().fold(f64::INFINITY, f64::min);
        let maximum = final_targets
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(maximum - minimum < 0.003);
    }

    #[test]
    fn persistent_shift_activates_bounded_local_target_adaptation() {
        let mut r = region(1, 0.0);
        let mut previous = r.target;
        let mut activated = false;
        for _ in 0..200 {
            let report = r.step(0.1, 1.0).unwrap();
            activated |= report.adaptation_active;
            assert!(report.target_after >= previous - 1e-12);
            assert!(report.target_after <= 2.0);
            assert!(report.target_change.abs() <= 0.01 + 1e-12);
            previous = report.target_after;
        }
        assert!(activated);
        assert!(r.target > 0.5);
        assert!(r.target <= 1.0 + 1e-12);
    }

    #[test]
    fn delayed_persistence_cannot_push_target_past_current_local_cue() {
        let mut r = region(1, 0.0);
        for _ in 0..300 {
            let report = r.step(0.1, 1.0).unwrap();
            assert!(report.target_after <= 1.0 + 1e-12);
        }
        assert!(r.target <= 1.0 + 1e-12);
    }

    #[test]
    fn hysteresis_remains_active_through_delayed_memory_sign_reversal() {
        let mut r = region(1, 0.0);
        r.persistence_memory = 0.45;
        r.adaptation_active = true;
        let first = r.step(0.01, -1.0).unwrap();
        assert!(first.adaptation_active);
        assert!(first.persistence_memory > 0.0);
        assert_eq!(first.target_change, 0.0);

        for _ in 0..1000 {
            let report = r.step(0.01, -1.0).unwrap();
            assert!(report.adaptation_active);
        }
        assert!(r.target < 0.0);
    }

    #[test]
    fn reversal_allows_target_to_move_back_toward_the_new_niche() {
        let mut r = region(1, 0.0);
        for _ in 0..200 {
            r.step(0.1, 1.0).unwrap();
        }
        let adapted = r.target;
        assert!(adapted > 0.5);
        for _ in 0..200 {
            r.step(0.1, -1.0).unwrap();
        }
        assert!(r.target < adapted);
    }

    #[test]
    fn hysteresis_releases_when_current_local_residual_enters_deadband() {
        let mut r = region(1, 0.0);
        r.persistence_memory = 0.7;
        r.adaptation_active = true;
        let report = r.step(0.1, 0.01).unwrap();
        assert!(report.persistence_memory.abs() > r.deactivation_threshold);
        assert!(!report.adaptation_active);
    }

    #[test]
    fn short_adaptive_response_recovers_after_local_environment_reverses() {
        let mut r = region(1, 0.0);
        r.persistence_tau = 2.0;
        for _ in 0..30 {
            r.step(0.1, 1.0).unwrap();
        }
        assert!(r.target > 0.1);
        for _ in 0..200 {
            r.step(0.1, 0.0).unwrap();
        }
        assert!(r.target <= r.deactivation_threshold + 1e-3);
    }

    #[test]
    fn neighboring_regions_keep_independent_targets() {
        let mut system = AllostasisSystem {
            regions: vec![region(1, 0.0), region(2, 0.0)],
        };
        for _ in 0..200 {
            system.step(0.1, &[(1, 1.0), (2, -1.0)]).unwrap();
        }
        assert!(system.regions[0].target > 0.5);
        assert!(system.regions[1].target < -0.5);
        assert!(system.regions[0].target > system.regions[1].target);
    }

    #[test]
    fn parameter_sweep_respects_rate_bounds_and_finite_adaptation_budgets() {
        for gain in [0.25, 0.5, 1.0] {
            for max_rate in [0.05, 0.1, 0.2] {
                for cost in [0.1, 0.25, 0.5] {
                    for reserve in [0.05, 0.25, 1.0] {
                        let mut r = region(1, 0.0);
                        r.adaptation_gain = gain;
                        r.max_target_change_rate = max_rate;
                        r.adaptation_cost_per_unit = cost;
                        r.adaptation_reserve = reserve;
                        let initial_reserve = reserve;
                        let mut total_spent = 0.0;
                        for _ in 0..400 {
                            let reserve_before = r.adaptation_reserve;
                            let report = r.step(0.1, 1.0).unwrap();
                            total_spent += report.adaptation_energy_spent;
                            assert!(report.target_after >= -2.0);
                            assert!(report.target_after <= 2.0);
                            assert!(report.target_change.abs() <= max_rate * 0.1 + 1e-12);
                            assert!(report.adaptation_energy_spent <= reserve_before + 1e-12);
                            assert!(report.adaptation_reserve_remaining >= 0.0);
                            assert!(report.allostatic_load_after.is_finite());
                        }
                        assert!(
                            (initial_reserve - total_spent - r.adaptation_reserve).abs() < 1e-12
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn sixteen_regions_preserve_opposing_local_adaptations() {
        let regions = (0..16).map(|id| region(id, 0.0)).collect();
        let mut system = AllostasisSystem { regions };
        let desired: Vec<_> = (0..16)
            .map(|id| (id, if id % 2 == 0 { 1.0 } else { -1.0 }))
            .collect();
        for _ in 0..200 {
            system.step(0.1, &desired).unwrap();
        }
        for (id, region) in system.regions.iter().enumerate() {
            if id % 2 == 0 {
                assert!(region.target > 0.9);
            } else {
                assert!(region.target < -0.9);
            }
        }
    }

    #[test]
    fn adaptation_reserve_and_allostatic_load_ledgers_close() {
        let mut r = region(1, 0.0);
        r.adaptation_reserve = 0.01;
        r.maintenance_load_rate = 0.0;
        let mut spent = 0.0;
        for _ in 0..100 {
            let report = r.step(0.1, 1.0).unwrap();
            spent += report.adaptation_energy_spent;
            assert!(report.adaptation_reserve_remaining >= 0.0);
            assert!(report.allostatic_load_after >= 0.0);
        }
        assert!((0.01 - spent - r.adaptation_reserve).abs() < 1e-12);
        assert_eq!(r.adaptation_reserve, 0.0);
    }

    #[test]
    fn load_accrual_and_recovery_are_explicit_and_separate_from_energy() {
        let mut r = region(1, 0.0);
        r.maintenance_load_rate = 0.1;
        r.load_recovery_rate = 0.0;
        let mut first = None;
        for _ in 0..100 {
            let report = r.step(0.1, 1.0).unwrap();
            if report.load_accrued > 0.0 {
                first = Some(report);
            }
        }
        let first = first.expect("persistent target displacement must accrue load");
        assert!(first.load_accrued > 0.0);
        assert_eq!(first.load_recovered, 0.0);

        r.load_recovery_rate = 1.0;
        let load_before = r.allostatic_load;
        let second = r.step(0.1, 1.0).unwrap();
        assert!(second.load_recovered > 0.0);
        assert!(
            (second.allostatic_load_after
                - (load_before + second.load_accrued - second.load_recovered))
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn exhausted_adaptation_reserve_stops_target_movement() {
        let mut r = region(1, 0.0);
        r.adaptation_reserve = 0.0;
        for _ in 0..100 {
            r.step(0.1, 1.0).unwrap();
        }
        assert_eq!(r.target, 0.0);
    }

    #[test]
    fn invalid_parameters_and_failed_region_updates_are_atomic() {
        let mut first = region(1, 0.0);
        let before_first = first.clone();
        let mut second = region(2, 0.0);
        second.deactivation_threshold = second.activation_threshold;
        let before_second = second.clone();
        let mut system = AllostasisSystem {
            regions: vec![first.clone(), second.clone()],
        };
        assert!(matches!(
            system.step(0.1, &[(1, 1.0)]),
            Err(AllostasisError::InvalidValue(_))
        ));
        assert_eq!(system.regions[0], before_first);
        assert_eq!(system.regions[1], before_second);

        first.persistence_tau = f64::NAN;
        assert!(matches!(
            first.step(0.1, 1.0),
            Err(AllostasisError::InvalidValue(_))
        ));
    }

    #[test]
    fn duplicate_and_unknown_desired_target_updates_are_rejected() {
        let mut system = AllostasisSystem {
            regions: vec![region(1, 0.0)],
        };
        assert_eq!(
            system.step(0.1, &[(1, 0.5), (1, 0.7)]),
            Err(AllostasisError::DuplicateDesiredTarget(1))
        );
        assert_eq!(
            system.step(0.1, &[(2, 0.5)]),
            Err(AllostasisError::MissingRegion(2))
        );
    }

    #[test]
    fn numeric_failure_in_later_region_does_not_commit_earlier_updates() {
        let first = region(1, 0.0);
        let second = AllostaticRegion {
            reference_target: -2.0,
            persistence_memory: 1.0,
            adaptation_active: true,
            maintenance_load_rate: f64::MAX,
            ..region(2, 0.0)
        };
        let mut system = AllostasisSystem {
            regions: vec![first, second],
        };
        let before = system.clone();
        assert_eq!(
            system.step(2.0, &[(1, 1.0), (2, 1.0)]),
            Err(AllostasisError::NumericOverflow(2))
        );
        assert_eq!(system, before);
    }

    #[test]
    fn deterministic_replay_produces_identical_reports_and_states() {
        let initial = AllostasisSystem {
            regions: vec![region(1, 0.0), region(2, 0.2)],
        };
        let mut a = initial.clone();
        let mut b = initial;
        for _ in 0..100 {
            let updates = [(1, 1.0), (2, -0.8)];
            assert_eq!(
                a.step(0.1, &updates).unwrap(),
                b.step(0.1, &updates).unwrap()
            );
        }
        assert_eq!(a, b);
    }
}
