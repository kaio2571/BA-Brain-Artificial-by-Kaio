// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Experimental, atomic integration of local signals, phenotype plasticity,
//! fast homeostasis and slow allostasis.
//!
//! The module is a deterministic developmental-substrate experiment. It does
//! not read host sensors, schedule work, persist memory, execute components or
//! modify the operating system. External callers supply dt and local signal
//! state. AllostaticRegion owns the defended target; homeostasis receives that
//! target as a read-only value for the current tick.

use crate::allostasis::{
    AllostasisError, AllostasisRegionId, AllostasisStepReport, AllostasisSystem,
};
use crate::allostatic_resource_feedback::{AllostaticResourceFeedback, AllostaticResourceState};
use crate::homeostasis::{HomeostasisError, RegionHomeostasisReport};
use crate::signal_ecology::{SignalEcology, SignalError, SignalReceptor, SignalStepReport};
use crate::temporal_regulation::{
    ClockDomain, SuspendSemantics, TemporalError, TemporalReference, TemporalStepClock,
    TemporalStepPolicy,
};
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter};

#[derive(Clone, Debug, PartialEq)]
pub struct AdaptivePhenotype {
    pub region_id: u32,
    pub axes: [f64; 2],
    pub sensitivity: [f64; 2],
    pub learning_rate: f64,
    /// Maximum absolute change on either axis in one committed tick.
    pub max_change_per_step: f64,
    /// Independent reserve for phenotype plasticity.
    pub plasticity_reserve: f64,
    /// Phenotype-cost units consumed per absolute axis change.
    pub cost_per_unit: f64,
}

impl AdaptivePhenotype {
    pub fn validate(&self) -> Result<(), IntegratedAdaptiveLoopError> {
        if self.axes.iter().any(|value| !unit_interval(*value))
            || self.sensitivity.iter().any(|value| !unit_interval(*value))
            || !unit_interval(self.learning_rate)
            || !unit_interval(self.max_change_per_step)
            || !self.plasticity_reserve.is_finite()
            || self.plasticity_reserve < 0.0
            || !self.cost_per_unit.is_finite()
            || self.cost_per_unit <= 0.0
        {
            return Err(IntegratedAdaptiveLoopError::InvalidPhenotype(
                self.region_id,
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegionalAdaptivePolicy {
    pub region_id: u32,
    /// Maps local receptor response to the next allostatic desired target.
    pub allostatic_target_offset: f64,
    pub allostatic_target_gain: f64,
    /// Maps receptor response to each local phenotype axis.
    pub phenotype_target_offset: [f64; 2],
    pub phenotype_target_gain: [f64; 2],
    /// Disturbance applied to the homeostatic state this tick.
    pub homeostatic_disturbance_rate: f64,
    pub homeostatic_tolerance: f64,
}

impl RegionalAdaptivePolicy {
    fn validate(&self) -> Result<(), IntegratedAdaptiveLoopError> {
        let values = [
            self.allostatic_target_offset,
            self.allostatic_target_gain,
            self.phenotype_target_offset[0],
            self.phenotype_target_offset[1],
            self.phenotype_target_gain[0],
            self.phenotype_target_gain[1],
            self.homeostatic_disturbance_rate,
            self.homeostatic_tolerance,
        ];
        if values.iter().any(|value| !value.is_finite()) || self.homeostatic_tolerance < 0.0 {
            return Err(IntegratedAdaptiveLoopError::InvalidPolicy(self.region_id));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhenotypePlasticityReport {
    pub axes_before: [f64; 2],
    pub axes_after: [f64; 2],
    pub requested_cost: f64,
    pub applied_cost: f64,
    pub reserve_remaining: f64,
    pub reserve_scale: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntegratedRegionReport {
    pub region_id: u32,
    pub receptor_response: f64,
    pub defended_target_used_this_tick: f64,
    pub desired_target_for_next_tick: f64,
    pub phenotype: PhenotypePlasticityReport,
    pub homeostasis: RegionHomeostasisReport,
    pub allostasis: AllostasisStepReport,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntegratedAdaptiveTemporalReport {
    pub clock_domain: ClockDomain,
    pub clock_ticks_ns: u128,
    pub clock_resolution_ns: u64,
    pub dt_ns: u128,
    pub suspend_semantics: SuspendSemantics,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntegratedAdaptiveCycleReport {
    pub tick_before: u64,
    pub tick_after: u64,
    pub resource_state: Option<AllostaticResourceState>,
    pub adaptation_rate_scale: f64,
    pub temporal: Option<IntegratedAdaptiveTemporalReport>,
    pub signal: SignalStepReport,
    pub regions: Vec<IntegratedRegionReport>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IntegratedAdaptiveLoopError {
    InvalidTimeStep,
    InvalidResourceFeedback,
    Temporal(TemporalError),
    EmptySystem,
    TopologyMismatch,
    InvalidPhenotype(u32),
    InvalidPolicy(u32),
    DesiredTargetOutOfBounds(u32),
    PhenotypeTargetOutOfBounds(u32),
    NumericOverflow(u32),
    TickOverflow,
    Signal(SignalError),
    Homeostasis(HomeostasisError),
    Allostasis(AllostasisError),
}

impl Display for IntegratedAdaptiveLoopError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for IntegratedAdaptiveLoopError {}

/// One local region remains tied to one signal, one fast regulator, one slow
/// defended target and one phenotype. No global averaging is performed.
#[derive(Clone, Debug, PartialEq)]
pub struct IntegratedAdaptiveLoop {
    pub signals: SignalEcology,
    pub homeostasis: crate::homeostasis::HomeostasisSystem,
    pub allostasis: AllostasisSystem,
    pub phenotypes: Vec<AdaptivePhenotype>,
    pub policies: Vec<RegionalAdaptivePolicy>,
    pub receptor: SignalReceptor,
    pub tick: u64,
}

impl IntegratedAdaptiveLoop {
    pub fn validate(&self, dt: f64) -> Result<(), IntegratedAdaptiveLoopError> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(IntegratedAdaptiveLoopError::InvalidTimeStep);
        }
        self.signals
            .validate(dt)
            .map_err(IntegratedAdaptiveLoopError::Signal)?;
        self.receptor
            .validate()
            .map_err(IntegratedAdaptiveLoopError::Signal)?;
        self.homeostasis
            .validate()
            .map_err(IntegratedAdaptiveLoopError::Homeostasis)?;
        self.allostasis
            .validate()
            .map_err(IntegratedAdaptiveLoopError::Allostasis)?;

        let signal_ids = self
            .signals
            .regions
            .iter()
            .map(|region| region.id)
            .collect::<BTreeSet<_>>();
        let homeostasis_ids = self
            .homeostasis
            .regions
            .iter()
            .map(|region| region.id)
            .collect::<BTreeSet<_>>();
        let allostasis_ids = self
            .allostasis
            .regions
            .iter()
            .map(|region| region.id)
            .collect::<BTreeSet<_>>();
        let phenotype_ids = self
            .phenotypes
            .iter()
            .map(|region| region.region_id)
            .collect::<BTreeSet<_>>();
        let policy_ids = self
            .policies
            .iter()
            .map(|region| region.region_id)
            .collect::<BTreeSet<_>>();

        if signal_ids.is_empty()
            || signal_ids.len() != self.signals.regions.len()
            || homeostasis_ids.len() != self.homeostasis.regions.len()
            || allostasis_ids.len() != self.allostasis.regions.len()
            || phenotype_ids.len() != self.phenotypes.len()
            || policy_ids.len() != self.policies.len()
            || signal_ids != homeostasis_ids
            || signal_ids != allostasis_ids
            || signal_ids != phenotype_ids
            || signal_ids != policy_ids
        {
            return Err(IntegratedAdaptiveLoopError::TopologyMismatch);
        }

        for phenotype in &self.phenotypes {
            phenotype.validate()?;
        }
        for policy in &self.policies {
            policy.validate()?;
        }
        Ok(())
    }

    /// Advance one staged tick. Every subsystem reads the start-of-tick state.
    ///
    /// Order:
    /// 1. sample local signal/receptor response;
    /// 2. fast homeostasis uses the current defended target (read-only);
    /// 3. phenotype plasticity spends only its own reserve;
    /// 4. signal transport/reaction advances the next signal state;
    /// 5. allostasis updates the defended target for the next tick.
    ///
    /// All work is performed on cloned candidates. State is committed only if
    /// every region, signal ledger and allostatic update succeeds.
    /// Advance a deterministic fixture tick without an external resource constraint.
    /// Production/host-fed callers should use step_with_resource_feedback.
    pub fn step(
        &mut self,
        dt: f64,
    ) -> Result<IntegratedAdaptiveCycleReport, IntegratedAdaptiveLoopError> {
        self.step_internal(dt, None)
    }

    /// Advance using the evidence-qualified advisory resource feedback produced
    /// by BA Core's temporal cgroup/metabolic cycle. Pressure reduces both
    /// phenotype plasticity and allostatic target adaptation; Scarcity/Unknown
    /// supply a zero scale and fail closed for optional adaptation.
    pub fn step_with_resource_feedback(
        &mut self,
        dt: f64,
        feedback: &AllostaticResourceFeedback,
    ) -> Result<IntegratedAdaptiveCycleReport, IntegratedAdaptiveLoopError> {
        self.step_internal(dt, Some(feedback))
    }

    /// Derive dt from a caller-owned active monotonic clock and commit that clock
    /// only after the complete integrated cycle succeeds. The caller must keep
    /// this TemporalStepClock across ticks and establish its epoch explicitly.
    pub fn step_with_temporal_resource_feedback(
        &mut self,
        clock: &mut TemporalStepClock,
        reference: &TemporalReference,
        step_policy: TemporalStepPolicy,
        feedback: &AllostaticResourceFeedback,
    ) -> Result<IntegratedAdaptiveCycleReport, IntegratedAdaptiveLoopError> {
        let mut candidate_clock = clock.clone();
        let previous_ticks_ns =
            candidate_clock
                .last_ticks_ns()
                .ok_or(IntegratedAdaptiveLoopError::Temporal(
                    TemporalError::InvalidClockDomain,
                ))?;
        let dt = candidate_clock
            .advance(reference, step_policy)
            .map_err(IntegratedAdaptiveLoopError::Temporal)?;
        let dt_ns = reference.ticks_ns.checked_sub(previous_ticks_ns).ok_or(
            IntegratedAdaptiveLoopError::Temporal(TemporalError::ClockRegression),
        )?;

        let mut report = self.step_internal(dt, Some(feedback))?;
        report.temporal = Some(IntegratedAdaptiveTemporalReport {
            clock_domain: reference.domain.clone(),
            clock_ticks_ns: reference.ticks_ns,
            clock_resolution_ns: reference.resolution_ns,
            dt_ns,
            suspend_semantics: reference.suspend_semantics,
        });
        *clock = candidate_clock;
        Ok(report)
    }

    fn step_internal(
        &mut self,
        dt: f64,
        feedback: Option<&AllostaticResourceFeedback>,
    ) -> Result<IntegratedAdaptiveCycleReport, IntegratedAdaptiveLoopError> {
        self.validate(dt)?;
        let adaptation_rate_scale = feedback
            .map(AllostaticResourceFeedback::adaptation_rate_scale)
            .unwrap_or(1.0);
        if !adaptation_rate_scale.is_finite() || !(0.0..=1.0).contains(&adaptation_rate_scale) {
            return Err(IntegratedAdaptiveLoopError::InvalidResourceFeedback);
        }
        let tick_after = self
            .tick
            .checked_add(1)
            .ok_or(IntegratedAdaptiveLoopError::TickOverflow)?;

        let mut candidate_signals = self.signals.clone();
        let mut candidate_homeostasis = self.homeostasis.clone();
        let mut candidate_allostasis = self.allostasis.clone();
        let mut candidate_phenotypes = self.phenotypes.clone();

        let mut desired_targets = Vec::with_capacity(self.signals.regions.len());
        let mut region_reports = Vec::with_capacity(self.signals.regions.len());

        for signal_region in &self.signals.regions {
            let region_id = signal_region.id;
            let policy = self
                .policies
                .iter()
                .find(|item| item.region_id == region_id)
                .ok_or(IntegratedAdaptiveLoopError::TopologyMismatch)?;
            let phenotype_index = candidate_phenotypes
                .iter()
                .position(|item| item.region_id == region_id)
                .ok_or(IntegratedAdaptiveLoopError::TopologyMismatch)?;
            let homeostasis_index = candidate_homeostasis
                .regions
                .iter()
                .position(|item| item.id == region_id)
                .ok_or(IntegratedAdaptiveLoopError::TopologyMismatch)?;
            let allostasis_region = self
                .allostasis
                .regions
                .iter()
                .find(|item| item.id == region_id)
                .ok_or(IntegratedAdaptiveLoopError::TopologyMismatch)?;

            let response = self
                .receptor
                .response(signal_region.concentration)
                .map_err(IntegratedAdaptiveLoopError::Signal)?;
            let desired_target =
                policy.allostatic_target_offset + policy.allostatic_target_gain * response;
            if !desired_target.is_finite()
                || desired_target < allostasis_region.lower_target_bound
                || desired_target > allostasis_region.upper_target_bound
            {
                return Err(IntegratedAdaptiveLoopError::DesiredTargetOutOfBounds(
                    region_id,
                ));
            }

            let phenotype_targets = [
                policy.phenotype_target_offset[0] + policy.phenotype_target_gain[0] * response,
                policy.phenotype_target_offset[1] + policy.phenotype_target_gain[1] * response,
            ];
            if phenotype_targets.iter().any(|value| !unit_interval(*value)) {
                return Err(IntegratedAdaptiveLoopError::PhenotypeTargetOutOfBounds(
                    region_id,
                ));
            }

            // Homeostasis reads the old defended target. It does not own or store it.
            let defended_target = allostasis_region.target;
            let homeostasis_report = candidate_homeostasis.regions[homeostasis_index]
                .step_with_target(
                    dt,
                    policy.homeostatic_disturbance_rate,
                    policy.homeostatic_tolerance,
                    defended_target,
                )
                .map_err(IntegratedAdaptiveLoopError::Homeostasis)?;

            let phenotype = &mut candidate_phenotypes[phenotype_index];
            let axes_before = phenotype.axes;
            let mut requested_delta = [0.0; 2];
            let mut requested_cost = 0.0;
            for axis in 0..2 {
                let raw_delta = (phenotype_targets[axis] - phenotype.axes[axis])
                    * phenotype.sensitivity[axis]
                    * phenotype.learning_rate
                    * dt
                    * adaptation_rate_scale;
                if !raw_delta.is_finite() {
                    return Err(IntegratedAdaptiveLoopError::NumericOverflow(region_id));
                }
                requested_delta[axis] = raw_delta.clamp(
                    -phenotype.max_change_per_step,
                    phenotype.max_change_per_step,
                );
                requested_cost += requested_delta[axis].abs() * phenotype.cost_per_unit;
            }
            if !requested_cost.is_finite() {
                return Err(IntegratedAdaptiveLoopError::NumericOverflow(region_id));
            }
            let reserve_scale = if requested_cost <= 0.0 {
                1.0
            } else {
                (phenotype.plasticity_reserve / requested_cost).min(1.0)
            };
            let mut applied_cost = 0.0;
            for (axis, requested_change) in requested_delta.iter().enumerate() {
                let change = *requested_change * reserve_scale;
                let next = phenotype.axes[axis] + change;
                if !next.is_finite() || !unit_interval(next) {
                    return Err(IntegratedAdaptiveLoopError::NumericOverflow(region_id));
                }
                phenotype.axes[axis] = next;
                applied_cost += change.abs() * phenotype.cost_per_unit;
            }
            if !applied_cost.is_finite() || applied_cost > phenotype.plasticity_reserve + 1e-9 {
                return Err(IntegratedAdaptiveLoopError::NumericOverflow(region_id));
            }
            phenotype.plasticity_reserve = (phenotype.plasticity_reserve - applied_cost).max(0.0);
            desired_targets.push((region_id as AllostasisRegionId, desired_target));

            region_reports.push(IntegratedRegionReport {
                region_id,
                receptor_response: response,
                defended_target_used_this_tick: defended_target,
                desired_target_for_next_tick: desired_target,
                phenotype: PhenotypePlasticityReport {
                    axes_before,
                    axes_after: phenotype.axes,
                    requested_cost,
                    applied_cost,
                    reserve_remaining: phenotype.plasticity_reserve,
                    reserve_scale,
                },
                homeostasis: homeostasis_report,
                // Filled after the atomic allostatic candidate update below.
                allostasis: AllostasisStepReport {
                    region_id,
                    target_before: defended_target,
                    target_after: defended_target,
                    desired_target,
                    persistence_memory: allostasis_region.persistence_memory,
                    adaptation_active: allostasis_region.adaptation_active,
                    target_change: 0.0,
                    adaptation_energy_spent: 0.0,
                    adaptation_reserve_remaining: allostasis_region.adaptation_reserve,
                    load_accrued: 0.0,
                    load_recovered: 0.0,
                    allostatic_load_after: allostasis_region.allostatic_load,
                },
            });
        }

        let signal_report = candidate_signals
            .step(dt)
            .map_err(IntegratedAdaptiveLoopError::Signal)?;
        let allostasis_report = match feedback {
            Some(resource_feedback) => candidate_allostasis.step_with_resource_feedback(
                dt,
                &desired_targets,
                resource_feedback,
            ),
            None => candidate_allostasis.step(dt, &desired_targets),
        }
        .map_err(IntegratedAdaptiveLoopError::Allostasis)?;

        for region_report in &mut region_reports {
            let allostatic = allostasis_report
                .regions
                .iter()
                .find(|item| item.region_id == region_report.region_id)
                .copied()
                .ok_or(IntegratedAdaptiveLoopError::TopologyMismatch)?;
            region_report.allostasis = allostatic;
        }

        self.signals = candidate_signals;
        self.homeostasis = candidate_homeostasis;
        self.allostasis = candidate_allostasis;
        self.phenotypes = candidate_phenotypes;
        let tick_before = self.tick;
        self.tick = tick_after;

        Ok(IntegratedAdaptiveCycleReport {
            tick_before,
            tick_after,
            resource_state: feedback.map(AllostaticResourceFeedback::state),
            adaptation_rate_scale,
            temporal: None,
            signal: signal_report,
            regions: region_reports,
        })
    }
}

fn unit_interval(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::allostasis::AllostaticRegion;
    use crate::homeostasis::{HomeostasisSystem, HomeostaticRegion};
    use crate::signal_ecology::{SignalEdge, SignalRegion};

    fn scarcity_feedback() -> AllostaticResourceFeedback {
        use crate::cgroup_memory_budget::CgroupBudgetTemporalAssessment;
        use crate::metabolic_model::BudgetEnforcement;
        use crate::temporal_regulation::TemporalAssessment;

        AllostaticResourceFeedback {
            state: AllostaticResourceState::Scarcity,
            adaptation_rate_scale: 0.0,
            hard_headroom_bytes: Some(0),
            soft_headroom_bytes: Some(0),
            enforcement: BudgetEnforcement::AdvisoryOnly,
            temporal_evidence: CgroupBudgetTemporalAssessment {
                current: TemporalAssessment::Fresh { age_ns: 0 },
                hard_limit: TemporalAssessment::Fresh { age_ns: 0 },
                soft_pressure_threshold: TemporalAssessment::Fresh { age_ns: 0 },
                sequence_qualified: true,
            },
        }
    }

    fn pressure_feedback(scale: f64) -> AllostaticResourceFeedback {
        use crate::cgroup_memory_budget::CgroupBudgetTemporalAssessment;
        use crate::metabolic_model::BudgetEnforcement;
        use crate::temporal_regulation::TemporalAssessment;

        AllostaticResourceFeedback {
            state: AllostaticResourceState::Pressure,
            adaptation_rate_scale: scale,
            hard_headroom_bytes: Some(1_024),
            soft_headroom_bytes: Some(512),
            enforcement: BudgetEnforcement::AdvisoryOnly,
            temporal_evidence: CgroupBudgetTemporalAssessment {
                current: TemporalAssessment::Fresh { age_ns: 0 },
                hard_limit: TemporalAssessment::Fresh { age_ns: 0 },
                soft_pressure_threshold: TemporalAssessment::Fresh { age_ns: 0 },
                sequence_qualified: true,
            },
        }
    }

    fn region(id: u32, concentration: f64, defended_target: f64) -> IntegratedAdaptiveLoop {
        IntegratedAdaptiveLoop {
            signals: SignalEcology {
                regions: vec![SignalRegion {
                    id,
                    volume: 1.0,
                    concentration,
                    production_rate: 0.0,
                    uptake_rate: 0.0,
                    degradation_rate: 0.0,
                }],
                edges: Vec::<SignalEdge>::new(),
            },
            homeostasis: HomeostasisSystem {
                regions: vec![HomeostaticRegion {
                    id,
                    state: 0.5,
                    target: 0.5,
                    lower_bound: 0.0,
                    upper_bound: 1.0,
                    gain: 0.8,
                    max_adjustment_rate: 0.5,
                    energy_reserve: 10.0,
                    energy_cost_per_unit: 0.1,
                }],
            },
            allostasis: AllostasisSystem {
                regions: vec![AllostaticRegion {
                    id,
                    target: defended_target,
                    reference_target: defended_target,
                    desired_target: defended_target,
                    lower_target_bound: 0.0,
                    upper_target_bound: 1.0,
                    persistence_tau: 0.5,
                    persistence_memory: 0.0,
                    activation_threshold: 0.04,
                    deactivation_threshold: 0.01,
                    adaptation_active: false,
                    adaptation_gain: 1.0,
                    max_target_change_rate: 0.2,
                    adaptation_reserve: 10.0,
                    adaptation_cost_per_unit: 0.1,
                    allostatic_load: 0.0,
                    maintenance_load_rate: 0.01,
                    load_recovery_rate: 0.1,
                }],
            },
            phenotypes: vec![AdaptivePhenotype {
                region_id: id,
                axes: [0.5, 0.5],
                sensitivity: [1.0, 1.0],
                learning_rate: 0.5,
                max_change_per_step: 0.1,
                plasticity_reserve: 10.0,
                cost_per_unit: 0.2,
            }],
            policies: vec![RegionalAdaptivePolicy {
                region_id: id,
                allostatic_target_offset: 0.1,
                allostatic_target_gain: 1.0,
                phenotype_target_offset: [0.0, 1.0],
                phenotype_target_gain: [1.0, -1.0],
                homeostatic_disturbance_rate: 0.0,
                homeostatic_tolerance: 0.01,
            }],
            receptor: SignalReceptor {
                half_saturation: 0.5,
                cooperativity: 1.0,
                sensitivity: 1.0,
            },
            tick: 0,
        }
    }

    #[test]
    fn homeostasis_reads_the_old_defended_target_and_does_not_copy_it() {
        let mut organism = region(1, 0.9, 0.5);
        organism.homeostasis.regions[0].target = 0.25;
        let before_target = organism.homeostasis.regions[0].target;
        let report = organism.step(0.1).unwrap();
        assert_eq!(report.regions[0].defended_target_used_this_tick, 0.5);
        assert_eq!(organism.homeostasis.regions[0].target, before_target);
        assert!(report.regions[0].allostasis.target_after >= 0.5);
    }

    #[test]
    fn qualified_pressure_feedback_scales_both_slow_and_phenotype_plasticity() {
        let mut unconstrained = region(1, 0.9, 0.5);
        let mut constrained = unconstrained.clone();
        let baseline = unconstrained.step(0.1).unwrap();
        let feedback = pressure_feedback(0.5);
        let pressured = constrained
            .step_with_resource_feedback(0.1, &feedback)
            .unwrap();

        assert_eq!(
            pressured.resource_state,
            Some(AllostaticResourceState::Pressure)
        );
        assert_eq!(pressured.adaptation_rate_scale, 0.5);
        assert!(
            (pressured.regions[0].allostasis.target_change).abs()
                < (baseline.regions[0].allostasis.target_change).abs()
        );
        assert!(
            (pressured.regions[0].phenotype.axes_after[0]
                - pressured.regions[0].phenotype.axes_before[0])
                .abs()
                < (baseline.regions[0].phenotype.axes_after[0]
                    - baseline.regions[0].phenotype.axes_before[0])
                    .abs()
        );
        assert_eq!(
            constrained.phenotypes[0].axes,
            pressured.regions[0].phenotype.axes_after
        );
    }

    #[test]
    fn persistent_local_signal_drives_slow_allostasis_and_local_phenotype() {
        let mut organism = region(1, 0.9, 0.5);
        let mut final_receptor_response = 0.0;
        for _ in 0..30 {
            let report = organism.step(0.1).unwrap();
            final_receptor_response = report.regions[0].receptor_response;
        }
        assert!(organism.allostasis.regions[0].target > 0.65);
        assert!(organism.phenotypes[0].axes[0] > 0.60);
        assert!(organism.phenotypes[0].axes[0] < final_receptor_response);
        assert!(organism.phenotypes[0].plasticity_reserve < 10.0);
    }

    #[test]
    fn transient_signal_does_not_force_instantaneous_target_or_unbounded_change() {
        let mut organism = region(1, 0.9, 0.5);
        organism.step(0.1).unwrap();
        assert!(organism.allostasis.regions[0].target < 0.65);
        assert!(organism.phenotypes[0].axes[0] <= 0.6);
    }

    #[test]
    fn divergent_niches_retain_distinct_local_defended_targets() {
        let left = region(1, 0.1, 0.5);
        let right = region(2, 0.9, 0.5);
        let mut organism = IntegratedAdaptiveLoop {
            signals: SignalEcology {
                regions: vec![
                    left.signals.regions[0].clone(),
                    right.signals.regions[0].clone(),
                ],
                edges: Vec::new(),
            },
            homeostasis: HomeostasisSystem {
                regions: vec![
                    left.homeostasis.regions[0].clone(),
                    right.homeostasis.regions[0].clone(),
                ],
            },
            allostasis: AllostasisSystem {
                regions: vec![
                    left.allostasis.regions[0].clone(),
                    right.allostasis.regions[0].clone(),
                ],
            },
            phenotypes: vec![left.phenotypes[0].clone(), right.phenotypes[0].clone()],
            policies: vec![left.policies[0].clone(), right.policies[0].clone()],
            receptor: left.receptor,
            tick: 0,
        };
        for _ in 0..20 {
            organism.step(0.1).unwrap();
        }
        assert!(
            (organism.allostasis.regions[0].target - organism.allostasis.regions[1].target).abs()
                > 0.2
        );
    }

    #[test]
    fn downstream_allostasis_overflow_rolls_back_state_and_active_clock() {
        use crate::temporal_regulation::{
            ClockDomain, SuspendSemantics, TemporalReference, TemporalStepClock, TemporalStepPolicy,
        };

        let mut organism = region(1, 0.9, 0.5);
        organism.homeostasis.regions[0].state = 0.1;
        organism.homeostasis.regions[0].gain = 0.01;
        organism.allostasis.regions[0].maintenance_load_rate = f64::MAX;
        let before = organism.clone();

        let initial = TemporalReference {
            domain: ClockDomain {
                source: "integrated-loop-test".to_owned(),
                epoch: "test-epoch".to_owned(),
            },
            ticks_ns: 1_000_000_000,
            resolution_ns: 1,
            suspend_semantics: SuspendSemantics::ExcludesSuspend,
        };
        let mut clock = TemporalStepClock::default();
        clock.reset(&initial).unwrap();
        let next_reference = TemporalReference {
            ticks_ns: 11_000_000_000,
            ..initial.clone()
        };

        assert!(matches!(
            organism.step_with_temporal_resource_feedback(
                &mut clock,
                &next_reference,
                TemporalStepPolicy {
                    max_step_ns: 10_000_000_000,
                },
                &pressure_feedback(0.5),
            ),
            Err(IntegratedAdaptiveLoopError::Allostasis(
                AllostasisError::NumericOverflow(1)
            ))
        ));
        assert_eq!(organism, before);
        assert_eq!(clock.last_ticks_ns(), Some(initial.ticks_ns));
    }

    #[test]
    fn temporal_feedback_report_preserves_domain_and_commits_clock_after_success() {
        use crate::temporal_regulation::{
            ClockDomain, SuspendSemantics, TemporalReference, TemporalStepClock, TemporalStepPolicy,
        };

        let mut organism = region(1, 0.9, 0.5);
        let initial = TemporalReference {
            domain: ClockDomain {
                source: "integrated-loop-test".to_owned(),
                epoch: "test-epoch".to_owned(),
            },
            ticks_ns: 1_000_000_000,
            resolution_ns: 1,
            suspend_semantics: SuspendSemantics::ExcludesSuspend,
        };
        let mut clock = TemporalStepClock::default();
        clock.reset(&initial).unwrap();
        let next_reference = TemporalReference {
            ticks_ns: 1_100_000_000,
            ..initial.clone()
        };

        let report = organism
            .step_with_temporal_resource_feedback(
                &mut clock,
                &next_reference,
                TemporalStepPolicy {
                    max_step_ns: 100_000_000,
                },
                &pressure_feedback(0.5),
            )
            .unwrap();

        let temporal = report.temporal.unwrap();
        assert_eq!(temporal.clock_domain, initial.domain);
        assert_eq!(temporal.dt_ns, 100_000_000);
        assert_eq!(temporal.clock_ticks_ns, next_reference.ticks_ns);
        assert_eq!(
            report.resource_state,
            Some(AllostaticResourceState::Pressure)
        );
        assert_eq!(report.adaptation_rate_scale, 0.5);
        assert_eq!(clock.last_ticks_ns(), Some(next_reference.ticks_ns));
        assert_eq!(organism.tick, 1);
    }

    #[test]
    fn scarcity_feedback_blocks_optional_plasticity_but_homeostasis_still_corrects() {
        let mut organism = region(1, 0.9, 0.5);
        organism.homeostasis.regions[0].state = 0.1;
        let axes_before = organism.phenotypes[0].axes;
        let target_before = organism.allostasis.regions[0].target;
        let report = organism
            .step_with_resource_feedback(0.1, &scarcity_feedback())
            .unwrap();

        assert_eq!(
            report.resource_state,
            Some(AllostaticResourceState::Scarcity)
        );
        assert_eq!(report.adaptation_rate_scale, 0.0);
        assert_eq!(organism.phenotypes[0].axes, axes_before);
        assert_eq!(organism.allostasis.regions[0].target, target_before);
        assert!(organism.homeostasis.regions[0].state > 0.1);
    }

    #[test]
    fn signal_and_phenotype_ledgers_remain_finite_under_repeated_cycles() {
        let mut organism = region(1, 0.9, 0.5);
        let initial_mass = organism.signals.total_mass();
        for _ in 0..100 {
            let report = organism.step(0.1).unwrap();
            assert!(report.signal.mass_balance_residual.abs() < 1e-9);
            assert!(
                report.regions[0].phenotype.applied_cost
                    <= report.regions[0].phenotype.requested_cost + 1e-9
            );
            assert!(organism.phenotypes[0]
                .axes
                .iter()
                .all(|value| (0.0..=1.0).contains(value)));
        }
        assert!((organism.signals.total_mass() - initial_mass).abs() < 1e-9);
    }
}
