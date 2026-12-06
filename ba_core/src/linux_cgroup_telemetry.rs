// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only cgroup-v2 memory telemetry bound to an opened cgroup identity.
//!
//! Numeric measurements enter the shared telemetry contract with Cgroup scope.
//! Kernel counters and full PSI windows remain available in the detailed
//! snapshot instead of being flattened into unrelated scalar metrics.
//! This module has no actuator, command execution, or write-capable API.

use crate::adaptive_remediation::CgroupTargetIdentity;
use crate::hardware_telemetry::{
    BodyTelemetryProvider, MetricKind, MetricObservation, MetricScope, MetricUnit,
    ObservationStatus, ProviderCapabilities, ProviderError, SampleTime, TelemetryBatch,
};
use crate::linux_cgroup_identity::{
    LinuxCgroupIdentityCollector, LinuxCgroupIdentityError, LinuxCgroupIdentitySnapshot,
};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::PathBuf;

const PROVIDER_ID: &str = "linux-cgroup2-memory-readonly-v1";
const MAX_EXACT_F64_INTEGER: u64 = 1_u64 << 53;

/// A cgroup limit is either finite or explicitly unbounded.
/// Unbounded must never be interpreted as allocatable memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CgroupLimitValue {
    Finite(u64),
    Unbounded,
}

/// Result of reading one cgroup file. A missing/denied/faulted file is not zero.
#[derive(Clone, Debug, PartialEq)]
pub struct CgroupFileObservation<T> {
    pub status: ObservationStatus,
    pub value: Option<T>,
}

impl<T> CgroupFileObservation<T> {
    fn measured(value: T) -> Self {
        Self {
            status: ObservationStatus::Measured,
            value: Some(value),
        }
    }

    fn unavailable(status: ObservationStatus) -> Self {
        Self {
            status,
            value: None,
        }
    }
}

/// Complete PSI record for one pressure line. Averages are percentages as
/// exported by Linux; total_stall_us is the cumulative stall time in microseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CgroupPsiPressure {
    pub avg10_percent: f64,
    pub avg60_percent: f64,
    pub avg300_percent: f64,
    pub total_stall_us: u64,
}

/// Both pressure classes are preserved independently. Some kernels or cgroups
/// may not expose every line, so each class is optional.
#[derive(Clone, Debug, PartialEq)]
pub struct CgroupMemoryPressure {
    pub some: Option<CgroupPsiPressure>,
    pub full: Option<CgroupPsiPressure>,
}

/// One coherent collection attempt for the identity discovered at its start.
/// File reads are sequential, not an atomic kernel transaction; consumers must
/// use sampled_at and the detailed status rather than assuming simultaneity.
#[derive(Clone, Debug, PartialEq)]
pub struct LinuxCgroupMemoryTelemetrySnapshot {
    pub target: CgroupTargetIdentity,
    pub sampled_at: SampleTime,
    pub memory_current: CgroupFileObservation<u64>,
    pub memory_high: CgroupFileObservation<CgroupLimitValue>,
    pub memory_max: CgroupFileObservation<CgroupLimitValue>,
    pub swap_current: CgroupFileObservation<u64>,
    pub swap_max: CgroupFileObservation<CgroupLimitValue>,
    pub memory_events: CgroupFileObservation<BTreeMap<String, u64>>,
    pub memory_events_local: CgroupFileObservation<BTreeMap<String, u64>>,
    pub memory_stat: CgroupFileObservation<BTreeMap<String, u64>>,
    pub memory_pressure: CgroupFileObservation<CgroupMemoryPressure>,
}

impl LinuxCgroupMemoryTelemetrySnapshot {
    /// Convert the normalized subset into the shared, provenance-preserving
    /// telemetry contract. Detailed event/stat counters and PSI windows remain
    /// available on this snapshot and are not discarded.
    pub fn to_telemetry_batch(&self) -> TelemetryBatch {
        let device_id = Some(self.target.telemetry_device_id.clone());
        let mut observations = Vec::with_capacity(7);

        observations.push(u64_observation(
            MetricKind::CgroupMemoryCurrent,
            &self.memory_current,
            device_id.clone(),
            &self.target,
            &self.sampled_at,
        ));
        observations.push(limit_observation(
            MetricKind::CgroupMemoryHigh,
            &self.memory_high,
            device_id.clone(),
            &self.target,
            &self.sampled_at,
        ));
        observations.push(limit_observation(
            MetricKind::CgroupMemoryLimit,
            &self.memory_max,
            device_id.clone(),
            &self.target,
            &self.sampled_at,
        ));
        observations.push(u64_observation(
            MetricKind::CgroupSwapCurrent,
            &self.swap_current,
            device_id.clone(),
            &self.target,
            &self.sampled_at,
        ));
        observations.push(limit_observation(
            MetricKind::CgroupSwapLimit,
            &self.swap_max,
            device_id.clone(),
            &self.target,
            &self.sampled_at,
        ));

        for (metric, pressure) in [
            (
                MetricKind::CgroupMemoryPressureSome,
                self.memory_pressure
                    .value
                    .as_ref()
                    .and_then(|value| value.some),
            ),
            (
                MetricKind::CgroupMemoryPressureFull,
                self.memory_pressure
                    .value
                    .as_ref()
                    .and_then(|value| value.full),
            ),
        ] {
            let (value, status) = if self.memory_pressure.status != ObservationStatus::Measured {
                (None, self.memory_pressure.status)
            } else if let Some(pressure) = pressure {
                (
                    Some(pressure.avg10_percent / 100.0),
                    ObservationStatus::Measured,
                )
            } else {
                (None, ObservationStatus::Unsupported)
            };
            observations.push(observation(
                metric,
                MetricUnit::Fraction,
                value,
                status,
                device_id.clone(),
                &self.target,
                &self.sampled_at,
            ));
        }

        TelemetryBatch {
            provider_id: PROVIDER_ID.to_owned(),
            captured_at: self.sampled_at.clone(),
            observations,
        }
    }
}

/// Read-only cgroup v2 memory telemetry provider for the current process's
/// cgroup. It never writes controller files and never follows a caller path.
pub struct LinuxCgroupMemoryTelemetryProvider {
    identity: LinuxCgroupIdentityCollector,
    capabilities: ProviderCapabilities,
}

impl Default for LinuxCgroupMemoryTelemetryProvider {
    fn default() -> Self {
        Self::with_root("/")
    }
}

impl LinuxCgroupMemoryTelemetryProvider {
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self {
            identity: LinuxCgroupIdentityCollector::with_root(root),
            capabilities: ProviderCapabilities {
                provider_id: PROVIDER_ID.to_owned(),
                supported_metrics: vec![
                    MetricKind::CgroupMemoryCurrent,
                    MetricKind::CgroupMemoryHigh,
                    MetricKind::CgroupMemoryLimit,
                    MetricKind::CgroupSwapCurrent,
                    MetricKind::CgroupSwapLimit,
                    MetricKind::CgroupMemoryPressureSome,
                    MetricKind::CgroupMemoryPressureFull,
                ],
                supported_scopes: vec![MetricScope::Cgroup],
                requires_elevated_permissions: false,
                minimum_interval_ms: None,
                query_only: true,
            },
        }
    }

    /// Collect exact counters and all available PSI windows while retaining the
    /// identity directory descriptor. Each file is allowlisted by the identity
    /// adapter and opened read-only relative to that held descriptor.
    pub fn collect_detailed(&self) -> Result<LinuxCgroupMemoryTelemetrySnapshot, ProviderError> {
        self.capabilities
            .validate()
            .map_err(ProviderError::InvalidResponse)?;

        let identity = self
            .identity
            .collect_current_process()
            .map_err(map_identity_error)?;
        let sampled_at = crate::linux_clock::boottime_sample_time()
            .map_err(|_| ProviderError::TemporarilyUnavailable)?;

        let memory_current = read_parsed(&identity, "memory.current", parse_u64);
        let memory_high = read_parsed(&identity, "memory.high", parse_limit);
        let memory_max = read_parsed(&identity, "memory.max", parse_limit);
        let swap_current = read_parsed(&identity, "memory.swap.current", parse_u64);
        let swap_max = read_parsed(&identity, "memory.swap.max", parse_limit);
        let memory_events = read_parsed(&identity, "memory.events", parse_counter_map);
        let memory_events_local = read_parsed(&identity, "memory.events.local", parse_counter_map);
        let memory_stat = read_parsed(&identity, "memory.stat", parse_counter_map);
        let memory_pressure = read_parsed(&identity, "memory.pressure", parse_pressure);

        Ok(LinuxCgroupMemoryTelemetrySnapshot {
            target: identity.target.clone(),
            sampled_at,
            memory_current,
            memory_high,
            memory_max,
            swap_current,
            swap_max,
            memory_events,
            memory_events_local,
            memory_stat,
            memory_pressure,
        })
    }
}

impl BodyTelemetryProvider for LinuxCgroupMemoryTelemetryProvider {
    fn provider_id(&self) -> &str {
        PROVIDER_ID
    }

    fn capabilities(&self) -> &ProviderCapabilities {
        &self.capabilities
    }

    fn snapshot(&self) -> Result<TelemetryBatch, ProviderError> {
        let batch = self.collect_detailed()?.to_telemetry_batch();
        batch.validate().map_err(ProviderError::InvalidResponse)?;
        Ok(batch)
    }
}

fn read_parsed<T>(
    identity: &LinuxCgroupIdentitySnapshot,
    file_name: &str,
    parser: fn(&str) -> Result<T, ()>,
) -> CgroupFileObservation<T> {
    match identity.read_control_file(file_name) {
        Ok(contents) => match parser(&contents) {
            Ok(value) => CgroupFileObservation::measured(value),
            Err(()) => CgroupFileObservation::unavailable(ObservationStatus::Faulted),
        },
        Err(error) => CgroupFileObservation::unavailable(identity_error_status(&error)),
    }
}

fn map_identity_error(error: LinuxCgroupIdentityError) -> ProviderError {
    match identity_error_status(&error) {
        ObservationStatus::PermissionDenied => ProviderError::PermissionDenied,
        ObservationStatus::Unsupported => ProviderError::UnsupportedRequest,
        ObservationStatus::TemporarilyUnavailable => ProviderError::TemporarilyUnavailable,
        _ => ProviderError::Faulted,
    }
}

fn identity_error_status(error: &LinuxCgroupIdentityError) -> ObservationStatus {
    match error {
        LinuxCgroupIdentityError::Io { kind, .. } => match kind {
            ErrorKind::PermissionDenied => ObservationStatus::PermissionDenied,
            ErrorKind::NotFound => ObservationStatus::Unsupported,
            ErrorKind::WouldBlock | ErrorKind::Interrupted => {
                ObservationStatus::TemporarilyUnavailable
            }
            _ => ObservationStatus::Faulted,
        },
        _ => ObservationStatus::Faulted,
    }
}

fn parse_u64(input: &str) -> Result<u64, ()> {
    input.trim().parse::<u64>().map_err(|_| ())
}

fn parse_limit(input: &str) -> Result<CgroupLimitValue, ()> {
    let value = input.trim();
    if value == "max" {
        return Ok(CgroupLimitValue::Unbounded);
    }
    value
        .parse::<u64>()
        .map(CgroupLimitValue::Finite)
        .map_err(|_| ())
}

fn parse_counter_map(input: &str) -> Result<BTreeMap<String, u64>, ()> {
    let mut counters = BTreeMap::new();
    for line in input.lines().filter(|line| !line.trim().is_empty()) {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.len() != 2 || !valid_counter_name(fields[0]) {
            return Err(());
        }
        let value = fields[1].parse::<u64>().map_err(|_| ())?;
        if counters.insert(fields[0].to_owned(), value).is_some() {
            return Err(());
        }
    }
    if counters.is_empty() {
        return Err(());
    }
    Ok(counters)
}

fn valid_counter_name(name: &str) -> bool {
    !name.is_empty()
        && name.as_bytes()[0].is_ascii_lowercase()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn parse_pressure(input: &str) -> Result<CgroupMemoryPressure, ()> {
    let mut some = None;
    let mut full = None;

    for line in input.lines().filter(|line| !line.trim().is_empty()) {
        let mut fields = line.split_whitespace();
        let kind = fields.next().ok_or(())?;
        let mut values = BTreeMap::new();

        for field in fields {
            let (key, value) = field.split_once('=').ok_or(())?;
            if values.insert(key, value).is_some() {
                return Err(());
            }
        }

        if values.len() != 4
            || !["avg10", "avg60", "avg300", "total"]
                .iter()
                .all(|key| values.contains_key(*key))
        {
            return Err(());
        }

        let avg10 = parse_percentage(values["avg10"])?;
        let avg60 = parse_percentage(values["avg60"])?;
        let avg300 = parse_percentage(values["avg300"])?;
        let total_stall_us = values["total"].parse::<u64>().map_err(|_| ())?;
        let pressure = CgroupPsiPressure {
            avg10_percent: avg10,
            avg60_percent: avg60,
            avg300_percent: avg300,
            total_stall_us,
        };

        match kind {
            "some" if some.is_none() => some = Some(pressure),
            "full" if full.is_none() => full = Some(pressure),
            _ => return Err(()),
        }
    }

    if some.is_none() && full.is_none() {
        return Err(());
    }
    Ok(CgroupMemoryPressure { some, full })
}

fn parse_percentage(value: &str) -> Result<f64, ()> {
    let parsed = value.parse::<f64>().map_err(|_| ())?;
    if parsed.is_finite() && (0.0..=100.0).contains(&parsed) {
        Ok(parsed)
    } else {
        Err(())
    }
}

fn u64_observation(
    metric: MetricKind,
    source: &CgroupFileObservation<u64>,
    device_id: Option<String>,
    target: &CgroupTargetIdentity,
    sampled_at: &SampleTime,
) -> MetricObservation<f64> {
    match source.value {
        Some(value)
            if source.status == ObservationStatus::Measured && value <= MAX_EXACT_F64_INTEGER =>
        {
            observation(
                metric,
                MetricUnit::Bytes,
                Some(value as f64),
                ObservationStatus::Measured,
                device_id,
                target,
                sampled_at,
            )
        }
        Some(_) if source.status == ObservationStatus::Measured => observation(
            metric,
            MetricUnit::Bytes,
            None,
            ObservationStatus::Faulted,
            device_id,
            target,
            sampled_at,
        ),
        _ => observation(
            metric,
            MetricUnit::Bytes,
            None,
            source.status,
            device_id,
            target,
            sampled_at,
        ),
    }
}

fn limit_observation(
    metric: MetricKind,
    source: &CgroupFileObservation<CgroupLimitValue>,
    device_id: Option<String>,
    target: &CgroupTargetIdentity,
    sampled_at: &SampleTime,
) -> MetricObservation<f64> {
    match source.value {
        Some(CgroupLimitValue::Finite(value))
            if source.status == ObservationStatus::Measured && value <= MAX_EXACT_F64_INTEGER =>
        {
            observation(
                metric,
                MetricUnit::Bytes,
                Some(value as f64),
                ObservationStatus::Measured,
                device_id,
                target,
                sampled_at,
            )
        }
        Some(CgroupLimitValue::Finite(_)) if source.status == ObservationStatus::Measured => {
            observation(
                metric,
                MetricUnit::Bytes,
                None,
                ObservationStatus::Faulted,
                device_id,
                target,
                sampled_at,
            )
        }
        Some(CgroupLimitValue::Unbounded) if source.status == ObservationStatus::Measured => {
            observation(
                metric,
                MetricUnit::Bytes,
                None,
                ObservationStatus::Unbounded,
                device_id,
                target,
                sampled_at,
            )
        }
        _ => observation(
            metric,
            MetricUnit::Bytes,
            None,
            source.status,
            device_id,
            target,
            sampled_at,
        ),
    }
}

fn observation(
    metric: MetricKind,
    unit: MetricUnit,
    value: Option<f64>,
    status: ObservationStatus,
    device_id: Option<String>,
    _target: &CgroupTargetIdentity,
    sampled_at: &SampleTime,
) -> MetricObservation<f64> {
    MetricObservation {
        metric,
        value,
        unit,
        status,
        provider_id: PROVIDER_ID.to_owned(),
        device_id,
        scope: MetricScope::Cgroup,
        sampled_at: Some(sampled_at.clone()),
        confidence: None,
        freshness_limit_ms: None,
        estimation_method: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_finite_and_unbounded_limits_without_coercion() {
        assert_eq!(
            parse_limit("4096\n").unwrap(),
            CgroupLimitValue::Finite(4096)
        );
        assert_eq!(parse_limit("max\n").unwrap(), CgroupLimitValue::Unbounded);
        assert!(parse_limit("-1").is_err());
        assert!(parse_limit("max 4096").is_err());
    }

    #[test]
    fn parses_counter_maps_and_rejects_duplicates_or_malformed_values() {
        let counters =
            parse_counter_map("low 1\nhigh 2\nmax 3\noom 4\noom_kill 5\nfuture_counter 6\n")
                .unwrap();
        assert_eq!(counters["high"], 2);
        assert_eq!(counters["future_counter"], 6);
        assert!(parse_counter_map("high 1\nhigh 2\n").is_err());
        assert!(parse_counter_map("high -1\n").is_err());
        assert!(parse_counter_map("bad/name 1\n").is_err());
        assert!(parse_counter_map("").is_err());
    }

    #[test]
    fn preserves_both_psi_classes_and_all_windows() {
        let pressure = parse_pressure(
            "some avg10=1.25 avg60=2.50 avg300=3.75 total=1234\nfull avg10=0.25 avg60=0.50 avg300=0.75 total=234\n",
        )
        .unwrap();
        let some = pressure.some.unwrap();
        let full = pressure.full.unwrap();
        assert_eq!(some.avg10_percent, 1.25);
        assert_eq!(some.avg60_percent, 2.50);
        assert_eq!(some.avg300_percent, 3.75);
        assert_eq!(some.total_stall_us, 1234);
        assert_eq!(full.avg10_percent, 0.25);
        assert_eq!(full.total_stall_us, 234);
    }

    #[test]
    fn rejects_invalid_psi_percentages_and_duplicate_classes() {
        assert!(parse_pressure("some avg10=101 avg60=0 avg300=0 total=0\n").is_err());
        assert!(parse_pressure(
            "some avg10=0 avg60=0 avg300=0 total=0\nsome avg10=0 avg60=0 avg300=0 total=0\n"
        )
        .is_err());
        assert!(parse_pressure("some avg10=NaN avg60=0 avg300=0 total=0\n").is_err());
        assert!(parse_pressure("").is_err());
    }

    #[test]
    fn telemetry_batch_keeps_unbounded_limits_and_uses_cgroup_identity() {
        let target = CgroupTargetIdentity {
            boot_id: "00000000-0000-0000-0000-000000000000".to_owned(),
            time_namespace_id: "time:[1]".to_owned(),
            cgroup_mount_id: 7,
            cgroup_device_major: 0,
            cgroup_device_minor: 33,
            cgroup_inode: 99,
            diagnostic_path: "/sys/fs/cgroup/example".to_owned(),
            telemetry_device_id: "cgroup2:test:7:0:33:99".to_owned(),
            delegated_non_root: false,
        };
        let sampled_at = SampleTime {
            clock_domain: "linux-clock-boottime@test".to_owned(),
            monotonic_ticks: 123,
            resolution_ns: Some(1),
            sequence: Some(1),
        };
        let snapshot = LinuxCgroupMemoryTelemetrySnapshot {
            target,
            sampled_at,
            memory_current: CgroupFileObservation::measured(1024),
            memory_high: CgroupFileObservation::measured(CgroupLimitValue::Unbounded),
            memory_max: CgroupFileObservation::measured(CgroupLimitValue::Finite(4096)),
            swap_current: CgroupFileObservation::unavailable(ObservationStatus::Unsupported),
            swap_max: CgroupFileObservation::measured(CgroupLimitValue::Unbounded),
            memory_events: CgroupFileObservation::measured(BTreeMap::new()),
            memory_events_local: CgroupFileObservation::unavailable(ObservationStatus::Unsupported),
            memory_stat: CgroupFileObservation::measured(BTreeMap::new()),
            memory_pressure: CgroupFileObservation::measured(CgroupMemoryPressure {
                some: Some(CgroupPsiPressure {
                    avg10_percent: 25.0,
                    avg60_percent: 20.0,
                    avg300_percent: 10.0,
                    total_stall_us: 500,
                }),
                full: None,
            }),
        };

        let batch = snapshot.to_telemetry_batch();
        batch.validate().unwrap();
        let high = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::CgroupMemoryHigh)
            .unwrap();
        assert_eq!(high.status, ObservationStatus::Unbounded);
        assert_eq!(high.value, None);
        assert_eq!(high.scope, MetricScope::Cgroup);
        assert_eq!(high.device_id.as_deref(), Some("cgroup2:test:7:0:33:99"));

        let pressure = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::CgroupMemoryPressureSome)
            .unwrap();
        assert_eq!(pressure.status, ObservationStatus::Measured);
        assert_eq!(pressure.value, Some(0.25));
        assert_eq!(pressure.unit, MetricUnit::Fraction);

        let full = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::CgroupMemoryPressureFull)
            .unwrap();
        assert_eq!(full.status, ObservationStatus::Unsupported);
        assert_eq!(full.value, None);
    }

    #[test]
    fn provider_is_explicitly_query_only_and_cgroup_scoped() {
        let provider = LinuxCgroupMemoryTelemetryProvider::default();
        assert_eq!(provider.provider_id(), PROVIDER_ID);
        assert!(provider.capabilities().validate().is_ok());
        assert!(provider.capabilities().query_only);
        assert_eq!(
            provider.capabilities().supported_scopes,
            vec![MetricScope::Cgroup]
        );
        assert!(!provider.capabilities().requires_elevated_permissions);
    }
}
