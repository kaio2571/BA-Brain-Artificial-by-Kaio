// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use ba_core::allostasis::{AllostasisSystem, AllostaticRegion};
use ba_core::allostatic_resource_feedback::AllostaticResourceFeedbackPolicy;
use ba_core::body_survey::{BodySnapshot, ProviderReport, ProviderStatus};
use ba_core::cgroup_memory_budget::CgroupBudgetFreshnessPolicy;
use ba_core::hardware_telemetry::{
    MetricKind, MetricObservation, MetricScope, MetricUnit, ObservationStatus, SampleTime,
    TelemetryBatch,
};
use ba_core::metabolic_model::MetabolicBudgetPolicy;
use ba_core::temporal_adaptive_cycle::{
    CpuBudgetRequirement, MemoryBudgetRequirement, TemporalAdaptiveCycle,
    TemporalAdaptiveCyclePolicy, TemporalAdaptiveCycleProviderInput,
    TemporalAdaptiveCycleProviderPolicy, TemporalMetabolicEligibilityPolicy,
};
use ba_core::temporal_evidence::{
    ProviderClockReference, ProviderMetricFreshnessPolicy, TemporalEvidenceConfiguration,
};
use ba_core::temporal_regulation::{
    ClockDomain, FreshnessPolicy, SuspendSemantics, TemporalAssessment, TemporalHysteresisPolicy,
    TemporalReference, TemporalStepPolicy,
};
use ba_kba_resource_bridge::{record_shadow_adaptive_cycle, ShadowAdaptiveCycleReceipt};
use kba_cognitive_runtime::{
    DecisionJournal, ExecutionLedger, Guardian, GuardianPolicy, JournalEventKind, ResourceVector,
};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEST_DIRECTORY_ID: AtomicU64 = AtomicU64::new(0);

const PROC_PROVIDER: &str = "linux-procfs-v1";
const CGROUP_PROVIDER: &str = "linux-process-cgroup-memory-v1";
const RAM_DEVICE: &str = "memory:ram";
const DEVICE: &str = "cgroup:self";
const BOOT_SOURCE: &str = "shadow-boottime";
const BOOT_EPOCH: &str = "boot-a";
const BOOT_DOMAIN: &str = "shadow-boottime@boot-a";
const ACTIVE_SOURCE: &str = "shadow-monotonic";

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = loop {
            let sequence = NEXT_TEST_DIRECTORY_ID.fetch_add(1, Ordering::Relaxed);
            let candidate = std::env::temp_dir().join(format!(
                "ba-shadow-cycle-{}-{nonce}-{sequence}",
                std::process::id()
            ));
            match fs::create_dir(&candidate) {
                Ok(()) => break candidate,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("cannot create isolated test directory: {error}"),
            }
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self(path)
    }

    fn database(&self) -> PathBuf {
        self.0.join("execution-ledger.sqlite3")
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sample(ticks: u128, sequence: u64, domain: &str) -> SampleTime {
    SampleTime {
        clock_domain: domain.to_owned(),
        monotonic_ticks: ticks,
        resolution_ns: Some(1),
        sequence: Some(sequence),
    }
}

fn observation(metric: MetricKind, value: u64, sequence: u64) -> MetricObservation<f64> {
    MetricObservation {
        metric,
        value: Some(value as f64),
        unit: MetricUnit::Bytes,
        status: ObservationStatus::Measured,
        provider_id: CGROUP_PROVIDER.to_owned(),
        device_id: Some(DEVICE.to_owned()),
        scope: MetricScope::Cgroup,
        sampled_at: Some(sample(1_000_000_000, sequence, BOOT_DOMAIN)),
        confidence: None,
        freshness_limit_ms: Some(1_000),
        estimation_method: None,
    }
}

fn allostasis() -> AllostasisSystem {
    AllostasisSystem {
        regions: vec![AllostaticRegion {
            id: 1,
            target: 0.0,
            reference_target: 0.0,
            desired_target: 0.0,
            lower_target_bound: -1.0,
            upper_target_bound: 1.0,
            persistence_tau: 1.0,
            persistence_memory: 0.0,
            activation_threshold: 0.5,
            deactivation_threshold: 0.05,
            adaptation_active: false,
            adaptation_gain: 0.5,
            max_target_change_rate: 0.1,
            adaptation_reserve: 1.0,
            adaptation_cost_per_unit: 0.25,
            allostatic_load: 0.0,
            maintenance_load_rate: 0.02,
            load_recovery_rate: 0.05,
        }],
    }
}

fn report(
    freshness_tick: u128,
) -> ba_core::temporal_adaptive_cycle::TemporalAdaptiveCycleProviderReport {
    let freshness_reference = TemporalReference {
        domain: ClockDomain {
            source: BOOT_SOURCE.to_owned(),
            epoch: BOOT_EPOCH.to_owned(),
        },
        ticks_ns: freshness_tick,
        resolution_ns: 1,
        suspend_semantics: SuspendSemantics::IncludesSuspend,
    };
    let active_initial = TemporalReference {
        domain: ClockDomain {
            source: ACTIVE_SOURCE.to_owned(),
            epoch: BOOT_EPOCH.to_owned(),
        },
        ticks_ns: 1_000_000_000,
        resolution_ns: 1,
        suspend_semantics: SuspendSemantics::ExcludesSuspend,
    };
    let active_now = TemporalReference {
        ticks_ns: 1_100_000_000,
        ..active_initial.clone()
    };
    let freshness = FreshnessPolicy {
        max_age_ns: 1_000_000_000,
    };

    let cgroup_observations = vec![
        observation(MetricKind::CgroupMemoryCurrent, 1_000, 1),
        observation(MetricKind::CgroupMemoryLimit, 10_000, 1),
        observation(MetricKind::CgroupMemoryHigh, 8_000, 1),
    ];
    let proc_observations = vec![
        MetricObservation {
            metric: MetricKind::CpuUtilization,
            value: Some(0.25),
            unit: MetricUnit::Fraction,
            status: ObservationStatus::Measured,
            provider_id: PROC_PROVIDER.to_owned(),
            device_id: None,
            scope: MetricScope::System,
            sampled_at: Some(sample(1_000_000_000, 1, BOOT_DOMAIN)),
            confidence: None,
            freshness_limit_ms: Some(1_000),
            estimation_method: None,
        },
        MetricObservation {
            metric: MetricKind::MemoryUsed,
            value: Some(4_096.0),
            unit: MetricUnit::Bytes,
            status: ObservationStatus::Measured,
            provider_id: PROC_PROVIDER.to_owned(),
            device_id: Some(RAM_DEVICE.to_owned()),
            scope: MetricScope::MemoryDomain,
            sampled_at: Some(sample(1_000_000_000, 1, BOOT_DOMAIN)),
            confidence: None,
            freshness_limit_ms: Some(1_000),
            estimation_method: None,
        },
        MetricObservation {
            metric: MetricKind::MemoryCapacity,
            value: Some(8_192.0),
            unit: MetricUnit::Bytes,
            status: ObservationStatus::Measured,
            provider_id: PROC_PROVIDER.to_owned(),
            device_id: Some(RAM_DEVICE.to_owned()),
            scope: MetricScope::MemoryDomain,
            sampled_at: Some(sample(1_000_000_000, 1, BOOT_DOMAIN)),
            confidence: None,
            freshness_limit_ms: Some(1_000),
            estimation_method: None,
        },
    ];
    let batches = vec![
        TelemetryBatch {
            provider_id: CGROUP_PROVIDER.to_owned(),
            captured_at: sample(1_000_000_000, 1, BOOT_DOMAIN),
            observations: cgroup_observations,
        },
        TelemetryBatch {
            provider_id: PROC_PROVIDER.to_owned(),
            captured_at: sample(1_000_000_000, 1, BOOT_DOMAIN),
            observations: proc_observations,
        },
    ];
    let snapshot = BodySnapshot {
        collected_at: sample(1_000_000_000, 1, BOOT_DOMAIN),
        providers: vec![
            ProviderReport {
                provider_id: CGROUP_PROVIDER.to_owned(),
                status: ProviderStatus::Available,
                metrics_reported: 3,
                error: None,
            },
            ProviderReport {
                provider_id: PROC_PROVIDER.to_owned(),
                status: ProviderStatus::Available,
                metrics_reported: 3,
                error: None,
            },
        ],
        batches,
    };
    let evidence_configuration = TemporalEvidenceConfiguration::new(
        vec![
            ProviderClockReference {
                provider_id: CGROUP_PROVIDER.to_owned(),
                reference: freshness_reference.clone(),
            },
            ProviderClockReference {
                provider_id: PROC_PROVIDER.to_owned(),
                reference: freshness_reference.clone(),
            },
        ],
        vec![
            ProviderMetricFreshnessPolicy {
                provider_id: CGROUP_PROVIDER.to_owned(),
                metric: MetricKind::CgroupMemoryCurrent,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: CGROUP_PROVIDER.to_owned(),
                metric: MetricKind::CgroupMemoryLimit,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: CGROUP_PROVIDER.to_owned(),
                metric: MetricKind::CgroupMemoryHigh,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: PROC_PROVIDER.to_owned(),
                metric: MetricKind::CpuUtilization,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: PROC_PROVIDER.to_owned(),
                metric: MetricKind::MemoryUsed,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: PROC_PROVIDER.to_owned(),
                metric: MetricKind::MemoryCapacity,
                policy: freshness,
            },
        ],
    )
    .unwrap();

    let cycle_policy = TemporalAdaptiveCyclePolicy {
        metabolic: MetabolicBudgetPolicy {
            cpu_reserve_fraction: 0.1,
            max_evolution_cpu_fraction: 0.2,
            memory_reserve_bytes: 100,
            max_evolution_memory_bytes: 4_000,
            minimum_estimate_confidence: 0.7,
        },
        freshness: CgroupBudgetFreshnessPolicy {
            current: freshness,
            hard_limit: freshness,
            soft_pressure_threshold: freshness,
        },
        feedback: AllostaticResourceFeedbackPolicy {
            hard_scarcity_threshold_bytes: 128,
            soft_pressure_threshold_bytes: 1_024,
            pressure_rate_scale_basis_points: 5_000,
        },
        hysteresis: TemporalHysteresisPolicy {
            enter_pressure_samples: 1,
            enter_scarcity_samples: 1,
            exit_pressure_samples: 2,
            exit_scarcity_samples: 2,
            max_gap_ns: 1_000_000_000,
        },
        step: TemporalStepPolicy {
            max_step_ns: 1_000_000_000,
        },
    };
    let policy = TemporalAdaptiveCycleProviderPolicy {
        cycle: cycle_policy,
        metabolic_eligibility: TemporalMetabolicEligibilityPolicy {
            cpu: CpuBudgetRequirement::Required {
                minimum_fraction: 0.01,
            },
            memory: MemoryBudgetRequirement::Required {
                device_id: Some("host-ram".to_owned()),
                minimum_bytes: 1_024,
            },
        },
    };
    let mut cycle = TemporalAdaptiveCycle::new(&active_initial).unwrap();
    let mut system = allostasis();
    cycle
        .step_with_provider_evidence(
            TemporalAdaptiveCycleProviderInput {
                snapshot: &snapshot,
                evidence_configuration: &evidence_configuration,
                freshness_reference: &freshness_reference,
                active_reference: &active_now,
                cgroup_device_id: DEVICE,
                policy: &policy,
                desired_targets: &[(1, 0.1)],
            },
            &mut system,
        )
        .unwrap()
}

fn guardian() -> Guardian {
    Guardian::new(GuardianPolicy::conservative(
        ResourceVector::default(),
        10_000,
    ))
    .unwrap()
}

fn evaluate(
    report: &ba_core::temporal_adaptive_cycle::TemporalAdaptiveCycleProviderReport,
    cycle_id: &str,
) -> ShadowAdaptiveCycleReceipt {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    record_shadow_adaptive_cycle(&guardian(), &mut ledger, &journal, cycle_id, DEVICE, report)
        .unwrap()
}

#[test]
fn qualified_temporal_cycle_is_recorded_as_shadow_candidate_without_execution() {
    let report = report(1_010_000_000);
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    let receipt = record_shadow_adaptive_cycle(
        &guardian(),
        &mut ledger,
        &journal,
        "shadow-cycle-001",
        DEVICE,
        &report,
    )
    .unwrap();

    assert!(receipt.accepted_for_shadow_comparison, "{}", receipt.reason);
    assert_eq!(receipt.provider_count, 2);
    assert_eq!(receipt.observation_count, 6);
    assert_eq!(receipt.qualified_observation_count, 6);
    assert_eq!(
        receipt.journal_last_sequence - receipt.journal_first_sequence,
        3
    );
    let events = journal.list_page(&ledger, 0, 10).unwrap().events;
    assert_eq!(events.len(), 4);
    assert_eq!(
        events[2].payload.kind,
        JournalEventKind::AdaptationEvaluated
    );
    assert_eq!(events[3].payload.kind, JournalEventKind::AdaptationAccepted);
    assert!(ledger.list_events_page(0, 10).unwrap().events.is_empty());
    ledger.verify_integrity().unwrap();
}

#[test]
fn wrong_cgroup_identity_is_rejected_before_journaling() {
    let report = report(1_010_000_000);
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    let result = record_shadow_adaptive_cycle(
        &guardian(),
        &mut ledger,
        &journal,
        "shadow-cycle-wrong-cgroup-001",
        "cgroup:unexpected",
        &report,
    );
    assert!(matches!(
        result,
        Err(ba_kba_resource_bridge::ShadowAdaptiveCycleError::CgroupIdentityMismatch { .. })
    ));
    assert!(journal.list_page(&ledger, 0, 10).unwrap().events.is_empty());
}

#[test]
fn optional_unconfigured_telemetry_does_not_veto_qualified_admission_evidence() {
    let mut report = report(1_010_000_000);
    let mut optional = report
        .provider_evidence
        .observations
        .iter()
        .find(|item| item.observation.metric == MetricKind::MemoryUsed)
        .unwrap()
        .clone();
    optional.observation.metric = MetricKind::MemoryAvailable;
    optional.observation.status = ObservationStatus::Estimated;
    optional.observation.confidence = Some(0.0);
    optional.observation.freshness_limit_ms = None;
    optional.observation.estimation_method =
        Some("optional kernel estimate without admission policy".to_owned());
    optional.temporal_assessment = TemporalAssessment::MissingFreshnessPolicy;
    report.provider_evidence.observations.push(optional);
    report.provider_evidence.provider_reports[1].metrics_reported += 1;
    report.cycle.observation_count += 1;
    report.cycle.sequenced_observation_count += 1;

    let receipt = evaluate(&report, "shadow-cycle-optional-metric-001");
    assert!(receipt.accepted_for_shadow_comparison, "{}", receipt.reason);
    assert_eq!(receipt.observation_count, 7);
    assert_eq!(receipt.qualified_observation_count, 6);
}

#[test]
fn missing_required_cpu_observation_rejects_shadow_candidate() {
    let mut report = report(1_010_000_000);
    report
        .provider_evidence
        .observations
        .retain(|item| item.observation.metric != MetricKind::CpuUtilization);
    report.provider_evidence.provider_reports[1].metrics_reported -= 1;
    report.cycle.observation_count -= 1;
    report.cycle.sequenced_observation_count -= 1;

    let receipt = evaluate(&report, "shadow-cycle-missing-required-cpu-001");
    assert!(!receipt.accepted_for_shadow_comparison);
    assert_eq!(receipt.reason, "provider_evidence_unqualified");
}

#[test]
fn inconsistent_temporal_report_aggregates_are_rejected_in_shadow_mode() {
    let mut inconsistent_count = report(1_010_000_000);
    inconsistent_count.cycle.observation_count += 1;
    let receipt = evaluate(&inconsistent_count, "shadow-cycle-inconsistent-count-001");
    assert!(!receipt.accepted_for_shadow_comparison);
    assert_eq!(receipt.reason, "provider_report_inconsistent");

    let mut inconsistent_providers = report(1_010_000_000);
    inconsistent_providers.cycle.provider_count += 1;
    let receipt = evaluate(
        &inconsistent_providers,
        "shadow-cycle-inconsistent-providers-001",
    );
    assert!(!receipt.accepted_for_shadow_comparison);
    assert_eq!(receipt.reason, "provider_report_inconsistent");

    let mut unreported_provider = report(1_010_000_000);
    unreported_provider.provider_evidence.observations[0]
        .observation
        .provider_id = "unreported-provider".to_owned();
    let receipt = evaluate(&unreported_provider, "shadow-cycle-unreported-provider-001");
    assert!(!receipt.accepted_for_shadow_comparison);
    assert_eq!(receipt.reason, "provider_report_inconsistent");

    let mut inconsistent_rate = report(1_010_000_000);
    inconsistent_rate.effective_adaptation_rate_scale = 0.123;
    let receipt = evaluate(&inconsistent_rate, "shadow-cycle-inconsistent-rate-001");
    assert!(!receipt.accepted_for_shadow_comparison);
    assert_eq!(receipt.reason, "cycle_rate_mismatch");
}

#[test]
fn cycle_id_uses_the_journal_identifier_contract() {
    let report = report(1_010_000_000);
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    let result = record_shadow_adaptive_cycle(
        &guardian(),
        &mut ledger,
        &journal,
        "invalid/cycle/id",
        DEVICE,
        &report,
    );
    assert!(matches!(
        result,
        Err(ba_kba_resource_bridge::ShadowAdaptiveCycleError::InvalidCycleId)
    ));
    assert!(journal.list_page(&ledger, 0, 10).unwrap().events.is_empty());
}

#[test]
fn stale_provider_and_cgroup_evidence_is_rejected_in_shadow_mode() {
    let report = report(3_000_000_000);
    let receipt = evaluate(&report, "shadow-cycle-stale-001");
    assert!(!receipt.accepted_for_shadow_comparison);
    assert!(
        receipt.reason == "provider_evidence_unqualified"
            || receipt.reason == "cgroup_evidence_unqualified"
            || receipt.reason == "resource_state_unknown"
    );
}
