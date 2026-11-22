// Copyright © 2026 K410Sh4. All rights reserved.
// SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

//! Passive body-awareness for the Brain Artificial (BA).
//!
//! This first developmental stage learns a small operational baseline from
//! read-only observations. It does not schedule work, move memory, tune devices,
//! or modify the operating system, drivers, firmware, or BA phenotype.

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Cpu,
    Gpu,
    Memory,
    Storage,
    Interconnect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceProfile {
    pub id: u32,
    pub kind: DeviceKind,
    /// Capacity of the relevant memory domain, when applicable.
    pub memory_capacity_bytes: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyProfile {
    pub devices: Vec<DeviceProfile>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceTelemetry {
    pub device_id: u32,
    pub queue_wait_ms: f64,
    pub execution_ms: f64,
    pub transfer_ms: f64,
    pub synchronization_ms: f64,
    pub memory_used_bytes: Option<u64>,
    pub load_fraction: Option<f64>,
}

impl DeviceTelemetry {
    /// End-to-end observed time; transfer and synchronization are not hidden.
    pub fn total_latency_ms(&self) -> f64 {
        self.queue_wait_ms + self.execution_ms + self.transfer_ms + self.synchronization_ms
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyObserverConfig {
    pub calibration_samples: usize,
    pub latency_degradation_ratio: f64,
    pub memory_pressure_fraction: f64,
    pub saturation_fraction: f64,
    pub persistence_samples: u32,
}

impl Default for BodyObserverConfig {
    fn default() -> Self {
        Self {
            calibration_samples: 5,
            latency_degradation_ratio: 1.5,
            memory_pressure_fraction: 0.90,
            saturation_fraction: 0.95,
            persistence_samples: 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BodyAwarenessError {
    EmptyProfile,
    EmptyTelemetry,
    DuplicateDevice(u32),
    UnknownDevice(u32),
    InvalidValue(&'static str),
    MemoryCapacityMissing(u32),
    MemoryUsageExceedsCapacity(u32),
}

impl BodyProfile {
    pub fn validate(&self) -> Result<(), BodyAwarenessError> {
        if self.devices.is_empty() {
            return Err(BodyAwarenessError::EmptyProfile);
        }
        let mut ids = std::collections::BTreeSet::new();
        for device in &self.devices {
            if !ids.insert(device.id) {
                return Err(BodyAwarenessError::DuplicateDevice(device.id));
            }
            if device.memory_capacity_bytes == Some(0) {
                return Err(BodyAwarenessError::InvalidValue("memory_capacity_bytes"));
            }
        }
        Ok(())
    }

    fn device(&self, id: u32) -> Option<&DeviceProfile> {
        self.devices.iter().find(|device| device.id == id)
    }
}

impl BodyObserverConfig {
    pub fn validate(&self) -> Result<(), BodyAwarenessError> {
        if self.calibration_samples == 0
            || self.persistence_samples == 0
            || !self.latency_degradation_ratio.is_finite()
            || self.latency_degradation_ratio <= 1.0
            || !valid_fraction(self.memory_pressure_fraction)
            || !valid_fraction(self.saturation_fraction)
        {
            return Err(BodyAwarenessError::InvalidValue("observer_config"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyAwarenessStatus {
    /// The BA is still collecting its initial reference observations.
    Calibrating,
    /// The initial reference has just been established.
    Calibrated,
    /// Observations are within limits or any mismatch is not yet persistent.
    Observing,
    /// A mismatch persisted for the configured number of samples.
    PersistentMismatch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceAssessment {
    pub device_id: u32,
    pub status: BodyAwarenessStatus,
    pub observed_latency_ms: f64,
    pub baseline_latency_ms: Option<f64>,
    pub latency_degraded: bool,
    pub memory_pressure: bool,
    pub saturated: bool,
    pub mismatch_streak: u32,
}

#[derive(Clone, Debug, PartialEq)]
struct DeviceLearningState {
    kind: DeviceKind,
    memory_capacity_bytes: Option<u64>,
    calibration: Vec<f64>,
    baseline_latency_ms: Option<f64>,
    mismatch_streak: u32,
}

/// A deterministic, passive observer. Its learned state is local to this instance.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyObserver {
    config: BodyObserverConfig,
    devices: BTreeMap<u32, DeviceLearningState>,
}

impl Default for BodyObserver {
    fn default() -> Self {
        Self::new(BodyObserverConfig::default()).expect("default observer config is valid")
    }
}

impl BodyObserver {
    pub fn new(config: BodyObserverConfig) -> Result<Self, BodyAwarenessError> {
        config.validate()?;
        Ok(Self {
            config,
            devices: BTreeMap::new(),
        })
    }

    /// Consume one read-only observation batch.
    ///
    /// The complete profile and batch are validated before learning state changes.
    /// Device identity changes reset only that device's calibration.
    pub fn observe(
        &mut self,
        profile: &BodyProfile,
        telemetry: &[DeviceTelemetry],
    ) -> Result<Vec<DeviceAssessment>, BodyAwarenessError> {
        profile.validate()?;
        if telemetry.is_empty() {
            return Err(BodyAwarenessError::EmptyTelemetry);
        }

        let mut observed_ids = std::collections::BTreeSet::new();
        for sample in telemetry {
            let device = profile
                .device(sample.device_id)
                .ok_or(BodyAwarenessError::UnknownDevice(sample.device_id))?;
            if !observed_ids.insert(sample.device_id) {
                return Err(BodyAwarenessError::DuplicateDevice(sample.device_id));
            }
            let times = [
                sample.queue_wait_ms,
                sample.execution_ms,
                sample.transfer_ms,
                sample.synchronization_ms,
            ];
            if times.iter().any(|value| !value.is_finite() || *value < 0.0) {
                return Err(BodyAwarenessError::InvalidValue("latency_component"));
            }
            if sample
                .load_fraction
                .is_some_and(|value| !valid_fraction(value))
            {
                return Err(BodyAwarenessError::InvalidValue("load_fraction"));
            }
            match (sample.memory_used_bytes, device.memory_capacity_bytes) {
                (Some(_), None) => {
                    return Err(BodyAwarenessError::MemoryCapacityMissing(device.id));
                }
                (Some(used), Some(capacity)) if used > capacity => {
                    return Err(BodyAwarenessError::MemoryUsageExceedsCapacity(device.id));
                }
                _ => {}
            }
            if !sample.total_latency_ms().is_finite() {
                return Err(BodyAwarenessError::InvalidValue("total_latency"));
            }
        }

        let mut assessments = Vec::with_capacity(telemetry.len());
        for sample in telemetry {
            let device = profile.device(sample.device_id).expect("validated device");
            let state = self
                .devices
                .entry(device.id)
                .or_insert_with(|| DeviceLearningState {
                    kind: device.kind,
                    memory_capacity_bytes: device.memory_capacity_bytes,
                    calibration: Vec::with_capacity(self.config.calibration_samples),
                    baseline_latency_ms: None,
                    mismatch_streak: 0,
                });

            if state.kind != device.kind
                || state.memory_capacity_bytes != device.memory_capacity_bytes
            {
                *state = DeviceLearningState {
                    kind: device.kind,
                    memory_capacity_bytes: device.memory_capacity_bytes,
                    calibration: Vec::with_capacity(self.config.calibration_samples),
                    baseline_latency_ms: None,
                    mismatch_streak: 0,
                };
            }

            let latency = sample.total_latency_ms();
            let Some(baseline) = state.baseline_latency_ms else {
                state.calibration.push(latency);
                let status = if state.calibration.len() >= self.config.calibration_samples {
                    let baseline = median(&mut state.calibration);
                    state.baseline_latency_ms = Some(baseline);
                    state.calibration.clear();
                    BodyAwarenessStatus::Calibrated
                } else {
                    BodyAwarenessStatus::Calibrating
                };
                assessments.push(DeviceAssessment {
                    device_id: device.id,
                    status,
                    observed_latency_ms: latency,
                    baseline_latency_ms: state.baseline_latency_ms,
                    latency_degraded: false,
                    memory_pressure: false,
                    saturated: false,
                    mismatch_streak: 0,
                });
                continue;
            };

            let latency_degraded = latency > baseline * self.config.latency_degradation_ratio;
            let memory_pressure = match (sample.memory_used_bytes, device.memory_capacity_bytes) {
                (Some(used), Some(capacity)) => {
                    used as f64 / capacity as f64 >= self.config.memory_pressure_fraction
                }
                _ => false,
            };
            let saturated = sample
                .load_fraction
                .is_some_and(|load| load >= self.config.saturation_fraction);
            let mismatch = latency_degraded || memory_pressure || saturated;
            state.mismatch_streak = if mismatch {
                state.mismatch_streak.saturating_add(1)
            } else {
                0
            };
            let status = if state.mismatch_streak >= self.config.persistence_samples {
                BodyAwarenessStatus::PersistentMismatch
            } else {
                BodyAwarenessStatus::Observing
            };
            assessments.push(DeviceAssessment {
                device_id: device.id,
                status,
                observed_latency_ms: latency,
                baseline_latency_ms: Some(baseline),
                latency_degraded,
                memory_pressure,
                saturated,
                mismatch_streak: state.mismatch_streak,
            });
        }
        Ok(assessments)
    }

    /// Forget only the learned baseline; the next observations recalibrate.
    pub fn reset_device(&mut self, device_id: u32) -> bool {
        self.devices.remove(&device_id).is_some()
    }
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    if values.len() % 2 == 0 {
        (values[middle - 1] + values[middle]) / 2.0
    } else {
        values[middle]
    }
}

fn valid_fraction(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> BodyProfile {
        BodyProfile {
            devices: vec![DeviceProfile {
                id: 1,
                kind: DeviceKind::Gpu,
                memory_capacity_bytes: Some(10_000),
            }],
        }
    }

    fn sample(latency: f64, memory: u64, load: f64) -> DeviceTelemetry {
        DeviceTelemetry {
            device_id: 1,
            queue_wait_ms: latency * 0.1,
            execution_ms: latency * 0.6,
            transfer_ms: latency * 0.2,
            synchronization_ms: latency * 0.1,
            memory_used_bytes: Some(memory),
            load_fraction: Some(load),
        }
    }

    fn calibrate(observer: &mut BodyObserver) {
        for _ in 0..4 {
            assert_eq!(
                observer
                    .observe(&profile(), &[sample(10.0, 4_000, 0.5)])
                    .unwrap()[0]
                    .status,
                BodyAwarenessStatus::Calibrating
            );
        }
        assert_eq!(
            observer
                .observe(&profile(), &[sample(10.0, 4_000, 0.5)])
                .unwrap()[0]
                .status,
            BodyAwarenessStatus::Calibrated
        );
    }

    #[test]
    fn initial_observations_calibrate_without_adaptation() {
        let mut observer = BodyObserver::default();
        calibrate(&mut observer);
        let assessment = observer
            .observe(&profile(), &[sample(10.0, 4_000, 0.5)])
            .unwrap()[0];
        assert_eq!(assessment.status, BodyAwarenessStatus::Observing);
        assert_eq!(assessment.baseline_latency_ms, Some(10.0));
    }

    #[test]
    fn transient_latency_spike_does_not_become_persistent_mismatch() {
        let mut observer = BodyObserver::default();
        calibrate(&mut observer);
        let spike = observer
            .observe(&profile(), &[sample(30.0, 4_000, 0.5)])
            .unwrap()[0];
        assert_eq!(spike.status, BodyAwarenessStatus::Observing);
        assert_eq!(spike.mismatch_streak, 1);
        let recovery = observer
            .observe(&profile(), &[sample(10.0, 4_000, 0.5)])
            .unwrap()[0];
        assert_eq!(recovery.mismatch_streak, 0);
        assert_eq!(recovery.status, BodyAwarenessStatus::Observing);
    }

    #[test]
    fn persistent_latency_degradation_is_detected_after_three_samples() {
        let mut observer = BodyObserver::default();
        calibrate(&mut observer);
        for _ in 0..2 {
            let result = observer
                .observe(&profile(), &[sample(20.0, 4_000, 0.5)])
                .unwrap()[0];
            assert_eq!(result.status, BodyAwarenessStatus::Observing);
        }
        let result = observer
            .observe(&profile(), &[sample(20.0, 4_000, 0.5)])
            .unwrap()[0];
        assert_eq!(result.status, BodyAwarenessStatus::PersistentMismatch);
        assert!(result.latency_degraded);
    }

    #[test]
    fn persistent_memory_pressure_is_detected_without_latency_spike() {
        let mut observer = BodyObserver::default();
        calibrate(&mut observer);
        for _ in 0..3 {
            let result = observer
                .observe(&profile(), &[sample(10.0, 9_500, 0.5)])
                .unwrap()[0];
            if result.mismatch_streak < 3 {
                assert_eq!(result.status, BodyAwarenessStatus::Observing);
            } else {
                assert_eq!(result.status, BodyAwarenessStatus::PersistentMismatch);
                assert!(result.memory_pressure);
            }
        }
    }

    #[test]
    fn persistent_saturation_is_detected_and_recovery_clears_streak() {
        let mut observer = BodyObserver::default();
        calibrate(&mut observer);
        for _ in 0..3 {
            observer
                .observe(&profile(), &[sample(10.0, 4_000, 0.99)])
                .unwrap();
        }
        let result = observer
            .observe(&profile(), &[sample(10.0, 4_000, 0.5)])
            .unwrap()[0];
        assert_eq!(result.status, BodyAwarenessStatus::Observing);
        assert_eq!(result.mismatch_streak, 0);
    }

    #[test]
    fn invalid_batch_does_not_change_learned_state() {
        let mut observer = BodyObserver::default();
        calibrate(&mut observer);
        let before = observer.clone();
        let invalid = sample(f64::NAN, 4_000, 0.5);
        assert_eq!(
            observer.observe(&profile(), &[invalid]),
            Err(BodyAwarenessError::InvalidValue("latency_component"))
        );
        assert_eq!(observer, before);
    }

    #[test]
    fn changed_device_identity_restarts_calibration() {
        let mut observer = BodyObserver::default();
        calibrate(&mut observer);
        let changed = BodyProfile {
            devices: vec![DeviceProfile {
                id: 1,
                kind: DeviceKind::Gpu,
                memory_capacity_bytes: Some(20_000),
            }],
        };
        let result = observer
            .observe(&changed, &[sample(10.0, 4_000, 0.5)])
            .unwrap()[0];
        assert_eq!(result.status, BodyAwarenessStatus::Calibrating);
        assert_eq!(result.baseline_latency_ms, None);
    }

    #[test]
    fn transfer_and_synchronization_are_included_in_total_latency() {
        let telemetry = DeviceTelemetry {
            device_id: 1,
            queue_wait_ms: 2.0,
            execution_ms: 3.0,
            transfer_ms: 4.0,
            synchronization_ms: 5.0,
            memory_used_bytes: Some(1),
            load_fraction: None,
        };
        assert_eq!(telemetry.total_latency_ms(), 14.0);
    }
}
