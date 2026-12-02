// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use ba_core::cgroup_memory_budget::{
    advisory_cgroup_memory_budget, advisory_cgroup_memory_budget_with_temporal_sequence,
    CgroupBudgetFreshnessPolicy,
};
use ba_core::hardware_telemetry::{
    MetricKind, MetricObservation, MetricScope, MetricUnit, ObservationStatus, SampleTime,
    TelemetryBatch,
};
use ba_core::metabolic_model::{MetabolicBudgetPolicy, SelfModelComposition};
use ba_core::temporal_regulation::{
    ClockDomain, FreshnessPolicy, SuspendSemantics, TemporalReference, TemporalSequenceGuard,
};
use ba_kba_resource_bridge::{
    constrain_optional_evolution_admission, MemoryAdmissionError, ResourceRefreshCoordinator,
    RuntimeResourceRefreshError,
};
use kba_cognitive_runtime::{
    AdaptiveCognitiveNetwork, CognitiveRequest, CognitiveRuntime, ExecutionControl,
    ExecutionLeaseManager, ExecutionTarget, ExecutorRegistry, ResourceBudget, ResourceSnapshot,
    ResourceVector, RuntimeError, CONTRACT_SCHEMA_VERSION,
};
use serde_json::json;

const PROVIDER: &str = "bridge-contract-test-provider";
const DEVICE: &str = "cgroup:bridge-contract-test";
const CLOCK_SOURCE: &str = "bridge-test-monotonic";
const CLOCK_EPOCH: &str = "bridge-test-epoch";
const CLOCK_DOMAIN: &str = "bridge-test-monotonic@bridge-test-epoch";

fn sample_time(tick: u128, sequence: u64, clock_domain: &str) -> SampleTime {
    SampleTime {
        clock_domain: clock_domain.to_owned(),
        monotonic_ticks: tick,
        resolution_ns: Some(1),
        sequence: Some(sequence),
    }
}

fn observation(
    metric: MetricKind,
    value: Option<u64>,
    status: ObservationStatus,
    tick: u128,
    sequence: u64,
    device: &str,
    clock_domain: &str,
) -> MetricObservation<f64> {
    MetricObservation {
        metric,
        value: value.map(|bytes| bytes as f64),
        unit: MetricUnit::Bytes,
        status,
        provider_id: PROVIDER.to_owned(),
        device_id: Some(device.to_owned()),
        scope: MetricScope::Cgroup,
        sampled_at: Some(sample_time(tick, sequence, clock_domain)),
        confidence: None,
        freshness_limit_ms: Some(1_000),
        estimation_method: None,
    }
}

fn composition_at(
    tick: u128,
    sequence: u64,
    device: &str,
    clock_domain: &str,
) -> SelfModelComposition {
    let observations = vec![
        observation(
            MetricKind::CgroupMemoryCurrent,
            Some(600),
            ObservationStatus::Measured,
            tick,
            sequence,
            device,
            clock_domain,
        ),
        observation(
            MetricKind::CgroupMemoryLimit,
            Some(1_200),
            ObservationStatus::Measured,
            tick,
            sequence,
            device,
            clock_domain,
        ),
        observation(
            MetricKind::CgroupMemoryHigh,
            Some(800),
            ObservationStatus::Measured,
            tick,
            sequence,
            device,
            clock_domain,
        ),
    ];
    let batch = TelemetryBatch {
        provider_id: PROVIDER.to_owned(),
        captured_at: sample_time(tick, sequence, clock_domain),
        observations,
    };
    SelfModelComposition::from_batches(&[batch]).unwrap()
}

fn unbounded_soft_composition() -> SelfModelComposition {
    let observations = vec![
        observation(
            MetricKind::CgroupMemoryCurrent,
            Some(600),
            ObservationStatus::Measured,
            10,
            11,
            DEVICE,
            CLOCK_DOMAIN,
        ),
        observation(
            MetricKind::CgroupMemoryLimit,
            Some(1_200),
            ObservationStatus::Measured,
            10,
            11,
            DEVICE,
            CLOCK_DOMAIN,
        ),
        observation(
            MetricKind::CgroupMemoryHigh,
            None,
            ObservationStatus::Unbounded,
            10,
            11,
            DEVICE,
            CLOCK_DOMAIN,
        ),
    ];
    let batch = TelemetryBatch {
        provider_id: PROVIDER.to_owned(),
        captured_at: sample_time(10, 11, CLOCK_DOMAIN),
        observations,
    };
    SelfModelComposition::from_batches(&[batch]).unwrap()
}

fn metabolic_policy() -> MetabolicBudgetPolicy {
    MetabolicBudgetPolicy {
        cpu_reserve_fraction: 0.1,
        max_evolution_cpu_fraction: 0.2,
        memory_reserve_bytes: 100,
        max_evolution_memory_bytes: 400,
        minimum_estimate_confidence: 0.7,
    }
}

fn freshness_policy() -> CgroupBudgetFreshnessPolicy {
    let freshness = FreshnessPolicy {
        max_age_ns: 1_000_000_000,
    };
    CgroupBudgetFreshnessPolicy {
        current: freshness,
        hard_limit: freshness,
        soft_pressure_threshold: freshness,
    }
}

fn temporal_reference(tick: u128, clock_source: &str, clock_epoch: &str) -> TemporalReference {
    TemporalReference {
        domain: ClockDomain {
            source: clock_source.to_owned(),
            epoch: clock_epoch.to_owned(),
        },
        ticks_ns: tick,
        resolution_ns: 1,
        suspend_semantics: SuspendSemantics::IncludesSuspend,
    }
}

fn qualified_budget(
    composition: &SelfModelComposition,
    reference: &TemporalReference,
) -> ba_core::cgroup_memory_budget::CgroupMemoryBudget {
    let mut guard = TemporalSequenceGuard::default();
    advisory_cgroup_memory_budget_with_temporal_sequence(
        composition,
        DEVICE,
        &metabolic_policy(),
        reference,
        &freshness_policy(),
        &mut guard,
    )
    .unwrap()
}

fn base_snapshot() -> ResourceSnapshot {
    ResourceSnapshot {
        total: ResourceVector {
            cpu_millis: 2_000,
            ram_bytes: 2_000,
            gpu_millis: 1_000,
            vram_bytes: 1_000,
            npu_units: 4,
        },
        available: ResourceVector {
            cpu_millis: 1_000,
            ram_bytes: 800,
            gpu_millis: 500,
            vram_bytes: 400,
            npu_units: 2,
        },
        available_targets: vec![ExecutionTarget::Cpu, ExecutionTarget::Gpu],
    }
}

fn requested_budget(snapshot: &ResourceSnapshot) -> ResourceBudget {
    ResourceBudget::new(
        ResourceVector {
            cpu_millis: 400,
            ram_bytes: 700,
            gpu_millis: 200,
            vram_bytes: 150,
            npu_units: 1,
        },
        snapshot,
    )
    .unwrap()
}

fn runtime(snapshot: &ResourceSnapshot, budget: ResourceBudget) -> CognitiveRuntime {
    CognitiveRuntime::new(
        AdaptiveCognitiveNetwork::default(),
        snapshot.clone(),
        budget,
        ExecutorRegistry::default(),
    )
    .unwrap()
}

fn request() -> CognitiveRequest {
    CognitiveRequest {
        schema_version: CONTRACT_SCHEMA_VERSION,
        request_id: "bridge-contract-test-request".to_owned(),
        intent: "bridge-contract-test".to_owned(),
        context_tags: Default::default(),
        required_capabilities: Vec::new(),
        input: json!({}),
        max_components: 1,
    }
}

#[test]
fn finite_limits_reduce_only_optional_ram_and_preserve_environment_snapshot() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let composition = composition_at(10, 11, DEVICE, CLOCK_DOMAIN);
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let cgroup = qualified_budget(&composition, &reference);

    let admission =
        constrain_optional_evolution_admission(&snapshot, &requested, &cgroup, DEVICE).unwrap();

    assert_eq!(admission.resource_snapshot, snapshot);
    assert_eq!(admission.resource_budget.max.ram_bytes, 100);
    assert_eq!(admission.evidence.hard_limit_headroom_bytes, Some(400));
    assert_eq!(admission.evidence.soft_pressure_headroom_bytes, Some(100));
    assert_eq!(\n        admission.evidence.applied_evolution_memory_cap_bytes,\n        Some(100)\n    );
    assert_eq!(admission.evidence.cgroup_current_bytes, 600);
    assert!(admission.evidence.temporal_assessment.all_fresh());
    assert!(admission\n        .evidence\n        .temporal_assessment\n        .is_sequence_qualified());

    assert_eq!(\n        admission.resource_budget.max.cpu_millis,\n        requested.max.cpu_millis\n    );
    assert_eq!(\n        admission.resource_budget.max.gpu_millis,\n        requested.max.gpu_millis\n    );
    assert_eq!(\n        admission.resource_budget.max.vram_bytes,\n        requested.max.vram_bytes\n    );
    assert_eq!(\n        admission.resource_budget.max.npu_units,\n        requested.max.npu_units\n    );
    assert_eq!(admission.resource_snapshot.available, snapshot.available);
    assert_eq!(\n        admission.resource_snapshot.available_targets,\n        snapshot.available_targets\n    );
}

#[test]
fn explicit_unbounded_soft_threshold_does_not_become_numeric_free_memory() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let composition = unbounded_soft_composition();
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let cgroup = qualified_budget(&composition, &reference);

    let admission =
        constrain_optional_evolution_admission(&snapshot, &requested, &cgroup, DEVICE).unwrap();

    assert_eq!(admission.evidence.hard_limit_headroom_bytes, Some(400));
    assert_eq!(admission.evidence.soft_pressure_headroom_bytes, None);
    assert_eq!(\n        admission.evidence.applied_evolution_memory_cap_bytes,\n        Some(400)\n    );
    assert_eq!(admission.resource_budget.max.ram_bytes, 400);
}

#[test]
fn legacy_unqualified_budget_is_rejected_fail_closed() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let composition = composition_at(10, 11, DEVICE, CLOCK_DOMAIN);
    let legacy = advisory_cgroup_memory_budget(&composition, DEVICE, &metabolic_policy()).unwrap();

    assert!(matches!(
        constrain_optional_evolution_admission(&snapshot, &requested, &legacy, DEVICE),
        Err(MemoryAdmissionError::TemporalEvidenceUnqualified { .. })
    ));
}

#[test]
fn wrong_cgroup_identity_is_rejected() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let composition = composition_at(10, 11, DEVICE, CLOCK_DOMAIN);
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let cgroup = qualified_budget(&composition, &reference);

    assert!(matches!(
        constrain_optional_evolution_admission(&snapshot, &requested, &cgroup, "cgroup:other"),
        Err(MemoryAdmissionError::CgroupIdentityMismatch { .. })
    ));
}

#[test]
fn stale_temporal_evidence_cannot_change_kba_budget_or_sequence_guard() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);
    let composition = composition_at(10, 11, DEVICE, CLOCK_DOMAIN);
    let stale_reference = temporal_reference(2_000_000_010, CLOCK_SOURCE, CLOCK_EPOCH);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let mut sequence_guard = TemporalSequenceGuard::default();
    let guard_before = sequence_guard.clone();

    let result = coordinator.refresh_from_composition(
        &mut runtime,
        &snapshot,
        &requested,
        &composition,
        &metabolic_policy(),
        &stale_reference,
        &freshness_policy(),
        &mut sequence_guard,
        DEVICE,
    );

    assert!(matches!(
        result,
        Err(RuntimeResourceRefreshError::Admission(
            MemoryAdmissionError::TemporalEvidenceUnqualified { .. }
        ))
    ));
    assert_eq!(runtime.resource_state().0, &snapshot);
    assert_eq!(runtime.resource_state().1, &requested);
    assert_eq!(sequence_guard, guard_before);
    assert!(coordinator.last_epoch().is_none());
}

#[test]
fn valid_refresh_is_atomic_and_preserves_the_cognitive_network() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);
    let initial_network_version = runtime.network().version();
    let composition = composition_at(10, 11, DEVICE, CLOCK_DOMAIN);
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let mut sequence_guard = TemporalSequenceGuard::default();

    let receipt = coordinator
        .refresh_from_composition(
            &mut runtime,
            &snapshot,
            &requested,
            &composition,
            &metabolic_policy(),
            &reference,
            &freshness_policy(),
            &mut sequence_guard,
            DEVICE,
        )
        .unwrap();

    assert_eq!(runtime.resource_state().0, &snapshot);
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);
    assert_eq!(\n        runtime.resource_state().1.max.cpu_millis,\n        requested.max.cpu_millis\n    );
    assert_eq!(runtime.network().version(), initial_network_version);
    assert_eq!(receipt.evidence.admitted_budget_ram_bytes, 100);
    assert_eq!(receipt.epoch.provider_id, PROVIDER);
    assert!(receipt.evidence.temporal_assessment.all_fresh());
    assert!(receipt.evidence.temporal_assessment.is_sequence_qualified());
    assert_ne!(sequence_guard, TemporalSequenceGuard::default());
}

#[test]
fn replayed_sequence_and_out_of_order_tick_do_not_mutate_installed_budget() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let mut sequence_guard = TemporalSequenceGuard::default();

    let first = composition_at(10, 11, DEVICE, CLOCK_DOMAIN);
    let first_reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    coordinator
        .refresh_from_composition(
            &mut runtime,
            &snapshot,
            &requested,
            &first,
            &metabolic_policy(),
            &first_reference,
            &freshness_policy(),
            &mut sequence_guard,
            DEVICE,
        )
        .unwrap();
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);
    let committed_guard = sequence_guard.clone();

    let replay = coordinator.refresh_from_composition(
        &mut runtime,
        &snapshot,
        &requested,
        &first,
        &metabolic_policy(),
        &first_reference,
        &freshness_policy(),
        &mut sequence_guard,
        DEVICE,
    );
    assert!(matches!(
        replay,
        Err(RuntimeResourceRefreshError::BudgetDerivation(_))
            | Err(RuntimeResourceRefreshError::EvidenceEpoch(
                ba_kba_resource_bridge::ResourceEpochError::NonMonotonicSample { .. }
            ))
    ));
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);
    assert_eq!(sequence_guard, committed_guard);

    let older = composition_at(9, 10, DEVICE, CLOCK_DOMAIN);
    let older_reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let out_of_order = coordinator.refresh_from_composition(
        &mut runtime,
        &snapshot,
        &requested,
        &older,
        &metabolic_policy(),
        &older_reference,
        &freshness_policy(),
        &mut sequence_guard,
        DEVICE,
    );
    assert!(matches!(
        out_of_order,
        Err(RuntimeResourceRefreshError::EvidenceEpoch(
            ba_kba_resource_bridge::ResourceEpochError::NonMonotonicSample { .. }
        ))
    ));
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);
    assert_eq!(sequence_guard, committed_guard);
}

#[test]
fn runtime_resource_replacement_rejects_invalid_budget_without_partial_mutation() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);

    let invalid = ResourceBudget {
        max: ResourceVector {
            ram_bytes: snapshot.available.ram_bytes + 1,
            ..requested.max
        },
    };
    assert_eq!(
        runtime.replace_resource_state(snapshot.clone(), invalid),
        Err(RuntimeError::BudgetExceedsAvailability)
    );
    assert_eq!(runtime.resource_state().0, &snapshot);
    assert_eq!(runtime.resource_state().1, &requested);
}

#[test]
fn oversized_lease_manager_is_rejected_after_budget_reduction() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);
    let oversized_leases = ExecutionLeaseManager::new(requested.max, 1, 0).unwrap();

    let composition = composition_at(10, 11, DEVICE, CLOCK_DOMAIN);
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let mut sequence_guard = TemporalSequenceGuard::default();
    coordinator
        .refresh_from_composition(
            &mut runtime,
            &snapshot,
            &requested,
            &composition,
            &metabolic_policy(),
            &reference,
            &freshness_policy(),
            &mut sequence_guard,
            DEVICE,
        )
        .unwrap();

    assert_eq!(
        runtime.execute_with_control(\n            &request(),\n            &ExecutionControl::unbounded(),\n            &oversized_leases\n        ),
        Err(RuntimeError::LeaseCapacityExceedsBudget)
    );
}
