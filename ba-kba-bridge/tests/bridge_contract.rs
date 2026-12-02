// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use ba_core::cgroup_memory_budget::CgroupBudgetFreshnessPolicy;
use ba_core::hardware_telemetry::{
    MetricKind, MetricObservation, MetricScope, MetricUnit, ObservationStatus, SampleTime,
    TelemetryBatch,
};
use ba_core::metabolic_model::{MetabolicBudgetPolicy, SelfModelComposition};
use ba_core::temporal_regulation::{
    ClockDomain, FreshnessPolicy, SuspendSemantics, TemporalReference,
};
use ba_kba_resource_bridge::{
    MemoryAdmissionError, ResourceRefreshCoordinator, ResourceRefreshInput,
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

fn sample_time(tick: u128, sequence: Option<u64>, clock_domain: &str) -> SampleTime {
    SampleTime {
        clock_domain: clock_domain.to_owned(),
        monotonic_ticks: tick,
        resolution_ns: Some(1),
        sequence,
    }
}

fn observation(
    metric: MetricKind,
    value: Option<u64>,
    status: ObservationStatus,
    tick: u128,
    sequence: Option<u64>,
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
    sequence: Option<u64>,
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
            Some(11),
            DEVICE,
            CLOCK_DOMAIN,
        ),
        observation(
            MetricKind::CgroupMemoryLimit,
            Some(1_200),
            ObservationStatus::Measured,
            10,
            Some(11),
            DEVICE,
            CLOCK_DOMAIN,
        ),
        observation(
            MetricKind::CgroupMemoryHigh,
            None,
            ObservationStatus::Unbounded,
            10,
            Some(11),
            DEVICE,
            CLOCK_DOMAIN,
        ),
    ];
    let batch = TelemetryBatch {
        provider_id: PROVIDER.to_owned(),
        captured_at: sample_time(10, Some(11), CLOCK_DOMAIN),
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

fn refresh_runtime(
    coordinator: &mut ResourceRefreshCoordinator,
    runtime: &mut CognitiveRuntime,
    snapshot: &ResourceSnapshot,
    requested: &ResourceBudget,
    composition: &SelfModelComposition,
    reference: &TemporalReference,
    expected_cgroup_device_id: &str,
) -> Result<ba_kba_resource_bridge::RuntimeResourceRefreshReceipt, RuntimeResourceRefreshError> {
    let policy = metabolic_policy();
    let freshness = freshness_policy();
    coordinator.refresh_from_composition(
        runtime,
        ResourceRefreshInput {
            base_snapshot: snapshot,
            requested_budget: requested,
            composition,
            policy: &policy,
            reference,
            freshness: &freshness,
            expected_cgroup_device_id,
        },
    )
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
    let mut runtime = runtime(&snapshot, requested);
    let composition = composition_at(10, Some(11), DEVICE, CLOCK_DOMAIN);
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let receipt = refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &composition,
        &reference,
        DEVICE,
    )
    .unwrap();

    assert_eq!(runtime.resource_state().0, &snapshot);
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);
    assert_eq!(receipt.evidence.hard_limit_headroom_bytes, Some(400));
    assert_eq!(receipt.evidence.soft_pressure_headroom_bytes, Some(100));
    assert_eq!(
        receipt.evidence.applied_evolution_memory_cap_bytes,
        Some(100)
    );
    assert_eq!(receipt.evidence.cgroup_current_bytes, 600);
    assert!(receipt.evidence.temporal_assessment.all_fresh());
    assert!(receipt.evidence.temporal_assessment.is_sequence_qualified());
    assert_eq!(
        runtime.resource_state().1.max.cpu_millis,
        requested.max.cpu_millis
    );
    assert_eq!(
        runtime.resource_state().1.max.gpu_millis,
        requested.max.gpu_millis
    );
    assert_eq!(
        runtime.resource_state().1.max.vram_bytes,
        requested.max.vram_bytes
    );
    assert_eq!(
        runtime.resource_state().1.max.npu_units,
        requested.max.npu_units
    );
    assert_eq!(runtime.resource_state().0.available, snapshot.available);
    assert_eq!(
        runtime.resource_state().0.available_targets,
        snapshot.available_targets
    );
}

#[test]
fn explicit_unbounded_soft_threshold_does_not_become_numeric_free_memory() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);
    let composition = unbounded_soft_composition();
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let receipt = refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &composition,
        &reference,
        DEVICE,
    )
    .unwrap();

    assert_eq!(receipt.evidence.hard_limit_headroom_bytes, Some(400));
    assert_eq!(receipt.evidence.soft_pressure_headroom_bytes, None);
    assert_eq!(
        receipt.evidence.applied_evolution_memory_cap_bytes,
        Some(400)
    );
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 400);
}

#[test]
fn missing_sequence_is_rejected_without_advancing_coordinator_then_valid_retry_succeeds() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);
    let missing_sequence = composition_at(10, None, DEVICE, CLOCK_DOMAIN);
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let rejected = refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &missing_sequence,
        &reference,
        DEVICE,
    );
    assert!(matches!(
        rejected,
        Err(RuntimeResourceRefreshError::BudgetDerivation(_))
    ));
    assert_eq!(runtime.resource_state().0, &snapshot);
    assert_eq!(runtime.resource_state().1, &requested);
    assert!(coordinator.last_epoch().is_none());

    // Retry at the same tick with a valid provider sequence: rejection did not
    // partially commit the coordinator's sequence guard.
    let valid = composition_at(10, Some(11), DEVICE, CLOCK_DOMAIN);
    refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &valid,
        &reference,
        DEVICE,
    )
    .unwrap();
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);
}

#[test]
fn wrong_cgroup_identity_is_rejected_before_resource_state_changes() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);
    let composition = composition_at(10, Some(11), "cgroup:other", CLOCK_DOMAIN);
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let result = refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &composition,
        &reference,
        DEVICE,
    );
    assert!(matches!(
        result,
        Err(RuntimeResourceRefreshError::EvidenceEpoch(
            ba_kba_resource_bridge::ResourceEpochError::MissingObservation(_)
        ))
    ));
    assert_eq!(runtime.resource_state().0, &snapshot);
    assert_eq!(runtime.resource_state().1, &requested);
    assert!(coordinator.last_epoch().is_none());
}

#[test]
fn stale_temporal_evidence_cannot_change_kba_budget_or_coordinator_state() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);
    let composition = composition_at(10, Some(11), DEVICE, CLOCK_DOMAIN);
    let stale_reference = temporal_reference(2_000_000_010, CLOCK_SOURCE, CLOCK_EPOCH);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let result = refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &composition,
        &stale_reference,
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
    assert!(coordinator.last_epoch().is_none());
}

#[test]
fn valid_refresh_is_atomic_and_preserves_the_cognitive_network() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);
    let initial_network_version = runtime.network().version();
    let composition = composition_at(10, Some(11), DEVICE, CLOCK_DOMAIN);
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let receipt = refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &composition,
        &reference,
        DEVICE,
    )
    .unwrap();

    assert_eq!(runtime.resource_state().0, &snapshot);
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);
    assert_eq!(
        runtime.resource_state().1.max.cpu_millis,
        requested.max.cpu_millis
    );
    assert_eq!(runtime.network().version(), initial_network_version);
    assert_eq!(receipt.evidence.admitted_budget_ram_bytes, 100);
    assert_eq!(receipt.epoch.provider_id, PROVIDER);
    assert!(receipt.evidence.temporal_assessment.all_fresh());
    assert!(receipt.evidence.temporal_assessment.is_sequence_qualified());
    assert!(coordinator.last_epoch().is_some());
}

#[test]
fn replay_and_out_of_order_samples_do_not_mutate_installed_budget() {
    let snapshot = base_snapshot();
    let requested = requested_budget(&snapshot);
    let mut runtime = runtime(&snapshot, requested);
    let mut coordinator = ResourceRefreshCoordinator::new();
    let first = composition_at(10, Some(11), DEVICE, CLOCK_DOMAIN);
    let first_reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &first,
        &first_reference,
        DEVICE,
    )
    .unwrap();
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);

    let replay = refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &first,
        &first_reference,
        DEVICE,
    );
    assert!(matches!(
        replay,
        Err(RuntimeResourceRefreshError::BudgetDerivation(_))
    ));
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);

    // The clock may have coarse resolution; a strictly newer provider sequence
    // can still qualify another sample at the same monotonic tick.
    let next_same_tick = composition_at(10, Some(12), DEVICE, CLOCK_DOMAIN);
    refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &next_same_tick,
        &first_reference,
        DEVICE,
    )
    .unwrap();
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);

    let older = composition_at(9, Some(13), DEVICE, CLOCK_DOMAIN);
    let older_reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let out_of_order = refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &older,
        &older_reference,
        DEVICE,
    );
    assert!(matches!(
        out_of_order,
        Err(RuntimeResourceRefreshError::EvidenceEpoch(
            ba_kba_resource_bridge::ResourceEpochError::NonMonotonicSample { .. }
        ))
    ));
    assert_eq!(runtime.resource_state().1.max.ram_bytes, 100);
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

    let composition = composition_at(10, Some(11), DEVICE, CLOCK_DOMAIN);
    let reference = temporal_reference(10, CLOCK_SOURCE, CLOCK_EPOCH);
    let mut coordinator = ResourceRefreshCoordinator::new();
    refresh_runtime(
        &mut coordinator,
        &mut runtime,
        &snapshot,
        &requested,
        &composition,
        &reference,
        DEVICE,
    )
    .unwrap();

    assert_eq!(
        runtime.execute_with_control(
            &request(),
            &ExecutionControl::unbounded(),
            &oversized_leases
        ),
        Err(RuntimeError::LeaseCapacityExceedsBudget)
    );
}
