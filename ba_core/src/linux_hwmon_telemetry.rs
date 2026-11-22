// Copyright © 2026 K410Sh4. All rights reserved.
// SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

//! Read-only Linux hwmon temperature telemetry for explicitly allowlisted drivers.
//!
//! Only the documented RO files `name`, `tempN_input`, `tempN_label` and
//! `tempN_fault` are accessed. No threshold, enable, PWM, fan, power-cap,
//! reset-history or other RW/WO control attribute is read or written.

use crate::hardware_telemetry::{
    BodyTelemetryProvider, MetricKind, MetricObservation, MetricScope, MetricUnit,
    ObservationStatus, ProviderCapabilities, ProviderError, SampleTime, TelemetryBatch,
};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

const PROVIDER_ID: &str = "linux-hwmon-readonly-v1";

/// Drivers whose kernel documentation defines tempN_input in millidegrees Celsius.
/// k10temp is deliberately excluded because its reported scale/semantics vary by
/// processor generation and may represent Tctl rather than physical die temperature.
const TEMPERATURE_DRIVERS: &[&str] = &[
    "coretemp",
    "amdgpu",
    "drivetemp",
    "peci_cputemp",
    "i915",
    "ionic",
];

pub struct LinuxHwmonTelemetryProvider {
    root: PathBuf,
    capabilities: ProviderCapabilities,
}

impl Default for LinuxHwmonTelemetryProvider {
    fn default() -> Self {
        Self::with_root("/")
    }
}

impl LinuxHwmonTelemetryProvider {
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            capabilities: ProviderCapabilities {
                provider_id: PROVIDER_ID.to_owned(),
                supported_metrics: vec![MetricKind::DeviceTemperature],
                supported_scopes: vec![MetricScope::Device],
                requires_elevated_permissions: false,
                minimum_interval_ms: None,
                query_only: true,
            },
        }
    }

    fn hwmon_root(&self) -> PathBuf {
        self.root.join("sys/class/hwmon")
    }
}

impl BodyTelemetryProvider for LinuxHwmonTelemetryProvider {
    fn provider_id(&self) -> &str {
        PROVIDER_ID
    }

    fn capabilities(&self) -> &ProviderCapabilities {
        &self.capabilities
    }

    fn snapshot(&self) -> Result<TelemetryBatch, ProviderError> {
        self.capabilities
            .validate()
            .map_err(ProviderError::InvalidResponse)?;

        let hwmon_root = self.hwmon_root();
        let entries = fs::read_dir(hwmon_root).map_err(|error| match error.kind() {
            ErrorKind::PermissionDenied => ProviderError::PermissionDenied,
            ErrorKind::NotFound => ProviderError::UnsupportedRequest,
            _ => ProviderError::TemporarilyUnavailable,
        })?;
        let captured_at = monotonic_sample_time();
        let mut observations = Vec::new();

        for entry in entries {
            let entry = entry.map_err(|_| ProviderError::TemporarilyUnavailable)?;
            let hwmon_dir = entry.path();
            let driver_name = match fs::read_to_string(hwmon_dir.join("name")) {
                Ok(name) => name.trim().to_owned(),
                Err(error) if error.kind() == ErrorKind::PermissionDenied => continue,
                Err(_) => continue,
            };
            if !TEMPERATURE_DRIVERS.contains(&driver_name.as_str()) {
                continue;
            }

            let identity = fs::canonicalize(&hwmon_dir)
                .unwrap_or_else(|_| hwmon_dir.clone())
                .display()
                .to_string();
            let sensor_entries =
                fs::read_dir(&hwmon_dir).map_err(|_| ProviderError::TemporarilyUnavailable)?;

            for sensor_entry in sensor_entries {
                let sensor_entry =
                    sensor_entry.map_err(|_| ProviderError::TemporarilyUnavailable)?;
                let input_path = sensor_entry.path();
                let file_name = match input_path.file_name().and_then(|name| name.to_str()) {
                    Some(name) => name,
                    None => continue,
                };
                let channel = match temperature_channel(file_name) {
                    Some(channel) => channel,
                    None => continue,
                };

                let label = fs::read_to_string(hwmon_dir.join(format!("temp{channel}_label")))
                    .ok()
                    .map(|value| value.trim().to_owned())
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| format!("temp{channel}"));
                let device_id = Some(format!("hwmon:{identity}:{driver_name}:{channel}:{label}"));

                let fault_status =
                    match fs::read_to_string(hwmon_dir.join(format!("temp{channel}_fault"))) {
                        Ok(value) => {
                            if value.trim() == "0" {
                                None
                            } else {
                                Some(ObservationStatus::Faulted)
                            }
                        }
                        Err(error) if error.kind() == ErrorKind::NotFound => None,
                        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
                            Some(ObservationStatus::PermissionDenied)
                        }
                        Err(_) => Some(ObservationStatus::TemporarilyUnavailable),
                    };

                let observation = if let Some(status) = fault_status {
                    unavailable(device_id, status, &captured_at)
                } else {
                    match fs::read_to_string(&input_path) {
                        Ok(raw) => match raw.trim().parse::<i64>() {
                            Ok(milli_celsius) => {
                                let celsius = milli_celsius as f64 / 1_000.0;
                                if !(-273.15..=1_000.0).contains(&celsius) {
                                    unavailable(device_id, ObservationStatus::Faulted, &captured_at)
                                } else {
                                    measured(device_id, celsius, &captured_at)
                                }
                            }
                            Err(_) => {
                                unavailable(device_id, ObservationStatus::Faulted, &captured_at)
                            }
                        },
                        Err(error) if error.kind() == ErrorKind::PermissionDenied => unavailable(
                            device_id,
                            ObservationStatus::PermissionDenied,
                            &captured_at,
                        ),
                        Err(error) if error.kind() == ErrorKind::NotFound => unavailable(
                            device_id,
                            ObservationStatus::TemporarilyUnavailable,
                            &captured_at,
                        ),
                        Err(_) => unavailable(device_id, ObservationStatus::Faulted, &captured_at),
                    }
                };
                observations.push(observation);
            }
        }

        if observations.is_empty() {
            return Err(ProviderError::UnsupportedRequest);
        }

        let batch = TelemetryBatch {
            provider_id: PROVIDER_ID.to_owned(),
            captured_at,
            observations,
        };
        batch.validate().map_err(ProviderError::InvalidResponse)?;
        for observation in &batch.observations {
            observation
                .validate_numeric_value()
                .map_err(ProviderError::InvalidResponse)?;
        }
        Ok(batch)
    }
}

fn temperature_channel(file_name: &str) -> Option<u32> {
    file_name
        .strip_prefix("temp")?
        .strip_suffix("_input")?
        .parse::<u32>()
        .ok()
        .filter(|channel| *channel > 0)
}

fn measured(
    device_id: Option<String>,
    value: f64,
    sampled_at: &SampleTime,
) -> MetricObservation<f64> {
    MetricObservation {
        metric: MetricKind::DeviceTemperature,
        value: Some(value),
        unit: MetricUnit::Celsius,
        status: ObservationStatus::Measured,
        provider_id: PROVIDER_ID.to_owned(),
        device_id,
        scope: MetricScope::Device,
        sampled_at: Some(sampled_at.clone()),
        confidence: None,
        freshness_limit_ms: None,
        estimation_method: None,
    }
}

fn unavailable(
    device_id: Option<String>,
    status: ObservationStatus,
    sampled_at: &SampleTime,
) -> MetricObservation<f64> {
    MetricObservation {
        metric: MetricKind::DeviceTemperature,
        value: None,
        unit: MetricUnit::Celsius,
        status,
        provider_id: PROVIDER_ID.to_owned(),
        device_id,
        scope: MetricScope::Device,
        sampled_at: Some(sampled_at.clone()),
        confidence: None,
        freshness_limit_ms: None,
        estimation_method: None,
    }
}

fn monotonic_sample_time() -> SampleTime {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);
    SampleTime {
        clock_domain: "linux-hwmon-provider-monotonic".to_owned(),
        monotonic_ticks: origin.elapsed().as_nanos(),
        resolution_ns: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

    struct Fixture {
        root: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let id = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
            let root =
                std::env::temp_dir().join(format!("ba-core-hwmon-{}-{id}", std::process::id()));
            fs::create_dir_all(root.join("sys/class/hwmon")).unwrap();
            Self { root }
        }

        fn sensor(&self, hwmon: &str, driver: &str, channel: u32, value: &str) -> PathBuf {
            let dir = self.root.join("sys/class/hwmon").join(hwmon);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("name"), driver).unwrap();
            fs::write(dir.join(format!("temp{channel}_input")), value).unwrap();
            dir
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn provider_is_query_only_and_has_no_privilege_requirement() {
        let provider = LinuxHwmonTelemetryProvider::default();
        assert_eq!(provider.provider_id(), PROVIDER_ID);
        assert!(provider.capabilities().validate().is_ok());
        assert!(provider.capabilities().query_only);
        assert!(!provider.capabilities().requires_elevated_permissions);
    }

    #[test]
    fn reads_allowlisted_gpu_temperature_in_millidegrees() {
        let fixture = Fixture::new();
        let dir = fixture.sensor("hwmon0", "amdgpu", 1, "55000\n");
        fs::write(dir.join("temp1_label"), "edge\n").unwrap();
        fs::write(dir.join("temp1_fault"), "0\n").unwrap();
        let provider = LinuxHwmonTelemetryProvider::with_root(&fixture.root);

        let batch = provider.snapshot().unwrap();
        batch.validate().unwrap();
        assert_eq!(batch.observations.len(), 1);
        assert_eq!(batch.observations[0].metric, MetricKind::DeviceTemperature);
        assert_eq!(batch.observations[0].value, Some(55.0));
        assert_eq!(batch.observations[0].status, ObservationStatus::Measured);
        assert!(batch.observations[0]
            .device_id
            .as_ref()
            .unwrap()
            .contains("edge"));
    }

    #[test]
    fn sensor_fault_flag_invalidates_the_measurement() {
        let fixture = Fixture::new();
        let dir = fixture.sensor("hwmon0", "coretemp", 1, "72000\n");
        fs::write(dir.join("temp1_fault"), "1\n").unwrap();
        let provider = LinuxHwmonTelemetryProvider::with_root(&fixture.root);

        let batch = provider.snapshot().unwrap();
        assert_eq!(batch.observations[0].status, ObservationStatus::Faulted);
        assert_eq!(batch.observations[0].value, None);
    }

    #[test]
    fn missing_optional_fault_file_does_not_hide_a_supported_sensor() {
        let fixture = Fixture::new();
        fixture.sensor("hwmon0", "drivetemp", 1, "42000\n");
        let provider = LinuxHwmonTelemetryProvider::with_root(&fixture.root);

        let batch = provider.snapshot().unwrap();
        assert_eq!(batch.observations[0].status, ObservationStatus::Measured);
        assert_eq!(batch.observations[0].value, Some(42.0));
    }

    #[test]
    fn unknown_driver_is_not_assumed_to_use_millidegrees() {
        let fixture = Fixture::new();
        fixture.sensor("hwmon0", "unknown-chip", 1, "42000\n");
        let provider = LinuxHwmonTelemetryProvider::with_root(&fixture.root);
        assert_eq!(provider.snapshot(), Err(ProviderError::UnsupportedRequest));
    }

    #[test]
    fn malformed_or_implausible_temperature_is_faulted() {
        let fixture = Fixture::new();
        fixture.sensor("hwmon0", "amdgpu", 1, "not-a-number\n");
        fixture.sensor("hwmon1", "coretemp", 1, "1500000\n");
        let provider = LinuxHwmonTelemetryProvider::with_root(&fixture.root);

        let batch = provider.snapshot().unwrap();
        assert_eq!(batch.observations.len(), 2);
        assert!(batch
            .observations
            .iter()
            .all(|item| { item.status == ObservationStatus::Faulted && item.value.is_none() }));
    }

    #[test]
    fn channels_have_distinct_device_identities() {
        let fixture = Fixture::new();
        let dir = fixture.sensor("hwmon0", "coretemp", 1, "50000\n");
        fs::write(dir.join("temp1_label"), "Package id 0\n").unwrap();
        fs::write(dir.join("temp2_input"), "51000\n").unwrap();
        fs::write(dir.join("temp2_label"), "Core 0\n").unwrap();
        let provider = LinuxHwmonTelemetryProvider::with_root(&fixture.root);

        let batch = provider.snapshot().unwrap();
        assert_eq!(batch.observations.len(), 2);
        assert_ne!(
            batch.observations[0].device_id,
            batch.observations[1].device_id
        );
    }

    #[test]
    fn missing_hwmon_mount_is_explicitly_unsupported() {
        let root = std::env::temp_dir().join("ba-core-no-hwmon-mount");
        let provider = LinuxHwmonTelemetryProvider::with_root(root);
        assert_eq!(provider.snapshot(), Err(ProviderError::UnsupportedRequest));
    }
}
