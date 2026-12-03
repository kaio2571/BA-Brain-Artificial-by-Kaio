// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Versioned persistence adapter for BA Core environmental series.
//!
//! BA Core owns the series semantics. This module only encodes a validated
//! checkpoint into the K.BA opaque Archive and restores it through the same
//! validator. It never reads sensors, aligns clocks, drives a controller or
//! changes host resources.

use ba_core::environmental_series::{
    EnvironmentalSeries, EnvironmentalSeriesCheckpoint, EnvironmentalSeriesError,
    EnvironmentalSeriesPolicy, EnvironmentalSeriesSample, EnvironmentalSeriesStream,
    ENVIRONMENTAL_SERIES_CHECKPOINT_SCHEMA,
};
use ba_core::hardware_telemetry::{
    MetricKind, MetricScope, MetricUnit, ObservationStatus, SampleTime,
};
use kba_cognitive_runtime::{
    DomainSnapshotInput, DomainSnapshotReceipt, ExecutionLedger, ExecutionLedgerError,
    JournalEventInput, JournalEventKind,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

const ARCHIVE_DOMAIN: &str = "environment";
const ARCHIVE_KIND: &str = "environmental_series";
const ARCHIVE_SCHEMA: u16 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvironmentalSeriesArchiveError {
    Ledger(String),
    Serialization(String),
    MissingSnapshot(String),
    SnapshotKindMismatch,
    UnsupportedSchema(u16),
    InvalidTag(&'static str),
    InvalidInteger(&'static str),
    InvalidSeries(EnvironmentalSeriesError),
}

impl Display for EnvironmentalSeriesArchiveError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for EnvironmentalSeriesArchiveError {}

impl From<ExecutionLedgerError> for EnvironmentalSeriesArchiveError {
    fn from(error: ExecutionLedgerError) -> Self {
        Self::Ledger(error.to_string())
    }
}

impl From<EnvironmentalSeriesError> for EnvironmentalSeriesArchiveError {
    fn from(error: EnvironmentalSeriesError) -> Self {
        Self::InvalidSeries(error)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct EnvironmentalSeriesArchiveV1 {
    schema_version: u16,
    max_samples_per_stream: usize,
    streams: Vec<EnvironmentalStreamV1>,
}

#[derive(Debug, Serialize, Deserialize)]
struct EnvironmentalStreamV1 {
    stream_id: String,
    provider_id: String,
    metric: String,
    scope: String,
    device_id: Option<String>,
    clock_domain: String,
    unit: String,
    samples: Vec<EnvironmentalSampleV1>,
}

#[derive(Debug, Serialize, Deserialize)]
struct EnvironmentalSampleV1 {
    clock_domain: String,
    monotonic_ticks_ns: String,
    resolution_ns: Option<u64>,
    sequence: Option<u64>,
    value: f64,
    unit: String,
    status: String,
    confidence: Option<f32>,
    freshness_limit_ms: Option<u64>,
    estimation_method: Option<String>,
    temporal_age_ns: String,
}

fn encode_checkpoint(
    checkpoint: &EnvironmentalSeriesCheckpoint,
) -> Result<Vec<u8>, EnvironmentalSeriesArchiveError> {
    let streams = checkpoint
        .streams
        .iter()
        .map(|stream| EnvironmentalStreamV1 {
            stream_id: stream.stream_id.clone(),
            provider_id: stream.provider_id.clone(),
            metric: metric_tag(stream.metric).to_owned(),
            scope: scope_tag(stream.scope).to_owned(),
            device_id: stream.device_id.clone(),
            clock_domain: stream.clock_domain.clone(),
            unit: unit_tag(stream.unit).to_owned(),
            samples: stream
                .samples
                .iter()
                .map(|sample| EnvironmentalSampleV1 {
                    clock_domain: sample.sampled_at.clock_domain.clone(),
                    monotonic_ticks_ns: sample.sampled_at.monotonic_ticks.to_string(),
                    resolution_ns: sample.sampled_at.resolution_ns,
                    sequence: sample.sampled_at.sequence,
                    value: sample.value,
                    unit: unit_tag(sample.unit).to_owned(),
                    status: status_tag(sample.status).to_owned(),
                    confidence: sample.confidence,
                    freshness_limit_ms: sample.freshness_limit_ms,
                    estimation_method: sample.estimation_method.clone(),
                    temporal_age_ns: sample.temporal_age_ns.to_string(),
                })
                .collect(),
        })
        .collect();

    serde_json::to_vec(&EnvironmentalSeriesArchiveV1 {
        schema_version: ARCHIVE_SCHEMA,
        max_samples_per_stream: checkpoint.policy.max_samples_per_stream,
        streams,
    })
    .map_err(|error| EnvironmentalSeriesArchiveError::Serialization(error.to_string()))
}

fn decode_checkpoint(
    payload: &[u8],
) -> Result<EnvironmentalSeriesCheckpoint, EnvironmentalSeriesArchiveError> {
    let archive: EnvironmentalSeriesArchiveV1 = serde_json::from_slice(payload)
        .map_err(|error| EnvironmentalSeriesArchiveError::Serialization(error.to_string()))?;
    if archive.schema_version != ARCHIVE_SCHEMA {
        return Err(EnvironmentalSeriesArchiveError::UnsupportedSchema(
            archive.schema_version,
        ));
    }

    let mut streams = Vec::with_capacity(archive.streams.len());
    for stream in archive.streams {
        let mut samples = std::collections::VecDeque::with_capacity(stream.samples.len());
        for sample in stream.samples {
            samples.push_back(EnvironmentalSeriesSample {
                sampled_at: SampleTime {
                    clock_domain: sample.clock_domain,
                    monotonic_ticks: sample
                        .monotonic_ticks_ns
                        .parse()
                        .map_err(|_| EnvironmentalSeriesArchiveError::InvalidInteger(
                            "monotonic_ticks_ns",
                        ))?,
                    resolution_ns: sample.resolution_ns,
                    sequence: sample.sequence,
                },
                value: sample.value,
                unit: parse_unit(&sample.unit)?,
                status: parse_status(&sample.status)?,
                confidence: sample.confidence,
                freshness_limit_ms: sample.freshness_limit_ms,
                estimation_method: sample.estimation_method,
                temporal_age_ns: sample
                    .temporal_age_ns
                    .parse()
                    .map_err(|_| EnvironmentalSeriesArchiveError::InvalidInteger(
                        "temporal_age_ns",
                    ))?,
            });
        }
        streams.push(EnvironmentalSeriesStream {
            stream_id: stream.stream_id,
            provider_id: stream.provider_id,
            metric: parse_metric(&stream.metric)?,
            scope: parse_scope(&stream.scope)?,
            device_id: stream.device_id,
            clock_domain: stream.clock_domain,
            unit: parse_unit(&stream.unit)?,
            samples,
        });
    }

    Ok(EnvironmentalSeriesCheckpoint {
        schema_version: ENVIRONMENTAL_SERIES_CHECKPOINT_SCHEMA,
        policy: EnvironmentalSeriesPolicy {
            max_samples_per_stream: archive.max_samples_per_stream,
        },
        streams,
    })
}

/// Persist one complete, bounded EnvironmentalSeries checkpoint atomically with
/// its Journal commit event. The snapshot ID is idempotent: a retry with the
/// same payload returns the original receipt and does not append another event.
pub fn persist_environmental_series(
    ledger: &mut ExecutionLedger,
    snapshot_id: &str,
    organism_id: &str,
    source_revision: &str,
    parent_snapshot_id: Option<&str>,
    series: &EnvironmentalSeries,
) -> Result<DomainSnapshotReceipt, EnvironmentalSeriesArchiveError> {
    let checkpoint = series.checkpoint();
    // Run the same strict validator used by restore before any durable write.
    EnvironmentalSeries::from_checkpoint(checkpoint.clone())?;
    let stream_count = checkpoint.streams.len();
    let sample_count = checkpoint
        .streams
        .iter()
        .map(|stream| stream.samples.len())
        .sum::<usize>();
    let payload = encode_checkpoint(&checkpoint)?;
    let mut details = BTreeMap::new();
    details.insert(
        "record_type".to_owned(),
        "environmental_series_snapshot_committed".to_owned(),
    );
    details.insert("schema_version".to_owned(), ARCHIVE_SCHEMA.to_string());
    details.insert("stream_count".to_owned(), stream_count.to_string());
    details.insert("sample_count".to_owned(), sample_count.to_string());

    Ok(ledger.store_domain_snapshot_with_journal_events(
        DomainSnapshotInput {
            snapshot_id: snapshot_id.to_owned(),
            organism_id: organism_id.to_owned(),
            domain: ARCHIVE_DOMAIN.to_owned(),
            artifact_kind: ARCHIVE_KIND.to_owned(),
            schema_version: ARCHIVE_SCHEMA,
            source_revision: source_revision.to_owned(),
            parent_snapshot_id: parent_snapshot_id.map(str::to_owned),
            payload,
        },
        vec![JournalEventInput {
            subject_id: snapshot_id.to_owned(),
            correlation_id: Some(snapshot_id.to_owned()),
            kind: JournalEventKind::DomainSnapshotCommitted,
            details,
        }],
    )?)
}

/// Restore an environmental series from an opaque K.BA snapshot. The Archive
/// verifies payload/hash-chain integrity; BA Core then verifies stream identity,
/// bounds, unit contracts, clock domains, sample order and estimation provenance.
pub fn restore_environmental_series(
    ledger: &ExecutionLedger,
    snapshot_id: &str,
) -> Result<EnvironmentalSeries, EnvironmentalSeriesArchiveError> {
    let snapshot = ledger
        .get_domain_snapshot(snapshot_id)?
        .ok_or_else(|| EnvironmentalSeriesArchiveError::MissingSnapshot(snapshot_id.to_owned()))?;
    if snapshot.domain != ARCHIVE_DOMAIN
        || snapshot.artifact_kind != ARCHIVE_KIND
        || snapshot.schema_version != ARCHIVE_SCHEMA
    {
        return Err(EnvironmentalSeriesArchiveError::SnapshotKindMismatch);
    }
    let checkpoint = decode_checkpoint(&snapshot.payload)?;
    Ok(EnvironmentalSeries::from_checkpoint(checkpoint)?)
}

fn metric_tag(value: MetricKind) -> &'static str {
    match value {
        MetricKind::CpuUtilization => "cpu_utilization",
        MetricKind::CpuFrequency => "cpu_frequency",
        MetricKind::MemoryUsed => "memory_used",
        MetricKind::MemoryCapacity => "memory_capacity",
        MetricKind::MemoryAvailable => "memory_available",
        MetricKind::MemoryFree => "memory_free",
        MetricKind::ProcessMemoryResident => "process_memory_resident",
        MetricKind::CgroupMemoryCurrent => "cgroup_memory_current",
        MetricKind::CgroupMemoryLimit => "cgroup_memory_limit",
        MetricKind::CgroupMemoryHigh => "cgroup_memory_high",
        MetricKind::CgroupSwapCurrent => "cgroup_swap_current",
        MetricKind::CgroupSwapLimit => "cgroup_swap_limit",
        MetricKind::SystemMemoryPressureSome => "system_memory_pressure_some",
        MetricKind::SystemMemoryPressureFull => "system_memory_pressure_full",
        MetricKind::CgroupMemoryPressureSome => "cgroup_memory_pressure_some",
        MetricKind::CgroupMemoryPressureFull => "cgroup_memory_pressure_full",
        MetricKind::CgroupCpuCoresUsed => "cgroup_cpu_cores_used",
        MetricKind::MemoryBandwidth => "memory_bandwidth",
        MetricKind::GpuUtilization => "gpu_utilization",
        MetricKind::GpuMemoryUsed => "gpu_memory_used",
        MetricKind::GpuMemoryCapacity => "gpu_memory_capacity",
        MetricKind::GpuTemperature => "gpu_temperature",
        MetricKind::DeviceTemperature => "device_temperature",
        MetricKind::GpuPower => "gpu_power",
        MetricKind::StorageReadBandwidth => "storage_read_bandwidth",
        MetricKind::StorageWriteBandwidth => "storage_write_bandwidth",
        MetricKind::StorageLatency => "storage_latency",
        MetricKind::InterconnectBandwidth => "interconnect_bandwidth",
        MetricKind::InterconnectUtilization => "interconnect_utilization",
        MetricKind::QueueWait => "queue_wait",
        MetricKind::ExecutionTime => "execution_time",
        MetricKind::TransferTime => "transfer_time",
        MetricKind::SynchronizationTime => "synchronization_time",
    }
}

fn parse_metric(value: &str) -> Result<MetricKind, EnvironmentalSeriesArchiveError> {
    let metric = match value {
        "cpu_utilization" => MetricKind::CpuUtilization,
        "cpu_frequency" => MetricKind::CpuFrequency,
        "memory_used" => MetricKind::MemoryUsed,
        "memory_capacity" => MetricKind::MemoryCapacity,
        "memory_available" => MetricKind::MemoryAvailable,
        "memory_free" => MetricKind::MemoryFree,
        "process_memory_resident" => MetricKind::ProcessMemoryResident,
        "cgroup_memory_current" => MetricKind::CgroupMemoryCurrent,
        "cgroup_memory_limit" => MetricKind::CgroupMemoryLimit,
        "cgroup_memory_high" => MetricKind::CgroupMemoryHigh,
        "cgroup_swap_current" => MetricKind::CgroupSwapCurrent,
        "cgroup_swap_limit" => MetricKind::CgroupSwapLimit,
        "system_memory_pressure_some" => MetricKind::SystemMemoryPressureSome,
        "system_memory_pressure_full" => MetricKind::SystemMemoryPressureFull,
        "cgroup_memory_pressure_some" => MetricKind::CgroupMemoryPressureSome,
        "cgroup_memory_pressure_full" => MetricKind::CgroupMemoryPressureFull,
        "cgroup_cpu_cores_used" => MetricKind::CgroupCpuCoresUsed,
        "memory_bandwidth" => MetricKind::MemoryBandwidth,
        "gpu_utilization" => MetricKind::GpuUtilization,
        "gpu_memory_used" => MetricKind::GpuMemoryUsed,
        "gpu_memory_capacity" => MetricKind::GpuMemoryCapacity,
        "gpu_temperature" => MetricKind::GpuTemperature,
        "device_temperature" => MetricKind::DeviceTemperature,
        "gpu_power" => MetricKind::GpuPower,
        "storage_read_bandwidth" => MetricKind::StorageReadBandwidth,
        "storage_write_bandwidth" => MetricKind::StorageWriteBandwidth,
        "storage_latency" => MetricKind::StorageLatency,
        "interconnect_bandwidth" => MetricKind::InterconnectBandwidth,
        "interconnect_utilization" => MetricKind::InterconnectUtilization,
        "queue_wait" => MetricKind::QueueWait,
        "execution_time" => MetricKind::ExecutionTime,
        "transfer_time" => MetricKind::TransferTime,
        "synchronization_time" => MetricKind::SynchronizationTime,
        _ => return Err(EnvironmentalSeriesArchiveError::InvalidTag("metric")),
    };
    Ok(metric)
}

fn scope_tag(value: MetricScope) -> &'static str {
    match value {
        MetricScope::System => "system",
        MetricScope::Process => "process",
        MetricScope::Device => "device",
        MetricScope::ComputeEngine => "compute_engine",
        MetricScope::MemoryDomain => "memory_domain",
        MetricScope::Cgroup => "cgroup",
        MetricScope::StorageDevice => "storage_device",
        MetricScope::InterconnectLink => "interconnect_link",
    }
}

fn parse_scope(value: &str) -> Result<MetricScope, EnvironmentalSeriesArchiveError> {
    match value {
        "system" => Ok(MetricScope::System),
        "process" => Ok(MetricScope::Process),
        "device" => Ok(MetricScope::Device),
        "compute_engine" => Ok(MetricScope::ComputeEngine),
        "memory_domain" => Ok(MetricScope::MemoryDomain),
        "cgroup" => Ok(MetricScope::Cgroup),
        "storage_device" => Ok(MetricScope::StorageDevice),
        "interconnect_link" => Ok(MetricScope::InterconnectLink),
        _ => Err(EnvironmentalSeriesArchiveError::InvalidTag("scope")),
    }
}

fn unit_tag(value: MetricUnit) -> &'static str {
    match value {
        MetricUnit::Fraction => "fraction",
        MetricUnit::Bytes => "bytes",
        MetricUnit::BytesPerSecond => "bytes_per_second",
        MetricUnit::Milliseconds => "milliseconds",
        MetricUnit::Megahertz => "megahertz",
        MetricUnit::Celsius => "celsius",
        MetricUnit::Watts => "watts",
        MetricUnit::Joules => "joules",
        MetricUnit::Cores => "cores",
    }
}

fn parse_unit(value: &str) -> Result<MetricUnit, EnvironmentalSeriesArchiveError> {
    match value {
        "fraction" => Ok(MetricUnit::Fraction),
        "bytes" => Ok(MetricUnit::Bytes),
        "bytes_per_second" => Ok(MetricUnit::BytesPerSecond),
        "milliseconds" => Ok(MetricUnit::Milliseconds),
        "megahertz" => Ok(MetricUnit::Megahertz),
        "celsius" => Ok(MetricUnit::Celsius),
        "watts" => Ok(MetricUnit::Watts),
        "joules" => Ok(MetricUnit::Joules),
        "cores" => Ok(MetricUnit::Cores),
        _ => Err(EnvironmentalSeriesArchiveError::InvalidTag("unit")),
    }
}

fn status_tag(value: ObservationStatus) -> &'static str {
    match value {
        ObservationStatus::Measured => "measured",
        ObservationStatus::Estimated => "estimated",
        ObservationStatus::Unsupported => "unsupported",
        ObservationStatus::PermissionDenied => "permission_denied",
        ObservationStatus::Faulted => "faulted",
        ObservationStatus::Stale => "stale",
        ObservationStatus::TemporarilyUnavailable => "temporarily_unavailable",
        ObservationStatus::Unbounded => "unbounded",
    }
}

fn parse_status(value: &str) -> Result<ObservationStatus, EnvironmentalSeriesArchiveError> {
    match value {
        "measured" => Ok(ObservationStatus::Measured),
        "estimated" => Ok(ObservationStatus::Estimated),
        "unsupported" => Ok(ObservationStatus::Unsupported),
        "permission_denied" => Ok(ObservationStatus::PermissionDenied),
        "faulted" => Ok(ObservationStatus::Faulted),
        "stale" => Ok(ObservationStatus::Stale),
        "temporarily_unavailable" => Ok(ObservationStatus::TemporarilyUnavailable),
        "unbounded" => Ok(ObservationStatus::Unbounded),
        _ => Err(EnvironmentalSeriesArchiveError::InvalidTag("status")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ba_core::hardware_telemetry::{
        MetricObservation, MetricUnit, ObservationStatus, SampleTime,
    };
    use ba_core::temporal_evidence::{
        TemporalEvidenceSnapshot, TemporalObservationEvidence, TemporalSequenceAssessment,
    };
    use ba_core::temporal_regulation::TemporalAssessment;
    use kba_cognitive_runtime::{DecisionJournal, ExecutionLedger};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn series() -> EnvironmentalSeries {
        let sampled_at = SampleTime {
            clock_domain: "linux-clock-boottime@boot-001".to_owned(),
            monotonic_ticks: 1_000_000_000,
            resolution_ns: Some(1),
            sequence: Some(1),
        };
        let observation = MetricObservation {
            metric: MetricKind::CpuUtilization,
            value: Some(0.42),
            unit: MetricUnit::Fraction,
            status: ObservationStatus::Measured,
            provider_id: "linux-procfs-v1".to_owned(),
            device_id: None,
            scope: MetricScope::System,
            sampled_at: Some(sampled_at.clone()),
            confidence: Some(1.0),
            freshness_limit_ms: Some(1000),
            estimation_method: None,
        };
        let evidence = TemporalObservationEvidence {
            batch_captured_at: sampled_at.clone(),
            observation,
            temporal_assessment: TemporalAssessment::Fresh { age_ns: 20 },
            sequence_assessment: TemporalSequenceAssessment::Qualified,
        };
        let snapshot = TemporalEvidenceSnapshot {
            collected_at: sampled_at,
            provider_reports: Vec::new(),
            observations: vec![evidence],
        };
        let mut series = EnvironmentalSeries::new(EnvironmentalSeriesPolicy {
            max_samples_per_stream: 8,
        })
        .unwrap();
        assert_eq!(series.ingest(&snapshot).accepted_samples, 1);
        series
    }

    fn ledger() -> (PathBuf, ExecutionLedger) {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ba-environment-archive-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let database = directory.join("ledger.sqlite3");
        let ledger = ExecutionLedger::open(&database).unwrap();
        (directory, ledger)
    }

    #[test]
    fn environmental_series_archive_round_trip_preserves_qualified_history() {
        let (directory, mut ledger) = ledger();
        let original = series();
        let receipt = persist_environmental_series(
            &mut ledger,
            "environment-snapshot-001",
            "ba-organism-001",
            "ba-core-45-environment-v1",
            None,
            &original,
        )
        .unwrap();
        assert!(!receipt.already_present);
        let restored =
            restore_environmental_series(&ledger, "environment-snapshot-001").unwrap();
        assert_eq!(restored, original);
        assert!(restored.trends().is_empty());
        assert_eq!(
            DecisionJournal.list_page(&ledger, 0, 100).unwrap().events.len(),
            1
        );
        ledger.verify_integrity().unwrap();
        drop(ledger);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn environmental_series_archive_retry_is_idempotent() {
        let (directory, mut ledger) = ledger();
        let original = series();
        let first = persist_environmental_series(
            &mut ledger,
            "environment-snapshot-retry",
            "ba-organism-001",
            "ba-core-45-environment-v1",
            None,
            &original,
        )
        .unwrap();
        let second = persist_environmental_series(
            &mut ledger,
            "environment-snapshot-retry",
            "ba-organism-001",
            "ba-core-45-environment-v1",
            None,
            &original,
        )
        .unwrap();
        assert!(!first.already_present);
        assert!(second.already_present);
        assert_eq!(
            DecisionJournal.list_page(&ledger, 0, 100).unwrap().events.len(),
            1
        );
        ledger.verify_integrity().unwrap();
        drop(ledger);
        fs::remove_dir_all(directory).unwrap();
    }
}
