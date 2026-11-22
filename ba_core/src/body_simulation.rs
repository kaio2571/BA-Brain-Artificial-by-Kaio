// Copyright © 2026 K410Sh4. All rights reserved.
// SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

//! Deterministic synthetic placement experiments for asymmetric compute bodies.
//!
//! This module evaluates candidate placements. It does not discover hardware,
//! schedule real work, allocate memory, or change device/OS configuration.

use crate::body_awareness::DeviceKind;

use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaskDemand {
    pub work_units: f64,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub working_memory_bytes: u64,
    pub minimum_quality_fraction: f64,
    pub minimum_reliability_fraction: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntheticDevice {
    pub device_id: u32,
    pub kind: DeviceKind,
    /// Effective work units per millisecond before thermal throttling.
    pub throughput_work_units_per_ms: f64,
    pub memory_capacity_bytes: u64,
    /// Effective host-to-device bandwidth in bytes per millisecond.
    pub input_bandwidth_bytes_per_ms: f64,
    /// Effective device-to-host bandwidth in bytes per millisecond.
    pub output_bandwidth_bytes_per_ms: f64,
    pub queue_wait_ms: f64,
    pub synchronization_ms: f64,
    pub energy_mj_per_work_unit: f64,
    pub quality_fraction: f64,
    pub reliability_fraction: f64,
    /// 1.0 is nominal throughput; lower values model sustained throttling.
    pub thermal_throughput_factor: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementBlock {
    InsufficientMemory,
    QualityBelowRequirement,
    ReliabilityBelowRequirement,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacementAssessment {
    pub device_id: u32,
    pub kind: DeviceKind,
    pub feasible: bool,
    pub block: Option<PlacementBlock>,
    pub queue_wait_ms: f64,
    pub input_transfer_ms: f64,
    pub execution_ms: f64,
    pub output_transfer_ms: f64,
    pub synchronization_ms: f64,
    pub total_latency_ms: f64,
    pub energy_mj: f64,
    pub quality_fraction: f64,
    pub reliability_fraction: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimulationError {
    EmptyDeviceSet,
    InvalidTask(&'static str),
    InvalidDevice(u32, &'static str),
    DuplicateDevice(u32),
    UnsupportedComputeDevice(DeviceKind),
}

impl TaskDemand {
    pub fn validate(&self) -> Result<(), SimulationError> {
        if !self.work_units.is_finite() || self.work_units <= 0.0 {
            return Err(SimulationError::InvalidTask("work_units"));
        }
        if !valid_fraction(self.minimum_quality_fraction) {
            return Err(SimulationError::InvalidTask("minimum_quality_fraction"));
        }
        if !valid_fraction(self.minimum_reliability_fraction) {
            return Err(SimulationError::InvalidTask("minimum_reliability_fraction"));
        }
        if self.working_memory_bytes == 0 {
            return Err(SimulationError::InvalidTask("working_memory_bytes"));
        }
        Ok(())
    }
}

impl SyntheticDevice {
    pub fn validate(&self) -> Result<(), SimulationError> {
        let positive = [
            (
                "throughput_work_units_per_ms",
                self.throughput_work_units_per_ms,
            ),
            (
                "input_bandwidth_bytes_per_ms",
                self.input_bandwidth_bytes_per_ms,
            ),
            (
                "output_bandwidth_bytes_per_ms",
                self.output_bandwidth_bytes_per_ms,
            ),
        ];
        for (name, value) in positive {
            if !value.is_finite() || value <= 0.0 {
                return Err(SimulationError::InvalidDevice(self.device_id, name));
            }
        }
        let non_negative = [
            ("queue_wait_ms", self.queue_wait_ms),
            ("synchronization_ms", self.synchronization_ms),
            ("energy_mj_per_work_unit", self.energy_mj_per_work_unit),
        ];
        for (name, value) in non_negative {
            if !value.is_finite() || value < 0.0 {
                return Err(SimulationError::InvalidDevice(self.device_id, name));
            }
        }
        if self.memory_capacity_bytes == 0 {
            return Err(SimulationError::InvalidDevice(
                self.device_id,
                "memory_capacity_bytes",
            ));
        }
        if !valid_fraction(self.quality_fraction)
            || !valid_fraction(self.reliability_fraction)
            || !valid_fraction(self.thermal_throughput_factor)
            || self.thermal_throughput_factor == 0.0
        {
            return Err(SimulationError::InvalidDevice(self.device_id, "fraction"));
        }
        Ok(())
    }
}

/// Evaluate every device independently against the same task demand.
///
/// This is a single-task, no-contention model. It intentionally reports the
/// latency components separately and never collapses quality, reliability,
/// latency and energy into one opaque score.
pub fn simulate_placements(
    task: TaskDemand,
    devices: &[SyntheticDevice],
) -> Result<Vec<PlacementAssessment>, SimulationError> {
    task.validate()?;
    if devices.is_empty() {
        return Err(SimulationError::EmptyDeviceSet);
    }

    let mut device_ids = BTreeSet::new();
    for device in devices {
        device.validate()?;
        if !matches!(device.kind, DeviceKind::Cpu | DeviceKind::Gpu) {
            return Err(SimulationError::UnsupportedComputeDevice(device.kind));
        }
        if !device_ids.insert(device.device_id) {
            return Err(SimulationError::DuplicateDevice(device.device_id));
        }
    }

    Ok(devices.iter().map(|device| assess(task, *device)).collect())
}

fn assess(task: TaskDemand, device: SyntheticDevice) -> PlacementAssessment {
    let input_transfer_ms = task.input_bytes as f64 / device.input_bandwidth_bytes_per_ms;
    let output_transfer_ms = task.output_bytes as f64 / device.output_bandwidth_bytes_per_ms;
    let execution_ms =
        task.work_units / (device.throughput_work_units_per_ms * device.thermal_throughput_factor);
    let total_latency_ms = device.queue_wait_ms
        + input_transfer_ms
        + execution_ms
        + output_transfer_ms
        + device.synchronization_ms;
    let energy_mj = task.work_units * device.energy_mj_per_work_unit;

    let block = if task.working_memory_bytes > device.memory_capacity_bytes {
        Some(PlacementBlock::InsufficientMemory)
    } else if device.quality_fraction < task.minimum_quality_fraction {
        Some(PlacementBlock::QualityBelowRequirement)
    } else if device.reliability_fraction < task.minimum_reliability_fraction {
        Some(PlacementBlock::ReliabilityBelowRequirement)
    } else {
        None
    };

    PlacementAssessment {
        device_id: device.device_id,
        kind: device.kind,
        feasible: block.is_none(),
        block,
        queue_wait_ms: device.queue_wait_ms,
        input_transfer_ms,
        execution_ms,
        output_transfer_ms,
        synchronization_ms: device.synchronization_ms,
        total_latency_ms,
        energy_mj,
        quality_fraction: device.quality_fraction,
        reliability_fraction: device.reliability_fraction,
    }
}

/// True only when left is no worse on every reported objective and strictly
/// better on at least one. All dimensions must be compared without a hidden
/// weighting that could trade away a hard quality or reliability requirement.
pub fn dominates(left: &PlacementAssessment, right: &PlacementAssessment) -> bool {
    if !left.feasible || !right.feasible {
        return false;
    }
    let no_worse = left.total_latency_ms <= right.total_latency_ms
        && left.energy_mj <= right.energy_mj
        && left.quality_fraction >= right.quality_fraction
        && left.reliability_fraction >= right.reliability_fraction;
    let strictly_better = left.total_latency_ms < right.total_latency_ms
        || left.energy_mj < right.energy_mj
        || left.quality_fraction > right.quality_fraction
        || left.reliability_fraction > right.reliability_fraction;
    no_worse && strictly_better
}

/// Return indices of feasible, non-dominated candidates in original input order.
pub fn pareto_frontier(assessments: &[PlacementAssessment]) -> Vec<usize> {
    assessments
        .iter()
        .enumerate()
        .filter(|(index, candidate)| {
            candidate.feasible
                && !assessments.iter().enumerate().any(|(other_index, other)| {
                    other_index != *index && dominates(other, candidate)
                })
        })
        .map(|(index, _)| index)
        .collect()
}

fn valid_fraction(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1024 * 1024;

    fn task() -> TaskDemand {
        TaskDemand {
            work_units: 1_000.0,
            input_bytes: 100 * MIB,
            output_bytes: 10 * MIB,
            working_memory_bytes: 512 * MIB,
            minimum_quality_fraction: 0.95,
            minimum_reliability_fraction: 0.99,
        }
    }

    fn cpu() -> SyntheticDevice {
        SyntheticDevice {
            device_id: 1,
            kind: DeviceKind::Cpu,
            throughput_work_units_per_ms: 10.0,
            memory_capacity_bytes: 16 * 1024 * MIB,
            input_bandwidth_bytes_per_ms: 100_000_000.0,
            output_bandwidth_bytes_per_ms: 100_000_000.0,
            queue_wait_ms: 2.0,
            synchronization_ms: 0.0,
            energy_mj_per_work_unit: 0.8,
            quality_fraction: 0.99,
            reliability_fraction: 0.999,
            thermal_throughput_factor: 1.0,
        }
    }

    fn gpu(input_bandwidth: f64, output_bandwidth: f64) -> SyntheticDevice {
        SyntheticDevice {
            device_id: 2,
            kind: DeviceKind::Gpu,
            throughput_work_units_per_ms: 100.0,
            memory_capacity_bytes: 8 * 1024 * MIB,
            input_bandwidth_bytes_per_ms: input_bandwidth,
            output_bandwidth_bytes_per_ms: output_bandwidth,
            queue_wait_ms: 5.0,
            synchronization_ms: 3.0,
            energy_mj_per_work_unit: 0.3,
            quality_fraction: 0.98,
            reliability_fraction: 0.995,
            thermal_throughput_factor: 1.0,
        }
    }

    #[test]
    fn transfer_and_synchronization_can_make_cpu_faster_end_to_end() {
        let results = simulate_placements(task(), &[cpu(), gpu(1_048_576.0, 1_048_576.0)]).unwrap();
        assert!(results[0].feasible && results[1].feasible);
        assert!(results[0].total_latency_ms < results[1].total_latency_ms);
        assert!(results[1].execution_ms < results[0].execution_ms);
        assert!(results[1].input_transfer_ms > results[1].execution_ms);
    }

    #[test]
    fn fast_interconnect_can_reverse_the_preferred_candidate() {
        let results =
            simulate_placements(task(), &[cpu(), gpu(10_485_760.0, 10_485_760.0)]).unwrap();
        assert!(results[1].total_latency_ms < results[0].total_latency_ms);
    }

    #[test]
    fn vram_capacity_is_a_hard_feasibility_gate() {
        let mut constrained = gpu(10_000.0, 10_000.0);
        constrained.memory_capacity_bytes = 256 * MIB;
        let result = simulate_placements(task(), &[constrained]).unwrap();
        assert!(!result[0].feasible);
        assert_eq!(result[0].block, Some(PlacementBlock::InsufficientMemory));
    }

    #[test]
    fn thermal_throttling_can_reverse_a_gpu_advantage() {
        let mut throttled = gpu(10_000.0, 10_000.0);
        throttled.thermal_throughput_factor = 0.02;
        let results = simulate_placements(task(), &[cpu(), throttled]).unwrap();
        assert!(results[0].total_latency_ms < results[1].total_latency_ms);
    }

    #[test]
    fn quality_and_reliability_are_not_traded_for_speed() {
        let mut fast_but_low_quality = gpu(100_000.0, 100_000.0);
        fast_but_low_quality.quality_fraction = 0.90;
        let result = simulate_placements(task(), &[fast_but_low_quality]).unwrap();
        assert!(!result[0].feasible);
        assert_eq!(
            result[0].block,
            Some(PlacementBlock::QualityBelowRequirement)
        );

        fast_but_low_quality.quality_fraction = 0.99;
        fast_but_low_quality.reliability_fraction = 0.80;
        let result = simulate_placements(task(), &[fast_but_low_quality]).unwrap();
        assert_eq!(
            result[0].block,
            Some(PlacementBlock::ReliabilityBelowRequirement)
        );
    }

    #[test]
    fn pareto_frontier_preserves_real_tradeoffs() {
        let mut fast_gpu = gpu(10_485_760.0, 10_485_760.0);
        fast_gpu.device_id = 3;
        let results =
            simulate_placements(task(), &[cpu(), gpu(1_048_576.0, 1_048_576.0), fast_gpu]).unwrap();
        let frontier = pareto_frontier(&results);
        assert!(frontier.contains(&0));
        assert!(frontier.contains(&2));
        assert!(!frontier.contains(&1));
    }

    #[test]
    fn storage_and_memory_devices_are_environmental_resources_not_compute_targets() {
        let mut storage = cpu();
        storage.kind = DeviceKind::Storage;
        assert_eq!(
            simulate_placements(task(), &[storage]),
            Err(SimulationError::UnsupportedComputeDevice(
                DeviceKind::Storage
            ))
        );
    }

    #[test]
    fn invalid_or_duplicate_profiles_are_rejected_before_evaluation() {
        let mut invalid = gpu(10_000.0, 10_000.0);
        invalid.thermal_throughput_factor = 0.0;
        assert!(simulate_placements(task(), &[invalid]).is_err());

        let duplicate = cpu();
        assert_eq!(
            simulate_placements(task(), &[duplicate, duplicate]),
            Err(SimulationError::DuplicateDevice(1))
        );
    }
}
