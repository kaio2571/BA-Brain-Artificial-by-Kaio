// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only Linux procfs telemetry provider.
//!
//! The provider reads aggregate CPU counters, RAM statistics and block-device
//! counters. Rates are unavailable until a second valid sample exists. It never
//! writes to procfs/sysfs, invokes shell commands, or changes device settings.

use crate::hardware_telemetry::{
    BodyTelemetryProvider, MetricKind, MetricObservation, MetricScope, MetricUnit,
    ObservationStatus, ProviderCapabilities, ProviderError, SampleTime, TelemetryBatch,
    TelemetryError,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

const PROVIDER_ID: &str = "linux-procfs-v1";
const SECTOR_BYTES: f64 = 512.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CpuCounters {
    total: u64,
    idle: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MemoryCounters {
    total_bytes: u64,
    available_bytes: Option<u64>,
    free_bytes: Option<u64>,
    /// Deterministic non-free footprint: MemTotal - MemFree, including reclaimable cache.
    used_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DiskCounters {
    read_sectors: u64,
    written_sectors: u64,
}

#[derive(Default)]
struct SamplingState {
    last_sample: Option<Instant>,
    cpu: Option<CpuCounters>,
    disks: BTreeMap<String, DiskCounters>,
}

/// A Linux provider rooted at the current system's procfs by default.
///
/// `with_root` exists for deterministic fixture testing and alternate mount
/// namespaces. The provider accesses only `proc/stat`, `proc/meminfo` and
/// `proc/diskstats` beneath that root.
pub struct LinuxProcTelemetryProvider {
    root: PathBuf,
    capabilities: ProviderCapabilities,
    state: Mutex<SamplingState>,
}

impl Default for LinuxProcTelemetryProvider {
    fn default() -> Self {
        Self::with_root("/")
    }
}

impl LinuxProcTelemetryProvider {
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            capabilities: ProviderCapabilities {
                provider_id: PROVIDER_ID.to_owned(),
                supported_metrics: vec![
                    MetricKind::CpuUtilization,
                    MetricKind::MemoryUsed,
                    MetricKind::MemoryCapacity,
                    MetricKind::MemoryAvailable,
                    MetricKind::MemoryFree,
                    MetricKind::StorageReadBandwidth,
                    MetricKind::StorageWriteBandwidth,
                ],
                supported_scopes: vec![
                    MetricScope::System,
                    MetricScope::MemoryDomain,
                    MetricScope::StorageDevice,
                ],
                requires_elevated_permissions: false,
                minimum_interval_ms: None,
                query_only: true,
            },
            state: Mutex::new(SamplingState::default()),
        }
    }

    fn read_proc(&self, relative: &str) -> Result<String, ProviderError> {
        let path = self.root.join("proc").join(relative);
        fs::read_to_string(path).map_err(|error| match error.kind() {
            ErrorKind::PermissionDenied => ProviderError::PermissionDenied,
            ErrorKind::NotFound | ErrorKind::WouldBlock | ErrorKind::Interrupted => {
                ProviderError::TemporarilyUnavailable
            }
            _ => ProviderError::Faulted,
        })
    }
}

impl BodyTelemetryProvider for LinuxProcTelemetryProvider {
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

        let stat_result = self.read_proc("stat");
        let meminfo_result = self.read_proc("meminfo");
        let diskstats_result = self.read_proc("diskstats");
        let cpu_now = stat_result
            .as_ref()
            .ok()
            .and_then(|contents| parse_cpu_counters(contents).ok());
        let memory_now = meminfo_result
            .as_ref()
            .ok()
            .and_then(|contents| parse_memory(contents).ok());
        let disks_now = diskstats_result
            .as_ref()
            .ok()
            .and_then(|contents| parse_disk_counters(contents).ok());
        let captured_at = crate::linux_clock::boottime_sample_time()
            .map_err(|_| ProviderError::TemporarilyUnavailable)?;

        let mut state = self.state.lock().map_err(|_| ProviderError::Faulted)?;
        let now = Instant::now();
        let elapsed_seconds = state
            .last_sample
            .map(|previous| now.duration_since(previous).as_secs_f64())
            .unwrap_or(0.0);

        let cpu_previous = state.cpu;
        state.cpu = cpu_now;
        let cpu_observation = match (cpu_previous, cpu_now, elapsed_seconds > 0.0) {
            (Some(previous), Some(current), true) => match cpu_utilization(previous, current) {
                Some(value) => measured(
                    MetricKind::CpuUtilization,
                    value,
                    MetricUnit::Fraction,
                    None,
                    MetricScope::System,
                    &captured_at,
                ),
                None => unavailable(
                    MetricKind::CpuUtilization,
                    MetricUnit::Fraction,
                    None,
                    MetricScope::System,
                    &captured_at,
                ),
            },
            _ => unavailable_with_status(
                MetricKind::CpuUtilization,
                MetricUnit::Fraction,
                None,
                MetricScope::System,
                &captured_at,
                read_or_parse_status(&stat_result, cpu_now.is_none()),
            ),
        };

        let ram_id = Some("memory:ram".to_owned());
        let (memory_capacity, memory_used, memory_available, memory_free) = match memory_now {
            Some(memory) => {
                let capacity = measured(
                    MetricKind::MemoryCapacity,
                    memory.total_bytes as f64,
                    MetricUnit::Bytes,
                    ram_id.clone(),
                    MetricScope::MemoryDomain,
                    &captured_at,
                );
                // MemTotal - MemFree is a conservative non-free footprint. It deliberately
                // counts reclaimable cache as occupied instead of treating MemAvailable's
                // kernel estimate as a measured usage counter.
                let used = match memory.used_bytes {
                    Some(value) => measured(
                        MetricKind::MemoryUsed,
                        value as f64,
                        MetricUnit::Bytes,
                        ram_id.clone(),
                        MetricScope::MemoryDomain,
                        &captured_at,
                    ),
                    None => unavailable(
                        MetricKind::MemoryUsed,
                        MetricUnit::Bytes,
                        ram_id.clone(),
                        MetricScope::MemoryDomain,
                        &captured_at,
                    ),
                };
                let available = match memory.available_bytes {
                    Some(value) => estimated(
                        MetricKind::MemoryAvailable,
                        value as f64,
                        MetricUnit::Bytes,
                        ram_id.clone(),
                        MetricScope::MemoryDomain,
                        &captured_at,
                        EstimateMetadata {
                            confidence: 0.0,
                            method: "MemAvailable; kernel estimate, confidence not calibrated",
                        },
                    ),
                    None => unavailable(
                        MetricKind::MemoryAvailable,
                        MetricUnit::Bytes,
                        ram_id.clone(),
                        MetricScope::MemoryDomain,
                        &captured_at,
                    ),
                };
                let free = match memory.free_bytes {
                    Some(value) => measured(
                        MetricKind::MemoryFree,
                        value as f64,
                        MetricUnit::Bytes,
                        ram_id.clone(),
                        MetricScope::MemoryDomain,
                        &captured_at,
                    ),
                    None => unavailable(
                        MetricKind::MemoryFree,
                        MetricUnit::Bytes,
                        ram_id.clone(),
                        MetricScope::MemoryDomain,
                        &captured_at,
                    ),
                };
                (capacity, used, available, free)
            }
            None => (
                unavailable_with_status(
                    MetricKind::MemoryCapacity,
                    MetricUnit::Bytes,
                    ram_id.clone(),
                    MetricScope::MemoryDomain,
                    &captured_at,
                    read_or_parse_status(&meminfo_result, true),
                ),
                unavailable_with_status(
                    MetricKind::MemoryUsed,
                    MetricUnit::Bytes,
                    ram_id.clone(),
                    MetricScope::MemoryDomain,
                    &captured_at,
                    read_or_parse_status(&meminfo_result, true),
                ),
                unavailable_with_status(
                    MetricKind::MemoryAvailable,
                    MetricUnit::Bytes,
                    ram_id.clone(),
                    MetricScope::MemoryDomain,
                    &captured_at,
                    read_or_parse_status(&meminfo_result, true),
                ),
                unavailable_with_status(
                    MetricKind::MemoryFree,
                    MetricUnit::Bytes,
                    ram_id,
                    MetricScope::MemoryDomain,
                    &captured_at,
                    read_or_parse_status(&meminfo_result, true),
                ),
            ),
        };

        let mut observations = vec![
            cpu_observation,
            memory_capacity,
            memory_used,
            memory_available,
            memory_free,
        ];
        if let Some(disks_now) = disks_now {
            state.disks.retain(|name, _| disks_now.contains_key(name));
            for (name, current) in disks_now {
                let previous = state.disks.insert(name.clone(), current);
                let device_id = Some(format!("block:{name}"));
                let rates = match (previous, elapsed_seconds > 0.0) {
                    (Some(previous), true) => {
                        let read = current
                            .read_sectors
                            .checked_sub(previous.read_sectors)
                            .map(|delta| delta as f64 * SECTOR_BYTES / elapsed_seconds);
                        let written = current
                            .written_sectors
                            .checked_sub(previous.written_sectors)
                            .map(|delta| delta as f64 * SECTOR_BYTES / elapsed_seconds);
                        (read, written)
                    }
                    _ => (None, None),
                };
                observations.push(match rates.0 {
                    Some(value) => measured(
                        MetricKind::StorageReadBandwidth,
                        value,
                        MetricUnit::BytesPerSecond,
                        device_id.clone(),
                        MetricScope::StorageDevice,
                        &captured_at,
                    ),
                    None => unavailable(
                        MetricKind::StorageReadBandwidth,
                        MetricUnit::BytesPerSecond,
                        device_id.clone(),
                        MetricScope::StorageDevice,
                        &captured_at,
                    ),
                });
                observations.push(match rates.1 {
                    Some(value) => measured(
                        MetricKind::StorageWriteBandwidth,
                        value,
                        MetricUnit::BytesPerSecond,
                        device_id.clone(),
                        MetricScope::StorageDevice,
                        &captured_at,
                    ),
                    None => unavailable(
                        MetricKind::StorageWriteBandwidth,
                        MetricUnit::BytesPerSecond,
                        device_id,
                        MetricScope::StorageDevice,
                        &captured_at,
                    ),
                });
            }
        } else {
            state.disks.clear();
            let status = read_or_parse_status(&diskstats_result, true);
            observations.push(unavailable_with_status(
                MetricKind::StorageReadBandwidth,
                MetricUnit::BytesPerSecond,
                None,
                MetricScope::System,
                &captured_at,
                status,
            ));
            observations.push(unavailable_with_status(
                MetricKind::StorageWriteBandwidth,
                MetricUnit::BytesPerSecond,
                None,
                MetricScope::System,
                &captured_at,
                status,
            ));
        }

        state.last_sample = Some(now);
        let batch = TelemetryBatch {
            provider_id: PROVIDER_ID.to_owned(),
            captured_at,
            observations,
        };
        batch.validate().map_err(ProviderError::InvalidResponse)?;
        Ok(batch)
    }
}

fn measured(
    metric: MetricKind,
    value: f64,
    unit: MetricUnit,
    device_id: Option<String>,
    scope: MetricScope,
    sampled_at: &SampleTime,
) -> MetricObservation<f64> {
    MetricObservation {
        metric,
        value: Some(value),
        unit,
        status: ObservationStatus::Measured,
        provider_id: PROVIDER_ID.to_owned(),
        device_id,
        scope,
        sampled_at: Some(sampled_at.clone()),
        confidence: None,
        freshness_limit_ms: None,
        estimation_method: None,
    }
}

struct EstimateMetadata<'a> {
    confidence: f32,
    method: &'a str,
}

fn estimated(
    metric: MetricKind,
    value: f64,
    unit: MetricUnit,
    device_id: Option<String>,
    scope: MetricScope,
    sampled_at: &SampleTime,
    metadata: EstimateMetadata<'_>,
) -> MetricObservation<f64> {
    MetricObservation {
        metric,
        value: Some(value),
        unit,
        status: ObservationStatus::Estimated,
        provider_id: PROVIDER_ID.to_owned(),
        device_id,
        scope,
        sampled_at: Some(sampled_at.clone()),
        confidence: Some(metadata.confidence),
        freshness_limit_ms: None,
        estimation_method: Some(metadata.method.to_owned()),
    }
}

fn unavailable_with_status(
    metric: MetricKind,
    unit: MetricUnit,
    device_id: Option<String>,
    scope: MetricScope,
    sampled_at: &SampleTime,
    status: ObservationStatus,
) -> MetricObservation<f64> {
    MetricObservation {
        metric,
        value: None,
        unit,
        status,
        provider_id: PROVIDER_ID.to_owned(),
        device_id,
        scope,
        sampled_at: Some(sampled_at.clone()),
        confidence: None,
        freshness_limit_ms: None,
        estimation_method: None,
    }
}

fn read_or_parse_status(
    read_result: &Result<String, ProviderError>,
    parse_failed: bool,
) -> ObservationStatus {
    if parse_failed {
        match read_result {
            Ok(_) => ObservationStatus::Faulted,
            Err(ProviderError::PermissionDenied) => ObservationStatus::PermissionDenied,
            Err(ProviderError::UnsupportedRequest) => ObservationStatus::Unsupported,
            Err(_) => ObservationStatus::TemporarilyUnavailable,
        }
    } else {
        ObservationStatus::TemporarilyUnavailable
    }
}

fn unavailable(
    metric: MetricKind,
    unit: MetricUnit,
    device_id: Option<String>,
    scope: MetricScope,
    sampled_at: &SampleTime,
) -> MetricObservation<f64> {
    MetricObservation {
        metric,
        value: None,
        unit,
        status: ObservationStatus::TemporarilyUnavailable,
        provider_id: PROVIDER_ID.to_owned(),
        device_id,
        scope,
        sampled_at: Some(sampled_at.clone()),
        confidence: None,
        freshness_limit_ms: None,
        estimation_method: None,
    }
}

fn parse_cpu_counters(contents: &str) -> Result<CpuCounters, ProviderError> {
    let line = contents
        .lines()
        .find(|line| line.starts_with("cpu "))
        .ok_or_else(|| invalid("missing_aggregate_cpu_line"))?;
    let values = line
        .split_whitespace()
        .skip(1)
        .map(|field| field.parse::<u64>().map_err(|_| invalid("cpu_counter")))
        .collect::<Result<Vec<_>, _>>()?;
    if values.len() < 5 {
        return Err(invalid("incomplete_cpu_counters"));
    }
    // guest and guest_nice are already included in user and nice.
    let total = values
        .iter()
        .take(8)
        .try_fold(0_u64, |sum, value| sum.checked_add(*value))
        .ok_or_else(|| invalid("cpu_counter_overflow"))?;
    let idle = values[3]
        .checked_add(values.get(4).copied().unwrap_or(0))
        .ok_or_else(|| invalid("cpu_idle_overflow"))?;
    Ok(CpuCounters { total, idle })
}

fn cpu_utilization(previous: CpuCounters, current: CpuCounters) -> Option<f64> {
    let total_delta = current.total.checked_sub(previous.total)?;
    let idle_delta = current.idle.checked_sub(previous.idle)?;
    if total_delta == 0 || idle_delta > total_delta {
        return None;
    }
    Some((total_delta - idle_delta) as f64 / total_delta as f64)
}

fn parse_memory(contents: &str) -> Result<MemoryCounters, ProviderError> {
    let mut total_kib = None;
    let mut available_kib = None;
    let mut free_kib = None;
    let mut seen_fields = BTreeSet::new();
    for line in contents.lines() {
        let (key, value) = match line.split_once(':') {
            Some(parts) => parts,
            None => continue,
        };
        if !matches!(key, "MemTotal" | "MemAvailable" | "MemFree") {
            continue;
        }
        if !seen_fields.insert(key) {
            return Err(invalid("duplicate_meminfo_field"));
        }
        let fields = value.split_whitespace().collect::<Vec<_>>();
        if fields.len() != 2 || fields.get(1) != Some(&"kB") {
            return Err(invalid("meminfo_unit"));
        }
        // Missing optional keys remain explicit absence; a present but malformed
        // value is a fault, never silently downgraded to TemporarilyUnavailable.
        let parsed = fields[0]
            .parse::<u64>()
            .map_err(|_| invalid("meminfo_value"))?;
        match key {
            "MemTotal" => total_kib = Some(parsed),
            "MemAvailable" => available_kib = Some(parsed),
            "MemFree" => free_kib = Some(parsed),
            _ => unreachable!("filtered memory field"),
        }
    }
    let total = total_kib
        .ok_or_else(|| invalid("missing_memtotal"))?
        .checked_mul(1024)
        .ok_or_else(|| invalid("memtotal_overflow"))?;
    let available = available_kib
        .and_then(|value| value.checked_mul(1024))
        .filter(|value| *value <= total);
    let free = free_kib
        .and_then(|value| value.checked_mul(1024))
        .filter(|value| *value <= total);
    let used = free.map(|free_bytes| total - free_bytes);
    Ok(MemoryCounters {
        total_bytes: total,
        available_bytes: available,
        free_bytes: free,
        used_bytes: used,
    })
}

fn parse_disk_counters(contents: &str) -> Result<BTreeMap<String, DiskCounters>, ProviderError> {
    let mut disks = BTreeMap::new();
    for line in contents.lines() {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.len() < 10 {
            continue;
        }
        let name = fields[2].to_owned();
        let read_sectors = fields[5]
            .parse::<u64>()
            .map_err(|_| invalid("disk_read_sectors"))?;
        let written_sectors = fields[9]
            .parse::<u64>()
            .map_err(|_| invalid("disk_written_sectors"))?;
        let counters = DiskCounters {
            read_sectors,
            written_sectors,
        };
        if disks.insert(name, counters).is_some() {
            return Err(invalid("duplicate_disk_name"));
        }
    }
    Ok(disks)
}

fn invalid(field: &'static str) -> ProviderError {
    ProviderError::InvalidResponse(TelemetryError::InvalidValue(field))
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
            let root = std::env::temp_dir()
                .join(format!("ba-core-linux-proc-{}-{id}", std::process::id()));
            fs::create_dir_all(root.join("proc")).unwrap();
            Self { root }
        }

        fn write(&self, name: &str, contents: &str) {
            fs::write(self.root.join("proc").join(name), contents).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn meminfo(total_kib: u64, available_kib: u64) -> String {
        format!("MemTotal: {total_kib} kB\nMemAvailable: {available_kib} kB\nMemFree: 1000 kB\n")
    }

    fn stat(user: u64, system: u64, idle: u64, iowait: u64) -> String {
        format!("cpu {user} 0 {system} {idle} {iowait} 0 0 0 0 0\n")
    }

    fn diskstats(read_sectors: u64, written_sectors: u64) -> String {
        format!("259 0 nvme0n1 1 0 {read_sectors} 2 1 0 {written_sectors} 3 0 4 5\n")
    }

    #[test]
    fn provider_is_query_only_and_declares_supported_scopes() {
        let provider = LinuxProcTelemetryProvider::default();
        assert_eq!(provider.provider_id(), PROVIDER_ID);
        assert!(provider.capabilities().validate().is_ok());
        assert!(provider.capabilities().query_only);
        assert!(!provider.capabilities().requires_elevated_permissions);
    }

    #[test]
    fn first_snapshot_reports_counters_unavailable_but_memory_present() {
        let fixture = Fixture::new();
        fixture.write("stat", &stat(100, 50, 800, 50));
        fixture.write("meminfo", &meminfo(8_000_000, 3_000_000));
        fixture.write("diskstats", &diskstats(100, 200));
        let provider = LinuxProcTelemetryProvider::with_root(&fixture.root);

        let batch = provider.snapshot().unwrap();
        batch.validate().unwrap();
        let cpu = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::CpuUtilization)
            .unwrap();
        assert_eq!(cpu.status, ObservationStatus::TemporarilyUnavailable);
        assert_eq!(cpu.value, None);
        let capacity = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::MemoryCapacity)
            .unwrap();
        assert_eq!(capacity.value, Some(8_000_000.0 * 1024.0));
        let available = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::MemoryAvailable)
            .unwrap();
        assert_eq!(available.status, ObservationStatus::Estimated);
        assert_eq!(available.value, Some(3_000_000.0 * 1024.0));
        assert_eq!(available.confidence, Some(0.0));
        let free = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::MemoryFree)
            .unwrap();
        assert_eq!(free.status, ObservationStatus::Measured);
        assert_eq!(free.value, Some(1000.0 * 1024.0));
        let used = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::MemoryUsed)
            .unwrap();
        assert_eq!(used.status, ObservationStatus::Measured);
        assert_eq!(used.scope, MetricScope::MemoryDomain);
        assert_eq!(used.device_id.as_deref(), Some("memory:ram"));
        assert_eq!(used.value, Some((8_000_000.0 - 1_000.0) * 1024.0));
        assert_eq!(used.confidence, None);
        assert_eq!(used.sampled_at, capacity.sampled_at);
    }

    #[test]
    fn missing_memfree_does_not_fabricate_memory_used() {
        let fixture = Fixture::new();
        fixture.write("stat", &stat(100, 50, 800, 50));
        fixture.write("meminfo", "MemTotal: 8000000 kB\n");
        fixture.write("diskstats", "");
        let provider = LinuxProcTelemetryProvider::with_root(&fixture.root);
        let batch = provider.snapshot().unwrap();
        let capacity = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::MemoryCapacity)
            .unwrap();
        let available = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::MemoryAvailable)
            .unwrap();
        let free = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::MemoryFree)
            .unwrap();
        let used = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::MemoryUsed)
            .unwrap();
        assert_eq!(capacity.status, ObservationStatus::Measured);
        assert_eq!(available.status, ObservationStatus::TemporarilyUnavailable);
        assert_eq!(available.value, None);
        assert_eq!(free.status, ObservationStatus::TemporarilyUnavailable);
        assert_eq!(free.value, None);
        assert_eq!(used.status, ObservationStatus::TemporarilyUnavailable);
        assert_eq!(used.value, None);
    }

    #[test]
    fn missing_memavailable_keeps_measured_non_free_memory() {
        let fixture = Fixture::new();
        fixture.write("stat", &stat(100, 50, 800, 50));
        fixture.write("meminfo", "MemTotal: 8000000 kB\nMemFree: 1000 kB\n");
        fixture.write("diskstats", "");
        let provider = LinuxProcTelemetryProvider::with_root(&fixture.root);
        let batch = provider.snapshot().unwrap();

        let used = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::MemoryUsed)
            .unwrap();
        let available = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::MemoryAvailable)
            .unwrap();

        assert_eq!(used.status, ObservationStatus::Measured);
        assert_eq!(used.value, Some((8_000_000.0 - 1_000.0) * 1024.0));
        assert_eq!(available.status, ObservationStatus::TemporarilyUnavailable);
        assert_eq!(available.value, None);
    }

    #[test]
    fn procfs_non_free_memory_qualifies_end_to_end_self_model_budget() {
        use crate::body_survey::BodySurvey;
        use crate::metabolic_model::{
            MetabolicBudgetPolicy, SelfModelComposition, TemporalBudgetInputAvailability,
        };
        use crate::temporal_evidence::{
            assess_body_snapshot, ProviderClockReference, ProviderMetricFreshnessPolicy,
            TemporalEvidenceConfiguration,
        };
        use crate::temporal_regulation::{FreshnessPolicy, TemporalSequenceGuard};

        let fixture = Fixture::new();
        fixture.write("stat", &stat(100, 50, 800, 50));
        fixture.write("meminfo", &meminfo(8_000_000, 3_000_000));
        fixture.write("diskstats", "");
        let provider = LinuxProcTelemetryProvider::with_root(&fixture.root);

        // Establish the CPU counter baseline before BodySurvey takes its sample.
        provider.snapshot().unwrap();
        let survey = BodySurvey::collect(&[&provider]);
        let composition = SelfModelComposition::from_body_snapshot(&survey).unwrap();
        let reference = crate::linux_clock::boottime_reference().unwrap();
        let freshness = FreshnessPolicy::from_millis(10_000).unwrap();
        let configuration = TemporalEvidenceConfiguration::new(
            [ProviderClockReference {
                provider_id: PROVIDER_ID.to_owned(),
                reference,
            }],
            [
                ProviderMetricFreshnessPolicy {
                    provider_id: PROVIDER_ID.to_owned(),
                    metric: MetricKind::MemoryUsed,
                    policy: freshness,
                },
                ProviderMetricFreshnessPolicy {
                    provider_id: PROVIDER_ID.to_owned(),
                    metric: MetricKind::MemoryCapacity,
                    policy: freshness,
                },
            ],
        )
        .unwrap();
        let mut sequence_guard = TemporalSequenceGuard::default();
        let evidence = assess_body_snapshot(&survey, &configuration, &mut sequence_guard).unwrap();
        let policy = MetabolicBudgetPolicy {
            cpu_reserve_fraction: 0.10,
            max_evolution_cpu_fraction: 0.20,
            memory_reserve_bytes: 100 * 1024,
            max_evolution_memory_bytes: 2 * 1024 * 1024,
            minimum_estimate_confidence: 0.70,
        };

        let result = composition
            .advisory_evolution_budget_with_temporal_evidence(&evidence, &policy)
            .unwrap();

        assert_eq!(result.memory_domains.len(), 1);
        assert_eq!(
            result.memory_domains[0].used_input.availability,
            TemporalBudgetInputAvailability::Qualified {
                quality: crate::metabolic_model::EvidenceQuality::Measured
            }
        );
        assert_eq!(
            result.memory_domains[0].capacity_input.availability,
            TemporalBudgetInputAvailability::Qualified {
                quality: crate::metabolic_model::EvidenceQuality::Measured
            }
        );
        assert_eq!(result.memory_domains[0].memory_bytes, Some(900 * 1024));
        assert_eq!(result.budget.memory_bytes, Some(900 * 1024));
        assert_eq!(result.budget.cpu_fraction_of_system, None);
        assert_eq!(
            result.budget.enforcement,
            crate::metabolic_model::BudgetEnforcement::AdvisoryOnly
        );
    }

    #[test]
    fn cpu_and_disk_rates_require_two_samples_and_handle_counter_reset() {
        let fixture = Fixture::new();
        fixture.write("stat", &stat(100, 50, 800, 50));
        fixture.write("meminfo", &meminfo(8_000_000, 3_000_000));
        fixture.write("diskstats", &diskstats(100, 200));
        let provider = LinuxProcTelemetryProvider::with_root(&fixture.root);
        provider.snapshot().unwrap();

        fixture.write("stat", &stat(200, 100, 900, 50));
        fixture.write("diskstats", &diskstats(200, 300));
        let second = provider.snapshot().unwrap();
        let cpu = second
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::CpuUtilization)
            .unwrap();
        assert_eq!(cpu.status, ObservationStatus::Measured);
        assert!(cpu.value.unwrap() > 0.0 && cpu.value.unwrap() < 1.0);
        let read = second
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::StorageReadBandwidth)
            .unwrap();
        assert_eq!(read.status, ObservationStatus::Measured);
        assert!(read.value.unwrap() >= 0.0);

        fixture.write("stat", &stat(250, 120, 930, 50));
        fixture.write("diskstats", &diskstats(1, 400));
        let partial_reset = provider.snapshot().unwrap();
        let read = partial_reset
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::StorageReadBandwidth)
            .unwrap();
        let write = partial_reset
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::StorageWriteBandwidth)
            .unwrap();
        assert_eq!(read.status, ObservationStatus::TemporarilyUnavailable);
        assert_eq!(write.status, ObservationStatus::Measured);

        fixture.write("stat", &stat(1, 1, 1, 0));
        fixture.write("diskstats", &diskstats(0, 0));
        let reset = provider.snapshot().unwrap();
        assert!(reset
            .observations
            .iter()
            .filter(|item| matches!(
                item.metric,
                MetricKind::CpuUtilization
                    | MetricKind::StorageReadBandwidth
                    | MetricKind::StorageWriteBandwidth
            ))
            .all(
                |item| item.status == ObservationStatus::TemporarilyUnavailable
                    && item.value.is_none()
            ));
    }

    #[test]
    fn missing_available_memory_is_preserved_and_cpu_counters_are_validated() {
        assert_eq!(
            parse_memory("MemTotal: 10 kB\n").unwrap(),
            MemoryCounters {
                total_bytes: 10 * 1024,
                available_bytes: None,
                free_bytes: None,
                used_bytes: None,
            }
        );
        assert!(parse_cpu_counters("cpu 1 2 3\n").is_err());
        assert_eq!(
            parse_memory(&meminfo(10, 20)).unwrap(),
            MemoryCounters {
                total_bytes: 10 * 1024,
                available_bytes: None,
                free_bytes: None,
                used_bytes: None,
            }
        );
    }

    #[test]
    fn malformed_recognized_meminfo_values_are_rejected() {
        for contents in [
            "MemTotal: 8000000 kB\nMemFree: invalid kB\n",
            "MemTotal: 8000000 kB\nMemAvailable: invalid kB\n",
            "MemTotal: 8000000 kB trailing\nMemFree: 1000 kB\n",
        ] {
            assert!(
                parse_memory(contents).is_err(),
                "malformed meminfo must be rejected: {contents:?}"
            );
        }
    }

    #[test]
    fn duplicate_recognized_meminfo_fields_are_rejected() {
        let contents = concat!(
            "MemTotal: 8000000 kB\n",
            "MemFree: 1000 kB\n",
            "MemFree: 2000 kB\n"
        );
        assert!(parse_memory(contents).is_err());
    }

    #[test]
    fn malformed_optional_memory_value_is_reported_as_faulted() {
        let fixture = Fixture::new();
        fixture.write("stat", &stat(100, 50, 800, 50));
        fixture.write(
            "meminfo",
            "MemTotal: 8000000 kB\nMemAvailable: 3000000 kB\nMemFree: invalid kB\n",
        );
        fixture.write("diskstats", "");
        let provider = LinuxProcTelemetryProvider::with_root(&fixture.root);
        let batch = provider.snapshot().unwrap();

        for metric in [
            MetricKind::MemoryCapacity,
            MetricKind::MemoryAvailable,
            MetricKind::MemoryFree,
            MetricKind::MemoryUsed,
        ] {
            let observation = batch
                .observations
                .iter()
                .find(|item| item.metric == metric)
                .unwrap();
            assert_eq!(observation.status, ObservationStatus::Faulted);
            assert_eq!(observation.value, None);
        }
    }

    #[test]
    fn disk_parser_preserves_each_device_without_aggregating_partitions() {
        let parsed = parse_disk_counters(
            "259 0 nvme0n1 1 0 10 2 1 0 20 3 0 4 5\n259 1 nvme0n1p1 1 0 3 2 1 0 4 3 0 4 5\n",
        )
        .unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed["nvme0n1"].read_sectors, 10);
        assert_eq!(parsed["nvme0n1p1"].read_sectors, 3);
    }
}
