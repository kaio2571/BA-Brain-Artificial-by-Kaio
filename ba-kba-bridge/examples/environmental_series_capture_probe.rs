// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Sequential, read-only Linux telemetry capture into the bounded BA EnvironmentalSeries.
//!
//! Arguments:
//!   <sample-count 2..=128> <interval-ms> <freshness-ms>
//!   <max-samples-per-stream 2..=4096> <private-journal-directory-0700>
//!   <snapshot-id> <organism-id> <source-revision>
//!
//! This probe performs repeated BodySurvey collections with the same provider
//! instances, a persistent TemporalSequenceGuard, and a fresh BOOTTIME reference
//! for each collection. It persists only already-qualified environmental
//! observations into the K.BA Archive + Journal and verifies a read-only restore.
//! It never invokes an executor, writes procfs/sysfs/cgroups, changes host policy,
//! or applies adaptation. The SQLite file is the only intended write.
//
//! Snapshot identifiers and source revision are metadata, not machine secrets.
//! Raw environment variables, process command lines, usernames and credentials
//! are not collected or stored by this probe.

#[cfg(target_os = "linux")]
fn main() -> Result<(), String> {
    use ba_core::body_survey::{BodySurvey, ProviderStatus};
    use ba_core::environmental_series::{EnvironmentalSeries, EnvironmentalSeriesPolicy};
    use ba_core::hardware_telemetry::BodyTelemetryProvider;
    use ba_core::linux_clock::boottime_reference;
    use ba_core::linux_proc_telemetry::LinuxProcTelemetryProvider;
    use ba_core::linux_process_memory_telemetry::LinuxProcessMemoryTelemetryProvider;
    use ba_core::temporal_evidence::{
        assess_body_snapshot, ProviderClockReference, ProviderMetricFreshnessPolicy,
        TemporalEvidenceConfiguration,
    };
    use ba_core::temporal_regulation::{FreshnessPolicy, TemporalSequenceGuard};
    use ba_kba_resource_bridge::{persist_environmental_series, restore_environmental_series};
    use kba_cognitive_runtime::ExecutionLedger;
    use std::fs;
    use std::path::Path;
    use std::str::FromStr;
    use std::thread;
    use std::time::Duration;

    fn parse<T: FromStr>(value: &str, name: &str) -> Result<T, String> {
        value
            .parse::<T>()
            .map_err(|_| format!("invalid argument {name}: {value}"))
    }

    fn valid_reference(value: &str) -> bool {
        !value.is_empty()
            && value.len() <= 128
            && value.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':')
            })
    }

    fn ensure_private_directory(path: &Path) -> Result<(), String> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                use std::os::unix::fs::DirBuilderExt;
                let mut builder = fs::DirBuilder::new();
                builder.mode(0o700);
                builder
                    .create(path)
                    .map_err(|error| format!("cannot create private directory: {error}"))?;
                fs::symlink_metadata(path)
                    .map_err(|error| format!("cannot inspect private directory: {error}"))?
            }
            Err(error) => return Err(format!("cannot inspect private directory: {error}")),
        };

        if !metadata.file_type().is_dir() || metadata.file_type().is_symlink() {
            return Err("journal path must be a real directory, not a symlink".to_owned());
        }
        use std::os::unix::fs::PermissionsExt;
        let mode = metadata.permissions().mode() & 0o777;
        if mode != 0o700 {
            return Err(format!(
                "journal directory must already be mode 0700 (found {mode:04o}); refusing automatic permission changes"
            ));
        }
        Ok(())
    }

    fn print_provider_status(
        provider_id: &str,
        status: Option<&ba_core::body_survey::ProviderReport>,
    ) {
        match status {
            Some(report) => println!(
                "provider={provider_id} status={:?} observations={}",
                report.status, report.metrics_reported
            ),
            None => println!("provider={provider_id} status=missing"),
        }
    }

    fn checked_add(total: &mut usize, value: usize, name: &str) -> Result<(), String> {
        *total = total
            .checked_add(value)
            .ok_or_else(|| format!("{name} counter overflow"))?;
        Ok(())
    }

    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.as_slice() == ["--help"] {
        println!(
            "usage: environmental_series_capture_probe \\\n             <sample-count 2..=128> <interval-ms> <freshness-ms> \\\n             <max-samples-per-stream 2..=4096> <private-journal-directory-0700> \\\n             <snapshot-id> <organism-id> <source-revision>"
        );
        return Ok(());
    }
    if args.len() != 8 {
        return Err(format!(
            "expected 8 arguments, received {}; use --help for usage",
            args.len()
        ));
    }

    let sample_count: usize = parse(&args[0], "sample-count")?;
    let interval_ms: u64 = parse(&args[1], "interval-ms")?;
    let freshness_ms: u64 = parse(&args[2], "freshness-ms")?;
    let max_samples_per_stream: usize = parse(&args[3], "max-samples-per-stream")?;
    let journal_directory = std::path::PathBuf::from(&args[4]);
    let snapshot_id = &args[5];
    let organism_id = &args[6];
    let source_revision = &args[7];

    if !(2..=128).contains(&sample_count) {
        return Err("sample-count must be between 2 and 128".to_owned());
    }
    if interval_ms == 0 {
        return Err("interval-ms must be greater than zero".to_owned());
    }
    if freshness_ms == 0 {
        return Err("freshness-ms must be greater than zero".to_owned());
    }
    if !(2..=4096).contains(&max_samples_per_stream) {
        return Err("max-samples-per-stream must be between 2 and 4096".to_owned());
    }
    for (name, value) in [
        ("snapshot-id", snapshot_id.as_str()),
        ("organism-id", organism_id.as_str()),
        ("source-revision", source_revision.as_str()),
    ] {
        if !valid_reference(value) {
            return Err(format!("{name} contains unsupported characters or length"));
        }
    }

    let freshness =
        FreshnessPolicy::from_millis(freshness_ms).map_err(|error| format!("{error:?}"))?;
    let mut series = EnvironmentalSeries::new(EnvironmentalSeriesPolicy {
        max_samples_per_stream,
    })
    .map_err(|error| format!("invalid EnvironmentalSeries policy: {error:?}"))?;

    let proc_provider = LinuxProcTelemetryProvider::default();
    let cgroup_provider = LinuxProcessMemoryTelemetryProvider::default();
    let providers: [&dyn BodyTelemetryProvider; 2] = [&proc_provider, &cgroup_provider];

    // Keep provider-owned counter baselines alive for the entire capture.
    let warmup = BodySurvey::collect(&providers);
    if warmup.batches.is_empty() {
        return Err("warmup returned no valid provider batches".to_owned());
    }
    thread::sleep(Duration::from_millis(interval_ms));

    let freshness_policies = providers
        .iter()
        .flat_map(|provider| {
            let provider_id = provider.provider_id().to_owned();
            provider
                .capabilities()
                .supported_metrics
                .iter()
                .copied()
                .map(move |metric| ProviderMetricFreshnessPolicy {
                    provider_id: provider_id.clone(),
                    metric,
                    policy: freshness,
                })
        })
        .collect::<Vec<_>>();

    let mut sequence_guard = TemporalSequenceGuard::default();
    let mut accepted_samples = 0usize;
    let mut rejected_not_fresh = 0usize;
    let mut rejected_unqualified = 0usize;
    let mut rejected_without_value = 0usize;
    let mut rejected_invalid = 0usize;
    let mut rejected_out_of_order = 0usize;
    let mut rejected_stream_capacity = 0usize;
    let mut evicted_samples = 0usize;
    let mut provider_batches = 0usize;
    let mut observed_metrics = 0usize;

    println!("=== BA EnvironmentalSeries — sequential Linux capture ===");
    println!("sample_count={sample_count}");
    println!("interval_ms={interval_ms}");
    println!("freshness_ms={freshness_ms}");
    println!("max_samples_per_stream={max_samples_per_stream}");
    println!("provider_count={}", providers.len());
    println!("provider_state=instances_reused_for_entire_capture");
    println!("sequence_guard=persistent_for_entire_capture");
    println!("journal_directory=private_mode_0700_verified");
    println!("source_revision={source_revision}");

    for index in 0..sample_count {
        if index > 0 {
            thread::sleep(Duration::from_millis(interval_ms));
        }

        let snapshot = BodySurvey::collect(&providers);
        checked_add(
            &mut provider_batches,
            snapshot.batches.len(),
            "provider_batches",
        )?;
        checked_add(
            &mut observed_metrics,
            snapshot.observations().count(),
            "observed_metrics",
        )?;

        print_provider_status(
            proc_provider.provider_id(),
            snapshot.provider_report(proc_provider.provider_id()),
        );
        print_provider_status(
            cgroup_provider.provider_id(),
            snapshot.provider_report(cgroup_provider.provider_id()),
        );

        if snapshot.batches.is_empty() {
            return Err(format!(
                "sample {} returned no valid provider batches; aborting without persisting an empty series",
                index + 1
            ));
        }

        // The reference is refreshed for every capture. Its epoch remains stable
        // in this process, while the BOOTTIME ticks advance and include suspend.
        let reference =
            boottime_reference().map_err(|error| format!("BOOTTIME reference: {error:?}"))?;
        let clock_references = providers
            .iter()
            .map(|provider| ProviderClockReference {
                provider_id: provider.provider_id().to_owned(),
                reference: reference.clone(),
            })
            .collect::<Vec<_>>();
        let configuration = TemporalEvidenceConfiguration::new(
            clock_references,
            freshness_policies.iter().cloned(),
        )
        .map_err(|error| format!("temporal evidence configuration: {error:?}"))?;

        let mut candidate_guard = sequence_guard.clone();
        let evidence = assess_body_snapshot(&snapshot, &configuration, &mut candidate_guard)
            .map_err(|error| format!("assess sample {}: {error:?}", index + 1))?;
        let receipt = series.ingest(&evidence);
        sequence_guard = candidate_guard;

        checked_add(
            &mut accepted_samples,
            receipt.accepted_samples,
            "accepted_samples",
        )?;
        checked_add(
            &mut rejected_not_fresh,
            receipt.rejected_not_fresh,
            "rejected_not_fresh",
        )?;
        checked_add(
            &mut rejected_unqualified,
            receipt.rejected_unqualified,
            "rejected_unqualified",
        )?;
        checked_add(
            &mut rejected_without_value,
            receipt.rejected_without_value,
            "rejected_without_value",
        )?;
        checked_add(
            &mut rejected_invalid,
            receipt.rejected_invalid,
            "rejected_invalid",
        )?;
        checked_add(
            &mut rejected_out_of_order,
            receipt.rejected_out_of_order,
            "rejected_out_of_order",
        )?;
        checked_add(
            &mut rejected_stream_capacity,
            receipt.rejected_stream_capacity,
            "rejected_stream_capacity",
        )?;
        checked_add(
            &mut evicted_samples,
            receipt.evicted_samples,
            "evicted_samples",
        )?;

        println!(
            "sample={} batches={} observations={} accepted={} rejected_not_fresh={} rejected_unqualified={} rejected_invalid={} rejected_out_of_order={}",
            index + 1,
            snapshot.batches.len(),
            evidence.observations.len(),
            receipt.accepted_samples,
            receipt.rejected_not_fresh,
            receipt.rejected_unqualified,
            receipt.rejected_invalid,
            receipt.rejected_out_of_order
        );

        if snapshot.providers.iter().any(|report| {
            report.status == ProviderStatus::Faulted
                || report.status == ProviderStatus::InvalidResponse
        }) {
            println!("provider_warning=one_or_more_providers_faulted_or_returned_invalid_data");
        }
    }

    let trends = series.trends();
    if accepted_samples < 2 || trends.is_empty() {
        return Err(format!(
            "insufficient qualified sequential evidence: accepted_samples={accepted_samples}, trends={}",
            trends.len()
        ));
    }

    ensure_private_directory(&journal_directory)?;
    let database_path = journal_directory.join("environmental-series.sqlite3");
    let mut ledger = ExecutionLedger::open(database_path)
        .map_err(|error| format!("open environmental Archive/Journal: {error}"))?;
    let receipt = persist_environmental_series(
        &mut ledger,
        snapshot_id,
        organism_id,
        source_revision,
        None,
        &series,
    )
    .map_err(|error| format!("persist environmental series: {error}"))?;
    ledger
        .verify_integrity()
        .map_err(|error| format!("verify Archive/Journal integrity: {error}"))?;

    let restored = restore_environmental_series(&ledger, snapshot_id)
        .map_err(|error| format!("restore environmental series: {error}"))?;
    if restored != series {
        return Err("restored EnvironmentalSeries differs from captured state".to_owned());
    }
    if restored.trends().is_empty() {
        return Err("restored EnvironmentalSeries lost its sequential trend".to_owned());
    }

    println!();
    println!("=== Persistent environmental receipt ===");
    println!("snapshot_id={snapshot_id}");
    println!("organism_id={organism_id}");
    println!("source_revision={source_revision}");
    println!("provider_batches={provider_batches}");
    println!("observed_metrics={observed_metrics}");
    println!("accepted_samples={accepted_samples}");
    println!("rejected_not_fresh={rejected_not_fresh}");
    println!("rejected_unqualified={rejected_unqualified}");
    println!("rejected_without_value={rejected_without_value}");
    println!("rejected_invalid={rejected_invalid}");
    println!("rejected_out_of_order={rejected_out_of_order}");
    println!("rejected_stream_capacity={rejected_stream_capacity}");
    println!("evicted_samples={evicted_samples}");
    println!("environmental_stream_count={}", restored.stream_count());
    println!("environmental_trend_count={}", restored.trends().len());
    println!(
        "environmental_archive_already_present={}",
        receipt.already_present
    );
    println!("environmental_archive_round_trip=verified");
    println!("journal_integrity=verified");
    println!("restore_read_only=true");
    println!("execution_ledger_intent_created=false");
    println!("component_executor_invoked=false");
    println!("host_resource_mutations=none");
    println!("probe_result=PASS");
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("environmental_series_capture_probe requires Linux procfs and cgroup-v2 providers");
}
