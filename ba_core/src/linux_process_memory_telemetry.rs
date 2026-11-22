// Copyright © 2026 K410Sh4. All rights reserved.
// SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

//! Read-only Linux process and cgroup-v2 memory telemetry.
//!
//! Process RSS, leaf-cgroup accounting and effective ancestor limits are distinct
//! observations. No host-wide counter is attributed to the BA process.

use crate::hardware_telemetry::{
    BodyTelemetryProvider, MetricKind, MetricObservation, MetricScope, MetricUnit,
    ObservationStatus, ProviderCapabilities, ProviderError, SampleTime, TelemetryBatch,
};
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

const PROVIDER_ID: &str = "linux-process-cgroup-memory-v1";

pub struct LinuxProcessMemoryTelemetryProvider {
    proc_root: PathBuf,
    cgroup_root: PathBuf,
    capabilities: ProviderCapabilities,
}

impl Default for LinuxProcessMemoryTelemetryProvider {
    fn default() -> Self {
        Self::with_roots("/proc", "/sys/fs/cgroup")
    }
}

impl LinuxProcessMemoryTelemetryProvider {
    /// Construct a provider with explicit procfs and cgroup-v2 mount roots.
    /// This is also used by deterministic filesystem-fixture tests.
    pub fn with_roots(proc_root: impl Into<PathBuf>, cgroup_root: impl Into<PathBuf>) -> Self {
        Self {
            proc_root: proc_root.into(),
            cgroup_root: cgroup_root.into(),
            capabilities: ProviderCapabilities {
                provider_id: PROVIDER_ID.to_owned(),
                supported_metrics: vec![
                    MetricKind::ProcessMemoryResident,
                    MetricKind::CgroupMemoryCurrent,
                    MetricKind::CgroupMemoryLimit,
                    MetricKind::CgroupMemoryHigh,
                    MetricKind::CgroupSwapCurrent,
                    MetricKind::CgroupSwapLimit,
                    MetricKind::SystemMemoryPressureSome,
                    MetricKind::SystemMemoryPressureFull,
                    MetricKind::CgroupMemoryPressureSome,
                    MetricKind::CgroupMemoryPressureFull,
                ],
                supported_scopes: vec![
                    MetricScope::Process,
                    MetricScope::Cgroup,
                    MetricScope::System,
                ],
                requires_elevated_permissions: false,
                minimum_interval_ms: None,
                query_only: true,
            },
        }
    }

    fn read_proc(&self, relative: &str) -> Result<String, ObservationStatus> {
        fs::read_to_string(self.proc_root.join(relative)).map_err(read_error_status)
    }

    fn cgroup_path(&self) -> Result<PathBuf, ObservationStatus> {
        let contents = self.read_proc("self/cgroup")?;
        let path = contents
            .lines()
            .find_map(|line| {
                let mut fields = line.splitn(3, ':');
                let hierarchy = fields.next()?;
                let controllers = fields.next()?;
                let path = fields.next()?;
                (hierarchy == "0" && controllers.is_empty()).then_some(path)
            })
            .ok_or(ObservationStatus::Unsupported)?;
        let relative = safe_cgroup_relative_path(path)?;
        Ok(self.cgroup_root.join(relative))
    }

    fn leaf_value(&self, leaf: &Path, name: &str) -> Result<u64, ObservationStatus> {
        let contents = fs::read_to_string(leaf.join(name)).map_err(read_error_status)?;
        parse_bytes_value(contents.trim()).ok_or(ObservationStatus::Faulted)
    }

    /// Return the tightest finite limit across the leaf and visible non-root ancestors.
    /// The cgroup-v2 mount root is a traversal boundary, not a limit-bearing cgroup.
    /// If any visible non-root level cannot be inspected, the effective limit remains unknown.
    fn effective_limit(&self, leaf: &Path, name: &str) -> Result<Option<u64>, ObservationStatus> {
        let mut current = Some(leaf);
        let mut minimum: Option<u64> = None;
        while let Some(directory) = current {
            if !directory.starts_with(&self.cgroup_root) {
                return Err(ObservationStatus::Faulted);
            }
            // The cgroup-v2 mount root is a traversal boundary, not a regular
            // resource-control cgroup: its memory limit files do not exist.
            // Inspect every visible non-root ancestor, then stop before reading
            // files from the mount root. Unbounded therefore means no finite
            // limit was found in the visible non-root hierarchy.
            if directory == self.cgroup_root {
                break;
            }
            let contents = fs::read_to_string(directory.join(name)).map_err(read_error_status)?;
            let value = contents.trim();
            if value != "max" {
                let parsed = value
                    .parse::<u64>()
                    .map_err(|_| ObservationStatus::Faulted)?;
                minimum = Some(minimum.map_or(parsed, |known| known.min(parsed)));
            }
            current = directory.parent();
        }
        Ok(minimum)
    }
}

impl BodyTelemetryProvider for LinuxProcessMemoryTelemetryProvider {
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
        let captured_at = monotonic_sample_time();

        let process_rss = match self.read_proc("self/status") {
            Ok(contents) => match parse_vm_rss(&contents) {
                Some(bytes) => estimated_process_rss(bytes, &captured_at),
                None => observation(
                    MetricKind::ProcessMemoryResident,
                    None,
                    ObservationStatus::Faulted,
                    MetricScope::Process,
                    Some("process:self"),
                    &captured_at,
                ),
            },
            Err(status) => observation(
                MetricKind::ProcessMemoryResident,
                None,
                status,
                MetricScope::Process,
                Some("process:self"),
                &captured_at,
            ),
        };

        let mut observations = vec![process_rss];
        observations.extend(pressure_pair(
            self.read_proc("pressure/memory"),
            MetricKind::SystemMemoryPressureSome,
            MetricKind::SystemMemoryPressureFull,
            MetricScope::System,
            None,
            &captured_at,
        ));
        match self.cgroup_path() {
            Ok(leaf) => {
                observations.push(leaf_observation(
                    self.leaf_value(&leaf, "memory.current"),
                    MetricKind::CgroupMemoryCurrent,
                    MetricScope::Cgroup,
                    "cgroup:self",
                    &captured_at,
                ));
                observations.push(limit_observation(
                    self.effective_limit(&leaf, "memory.max"),
                    MetricKind::CgroupMemoryLimit,
                    "cgroup:self",
                    &captured_at,
                ));
                observations.push(limit_observation(
                    self.effective_limit(&leaf, "memory.high"),
                    MetricKind::CgroupMemoryHigh,
                    "cgroup:self",
                    &captured_at,
                ));
                observations.push(leaf_observation(
                    self.leaf_value(&leaf, "memory.swap.current"),
                    MetricKind::CgroupSwapCurrent,
                    MetricScope::Cgroup,
                    "cgroup:self",
                    &captured_at,
                ));
                observations.push(limit_observation(
                    self.effective_limit(&leaf, "memory.swap.max"),
                    MetricKind::CgroupSwapLimit,
                    "cgroup:self",
                    &captured_at,
                ));
                let cgroup_pressure =
                    fs::read_to_string(leaf.join("memory.pressure")).map_err(read_error_status);
                observations.extend(pressure_pair(
                    cgroup_pressure,
                    MetricKind::CgroupMemoryPressureSome,
                    MetricKind::CgroupMemoryPressureFull,
                    MetricScope::Cgroup,
                    Some("cgroup:self"),
                    &captured_at,
                ));
            }
            Err(status) => {
                for metric in [
                    MetricKind::CgroupMemoryCurrent,
                    MetricKind::CgroupMemoryLimit,
                    MetricKind::CgroupMemoryHigh,
                    MetricKind::CgroupSwapCurrent,
                    MetricKind::CgroupSwapLimit,
                    MetricKind::CgroupMemoryPressureSome,
                    MetricKind::CgroupMemoryPressureFull,
                ] {
                    observations.push(observation(
                        metric,
                        None,
                        status,
                        MetricScope::Cgroup,
                        Some("cgroup:self"),
                        &captured_at,
                    ));
                }
            }
        }

        let batch = TelemetryBatch {
            provider_id: PROVIDER_ID.to_owned(),
            captured_at,
            observations,
        };
        batch.validate().map_err(ProviderError::InvalidResponse)?;
        Ok(batch)
    }
}

fn pressure_pair(
    contents: Result<String, ObservationStatus>,
    some_metric: MetricKind,
    full_metric: MetricKind,
    scope: MetricScope,
    device_id: Option<&str>,
    sampled_at: &SampleTime,
) -> Vec<MetricObservation<f64>> {
    ["some", "full"]
        .into_iter()
        .zip([some_metric, full_metric])
        .map(|(label, metric)| {
            let (value, status) = match &contents {
                Ok(text) => match parse_pressure_avg10(text, label) {
                    Some(value) => (Some(value), ObservationStatus::Measured),
                    None => (None, ObservationStatus::Faulted),
                },
                Err(status) => (None, *status),
            };
            MetricObservation {
                metric,
                value,
                unit: MetricUnit::Fraction,
                status,
                provider_id: PROVIDER_ID.to_owned(),
                device_id: device_id.map(str::to_owned),
                scope,
                sampled_at: Some(sampled_at.clone()),
                confidence: None,
                freshness_limit_ms: None,
                estimation_method: None,
            }
        })
        .collect()
}

fn parse_pressure_avg10(contents: &str, category: &str) -> Option<f64> {
    let line = contents
        .lines()
        .find(|line| line.split_whitespace().next() == Some(category))?;
    let percentage = line
        .split_whitespace()
        .find_map(|field| field.strip_prefix("avg10="))?
        .parse::<f64>()
        .ok()?;
    (percentage.is_finite() && (0.0..=100.0).contains(&percentage)).then_some(percentage / 100.0)
}

fn estimated_process_rss(bytes: u64, sampled_at: &SampleTime) -> MetricObservation<f64> {
    MetricObservation {
        metric: MetricKind::ProcessMemoryResident,
        value: Some(bytes as f64),
        unit: MetricUnit::Bytes,
        status: ObservationStatus::Estimated,
        provider_id: PROVIDER_ID.to_owned(),
        device_id: Some("process:self".to_owned()),
        scope: MetricScope::Process,
        sampled_at: Some(sampled_at.clone()),
        confidence: Some(0.0),
        freshness_limit_ms: None,
        estimation_method: Some(
            "VmRSS from /proc/self/status; kernel-reported estimate, not calibrated".to_owned(),
        ),
    }
}

fn leaf_observation(
    result: Result<u64, ObservationStatus>,
    metric: MetricKind,
    scope: MetricScope,
    device_id: &str,
    sampled_at: &SampleTime,
) -> MetricObservation<f64> {
    match result {
        Ok(value) => observation(
            metric,
            Some(value as f64),
            ObservationStatus::Measured,
            scope,
            Some(device_id),
            sampled_at,
        ),
        Err(status) => observation(metric, None, status, scope, Some(device_id), sampled_at),
    }
}

fn limit_observation(
    result: Result<Option<u64>, ObservationStatus>,
    metric: MetricKind,
    device_id: &str,
    sampled_at: &SampleTime,
) -> MetricObservation<f64> {
    match result {
        Ok(Some(value)) => observation(
            metric,
            Some(value as f64),
            ObservationStatus::Measured,
            MetricScope::Cgroup,
            Some(device_id),
            sampled_at,
        ),
        Ok(None) => observation(
            metric,
            None,
            ObservationStatus::Unbounded,
            MetricScope::Cgroup,
            Some(device_id),
            sampled_at,
        ),
        Err(status) => observation(
            metric,
            None,
            status,
            MetricScope::Cgroup,
            Some(device_id),
            sampled_at,
        ),
    }
}

fn observation(
    metric: MetricKind,
    value: Option<f64>,
    status: ObservationStatus,
    scope: MetricScope,
    device_id: Option<&str>,
    sampled_at: &SampleTime,
) -> MetricObservation<f64> {
    MetricObservation {
        metric,
        value,
        unit: MetricUnit::Bytes,
        status,
        provider_id: PROVIDER_ID.to_owned(),
        device_id: device_id.map(str::to_owned),
        scope,
        sampled_at: Some(sampled_at.clone()),
        confidence: None,
        freshness_limit_ms: None,
        estimation_method: None,
    }
}

fn parse_vm_rss(contents: &str) -> Option<u64> {
    let line = contents.lines().find(|line| line.starts_with("VmRSS:"))?;
    let fields = line.split_whitespace().collect::<Vec<_>>();
    if fields.get(2) != Some(&"kB") {
        return None;
    }
    fields.get(1)?.parse::<u64>().ok()?.checked_mul(1024)
}

fn parse_bytes_value(value: &str) -> Option<u64> {
    if value.is_empty() || value == "max" {
        None
    } else {
        value.parse::<u64>().ok()
    }
}

fn safe_cgroup_relative_path(path: &str) -> Result<PathBuf, ObservationStatus> {
    let path = Path::new(path);
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir => {}
            Component::Normal(part) => relative.push(part),
            _ => return Err(ObservationStatus::Faulted),
        }
    }
    Ok(relative)
}

fn read_error_status(error: std::io::Error) -> ObservationStatus {
    match error.kind() {
        ErrorKind::PermissionDenied => ObservationStatus::PermissionDenied,
        ErrorKind::NotFound | ErrorKind::WouldBlock | ErrorKind::Interrupted => {
            ObservationStatus::TemporarilyUnavailable
        }
        _ => ObservationStatus::Faulted,
    }
}

fn monotonic_sample_time() -> SampleTime {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);
    SampleTime {
        clock_domain: "linux-process-memory-monotonic".to_owned(),
        monotonic_ticks: origin.elapsed().as_nanos(),
        resolution_ns: Some(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

    struct Fixture {
        proc_root: PathBuf,
        cgroup_root: PathBuf,
        leaf: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let id = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir()
                .join(format!("ba-core-cgroup-memory-{}-{id}", std::process::id()));
            let proc_root = root.join("proc");
            let cgroup_root = root.join("sys/fs/cgroup");
            let leaf = cgroup_root.join("user.slice/user-1000.slice/session.scope");
            fs::create_dir_all(proc_root.join("self")).unwrap();
            fs::create_dir_all(proc_root.join("pressure")).unwrap();
            fs::create_dir_all(&leaf).unwrap();
            fs::write(
                proc_root.join("pressure/memory"),
                "some avg10=0.25 avg60=0.10 avg300=0.05 total=24\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=14\n",
            )
            .unwrap();
            fs::write(
                leaf.join("memory.pressure"),
                "some avg10=0.50 avg60=0.20 avg300=0.10 total=3\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=3\n",
            )
            .unwrap();
            fs::write(
                proc_root.join("self/status"),
                "Name:\tfixture\nVmRSS:\t1234 kB\n",
            )
            .unwrap();
            fs::write(
                proc_root.join("self/cgroup"),
                "0::/user.slice/user-1000.slice/session.scope\n",
            )
            .unwrap();
            // The cgroup-v2 mount root intentionally has no memory limit
            // interface files. Fixtures mirror the real hierarchy boundary.
            let directories = vec![
                cgroup_root.join("user.slice"),
                cgroup_root.join("user.slice/user-1000.slice"),
                leaf.clone(),
            ];
            for directory in directories {
                for name in ["memory.max", "memory.high", "memory.swap.max"] {
                    fs::write(directory.join(name), "max\n").unwrap();
                }
            }
            Self {
                proc_root,
                cgroup_root,
                leaf,
            }
        }

        fn write_leaf(&self, name: &str, value: &str) {
            fs::write(self.leaf.join(name), value).unwrap();
        }

        fn provider(&self) -> LinuxProcessMemoryTelemetryProvider {
            LinuxProcessMemoryTelemetryProvider::with_roots(&self.proc_root, &self.cgroup_root)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            if let Some(root) = self.proc_root.parent() {
                let _ = fs::remove_dir_all(root);
            }
        }
    }

    #[test]
    fn reports_process_rss_separately_from_cgroup_current() {
        let fixture = Fixture::new();
        fixture.write_leaf("memory.current", "2097152\n");
        fixture.write_leaf("memory.swap.current", "0\n");
        let batch = fixture.provider().snapshot().unwrap();
        batch.validate().unwrap();
        let rss = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::ProcessMemoryResident)
            .unwrap();
        let group = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::CgroupMemoryCurrent)
            .unwrap();
        assert_eq!(rss.value, Some(1234.0 * 1024.0));
        assert_eq!(rss.status, ObservationStatus::Estimated);
        assert_eq!(rss.confidence, Some(0.0));
        assert_eq!(rss.scope, MetricScope::Process);
        assert_eq!(group.value, Some(2097152.0));
        assert_eq!(group.scope, MetricScope::Cgroup);
    }

    #[test]
    fn effective_limit_is_the_tightest_finite_ancestor_limit() {
        let fixture = Fixture::new();
        fixture.write_leaf("memory.current", "1024\n");
        fixture.write_leaf("memory.swap.current", "0\n");
        fs::write(
            fixture.cgroup_root.join("user.slice/memory.max"),
            "8388608\n",
        )
        .unwrap();
        fixture.write_leaf("memory.max", "16777216\n");
        let batch = fixture.provider().snapshot().unwrap();
        let limit = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::CgroupMemoryLimit)
            .unwrap();
        assert_eq!(limit.value, Some(8388608.0));
        assert_eq!(limit.status, ObservationStatus::Measured);
    }

    #[test]
    fn finite_cgroup_provider_snapshot_flows_into_advisory_memory_budget() {
        use crate::cgroup_memory_budget::{
            advisory_cgroup_memory_budget, CgroupCurrentState, CgroupLimitHeadroom,
        };
        use crate::metabolic_model::{
            BudgetEnforcement, EvidenceQuality, MetabolicBudgetPolicy, SelfModelComposition,
        };

        const MIB: u64 = 1024 * 1024;
        const GIB: u64 = 1024 * MIB;

        let fixture = Fixture::new();
        fixture.write_leaf("memory.current", &(512 * MIB).to_string());
        fixture.write_leaf("memory.swap.current", "0");
        fs::write(
            fixture.cgroup_root.join("user.slice/memory.max"),
            format!("{}\n", GIB),
        )
        .unwrap();
        fs::write(
            fixture.cgroup_root.join("user.slice/memory.high"),
            format!("{}\n", 768 * MIB),
        )
        .unwrap();

        let batch = fixture.provider().snapshot().unwrap();
        let composition = SelfModelComposition::from_batches(&[batch]).unwrap();
        let policy = MetabolicBudgetPolicy {
            cpu_reserve_fraction: 0.1,
            max_evolution_cpu_fraction: 0.2,
            memory_reserve_bytes: 128 * MIB,
            max_evolution_memory_bytes: 256 * MIB,
            minimum_estimate_confidence: 0.7,
        };

        let budget = advisory_cgroup_memory_budget(&composition, "cgroup:self", &policy).unwrap();

        assert_eq!(
            budget.current,
            CgroupCurrentState::Available {
                bytes: 512 * MIB,
                evidence: EvidenceQuality::Measured,
            }
        );
        assert_eq!(
            budget.hard_limit,
            CgroupLimitHeadroom::Finite {
                headroom_bytes: 256 * MIB,
                exceeded_by_bytes: 0,
                evidence: EvidenceQuality::Measured,
            }
        );
        assert_eq!(
            budget.soft_pressure_threshold,
            CgroupLimitHeadroom::Finite {
                headroom_bytes: 128 * MIB,
                exceeded_by_bytes: 0,
                evidence: EvidenceQuality::Measured,
            }
        );
        assert_eq!(budget.enforcement, BudgetEnforcement::AdvisoryOnly);
    }

    #[test]
    fn all_unlimited_ancestors_are_reported_as_unbounded_not_zero() {
        let fixture = Fixture::new();
        fixture.write_leaf("memory.current", "1024\n");
        fixture.write_leaf("memory.swap.current", "0\n");
        let batch = fixture.provider().snapshot().unwrap();
        let limit = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::CgroupMemoryLimit)
            .unwrap();
        assert_eq!(limit.value, None);
        assert_eq!(limit.status, ObservationStatus::Unbounded);
    }

    #[test]
    fn unreadable_ancestor_prevents_claiming_an_effective_limit() {
        let fixture = Fixture::new();
        fixture.write_leaf("memory.current", "1024\n");
        fixture.write_leaf("memory.swap.current", "0\n");
        fs::remove_file(fixture.cgroup_root.join("user.slice/memory.max")).unwrap();
        let batch = fixture.provider().snapshot().unwrap();
        let limit = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::CgroupMemoryLimit)
            .unwrap();
        assert_eq!(limit.value, None);
        assert_eq!(limit.status, ObservationStatus::TemporarilyUnavailable);
    }

    #[test]
    fn parses_psi_avg10_as_a_fraction_without_confusing_total_stalls() {
        let contents = "some avg10=2.50 avg60=1.00 avg300=0.50 total=24\nfull avg10=0.25 avg60=0.10 avg300=0.05 total=14\n";
        assert_eq!(parse_pressure_avg10(contents, "some"), Some(0.025));
        assert_eq!(parse_pressure_avg10(contents, "full"), Some(0.0025));
        assert_eq!(parse_pressure_avg10(contents, "missing"), None);
        assert_eq!(parse_pressure_avg10("some avg10=101.0", "some"), None);
    }

    #[test]
    fn preserves_system_and_cgroup_pressure_as_distinct_scopes() {
        let fixture = Fixture::new();
        fixture.write_leaf("memory.current", "1024\n");
        fixture.write_leaf("memory.swap.current", "0\n");
        let batch = fixture.provider().snapshot().unwrap();
        let system = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::SystemMemoryPressureSome)
            .unwrap();
        let group = batch
            .observations
            .iter()
            .find(|item| item.metric == MetricKind::CgroupMemoryPressureSome)
            .unwrap();
        assert_eq!(system.value, Some(0.0025));
        assert_eq!(system.scope, MetricScope::System);
        assert_eq!(group.value, Some(0.005));
        assert_eq!(group.scope, MetricScope::Cgroup);
    }

    #[test]
    fn rejects_parent_traversal_in_cgroup_path() {
        assert_eq!(
            safe_cgroup_relative_path("/../../etc"),
            Err(ObservationStatus::Faulted)
        );
    }
}
