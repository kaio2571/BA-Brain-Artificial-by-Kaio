// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use kba_cognitive_runtime::{
    AdaptiveCognitiveNetwork, CognitiveCapability, CognitiveConnection, CognitiveFeedback,
    CognitiveRequest, CognitiveRuntime, ComponentExecutor, ComponentId, ConnectionKind,
    ExecutionTarget, ExecutorRegistry, FeedbackOutcome, NetworkNode, NeuralComponent,
    NeuralComponentKind, ProcessingProfile, ResourceBudget, ResourceSnapshot, ResourceVector,
    CONTRACT_SCHEMA_VERSION,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn snapshot() -> ResourceSnapshot {
    ResourceSnapshot {
        total: ResourceVector {
            cpu_millis: 8_000,
            ram_bytes: 16_000_000_000,
            gpu_millis: 4_000,
            vram_bytes: 8_000_000_000,
            npu_units: 1,
        },
        available: ResourceVector {
            cpu_millis: 8_000,
            ram_bytes: 12_000_000_000,
            gpu_millis: 3_000,
            vram_bytes: 6_000_000_000,
            npu_units: 1,
        },
        available_targets: vec![ExecutionTarget::Cpu, ExecutionTarget::Gpu],
    }
}

fn capability() -> CognitiveCapability {
    CognitiveCapability {
        id: "mathematics".into(),
        name: "Matemática".to_owned(),
        domain: "reasoning".to_owned(),
        intent_tags: BTreeSet::from(["calculation".to_owned(), "math".to_owned()]),
        context_tags: BTreeSet::from(["cost_estimate".to_owned()]),
        enabled: true,
    }
}

fn component(
    id: &str,
    kind: NeuralComponentKind,
    cost: ResourceVector,
    baseline_quality: f32,
) -> NeuralComponent {
    NeuralComponent {
        id: id.into(),
        name: id.to_owned(),
        kind,
        supported_capabilities: BTreeSet::from(["mathematics".into()]),
        context_tags: BTreeSet::from(["cost_estimate".to_owned()]),
        execution_target: ExecutionTarget::Cpu,
        estimated_cost: cost,
        resource_estimate_available: true,
        baseline_quality,
        enabled: true,
        metadata: BTreeMap::new(),
    }
}

fn request() -> CognitiveRequest {
    CognitiveRequest {
        schema_version: CONTRACT_SCHEMA_VERSION,
        request_id: "req-001".to_owned(),
        intent: "calculation".to_owned(),
        context_tags: BTreeSet::from(["cost_estimate".to_owned()]),
        required_capabilities: vec!["mathematics".into()],
        input: json!({"units": 250, "unit_cost": 12.5}),
        max_components: 4,
    }
}

fn network() -> AdaptiveCognitiveNetwork {
    let mut network = AdaptiveCognitiveNetwork::default();
    network.add_capability(capability()).unwrap();
    let calculator = component(
        "local-calculator",
        NeuralComponentKind::DeterministicTool,
        ResourceVector {
            cpu_millis: 100,
            ram_bytes: 1_000_000,
            ..ResourceVector::default()
        },
        0.95,
    );
    network.add_component(calculator).unwrap();
    network
        .add_connection(CognitiveConnection {
            from: NetworkNode::Capability("mathematics".into()),
            to: NetworkNode::Component("local-calculator".into()),
            kind: ConnectionKind::Supports,
            weight: 0.9,
            observations: 10,
            successes: 9,
        })
        .unwrap();
    network
}

struct MockExecutor;

impl ComponentExecutor for MockExecutor {
    fn execute(
        &self,
        request: &CognitiveRequest,
        _component: &NeuralComponent,
    ) -> Result<Value, String> {
        let units = request.input["units"].as_u64().unwrap_or_default();
        let unit_cost = request.input["unit_cost"].as_f64().unwrap_or_default();
        Ok(json!({"total_cost": units as f64 * unit_cost}))
    }
}

#[test]
fn planner_selects_a_registered_component_and_reserves_its_resources() {
    let network = network();
    let snapshot = snapshot();
    let budget = ResourceBudget::new(
        ResourceVector {
            cpu_millis: 4_000,
            ram_bytes: 4_000_000_000,
            ..ResourceVector::default()
        },
        &snapshot,
    )
    .unwrap();
    let mut registry = ExecutorRegistry::default();
    registry.register(ComponentId::from("local-calculator"), MockExecutor);
    let runtime = CognitiveRuntime::new(network, snapshot, budget, registry).unwrap();

    let plan = runtime.plan(&request()).unwrap();

    assert_eq!(plan.selections.len(), 1);
    assert_eq!(
        plan.selections[0].component_id,
        ComponentId::from("local-calculator")
    );
    assert_eq!(plan.reserved_resources.cpu_millis, 100);
    assert!(plan.selections[0].routing_score > 0.8);
}

#[test]
fn runtime_executes_without_copying_user_payload_into_telemetry() {
    let snapshot = snapshot();
    let budget = ResourceBudget::from_profile(&snapshot, ProcessingProfile::Medium).unwrap();
    let mut registry = ExecutorRegistry::default();
    registry.register(ComponentId::from("local-calculator"), MockExecutor);
    let runtime = CognitiveRuntime::new(network(), snapshot, budget, registry).unwrap();

    let report = runtime.execute(&request()).unwrap();

    assert!(report.complete);
    assert_eq!(report.outputs[0].value["total_cost"], json!(3125.0));
    let serialized = serde_json::to_string(&report).unwrap();
    assert!(!serialized.contains("unit_cost"));
    assert_eq!(
        report.events[0].status,
        kba_cognitive_runtime::ExecutionStatus::Completed
    );
}

#[test]
fn planner_rejects_components_that_exceed_the_resource_budget() {
    let mut network = AdaptiveCognitiveNetwork::default();
    network.add_capability(capability()).unwrap();
    network
        .add_component(component(
            "oversized-model",
            NeuralComponentKind::LanguageModel,
            ResourceVector {
                cpu_millis: 2_000,
                ram_bytes: 10_000_000_000,
                ..ResourceVector::default()
            },
            1.0,
        ))
        .unwrap();
    let snapshot = snapshot();
    let budget = ResourceBudget::new(
        ResourceVector {
            cpu_millis: 4_000,
            ram_bytes: 2_000_000_000,
            ..ResourceVector::default()
        },
        &snapshot,
    )
    .unwrap();
    let mut registry = ExecutorRegistry::default();
    registry.register(ComponentId::from("oversized-model"), MockExecutor);
    let runtime = CognitiveRuntime::new(network, snapshot, budget, registry).unwrap();

    assert!(matches!(
        runtime.plan(&request()),
        Err(kba_cognitive_runtime::RuntimeError::NoEligibleComponent(id))
            if id == kba_cognitive_runtime::CapabilityId::from("mathematics")
    ));
}

#[test]
fn unmeasured_components_are_not_selected_as_zero_cost() {
    let mut network = AdaptiveCognitiveNetwork::default();
    network.add_capability(capability()).unwrap();
    let mut unknown = component(
        "unknown-cost",
        NeuralComponentKind::LanguageModel,
        ResourceVector::default(),
        1.0,
    );
    unknown.resource_estimate_available = false;
    network.add_component(unknown).unwrap();
    let snapshot = snapshot();
    let budget = ResourceBudget::from_profile(&snapshot, ProcessingProfile::Ultra).unwrap();
    let mut registry = ExecutorRegistry::default();
    registry.register(ComponentId::from("unknown-cost"), MockExecutor);
    let runtime = CognitiveRuntime::new(network, snapshot, budget, registry).unwrap();

    assert!(matches!(
        runtime.plan(&request()),
        Err(kba_cognitive_runtime::RuntimeError::NoEligibleComponent(_))
    ));
}

#[test]
fn evaluated_feedback_changes_connection_priority_and_versions_the_network() {
    let mut network = network();
    let original_version = network.version();
    let feedback = CognitiveFeedback {
        capability_id: "mathematics".into(),
        component_id: "local-calculator".into(),
        outcome: FeedbackOutcome::Success,
        validation_ref: "validation-run-001".to_owned(),
        notes: Some("Replay determinístico aprovado.".to_owned()),
    };

    let update = network.record_evaluated_feedback(feedback, 0.2).unwrap();

    assert!(update.updated_weight > update.previous_weight);
    assert_eq!(update.observations, 11);
    assert!(!update.already_applied);
    assert!(network.version() > original_version);
}

#[test]
fn feedback_retry_with_same_validation_reference_is_idempotent() {
    let mut network = network();
    let feedback = CognitiveFeedback {
        capability_id: "mathematics".into(),
        component_id: "local-calculator".into(),
        outcome: FeedbackOutcome::Success,
        validation_ref: "validation-idempotency-001".to_owned(),
        notes: None,
    };

    let first = network
        .record_evaluated_feedback(feedback.clone(), 0.2)
        .unwrap();
    let version_after_first = network.version();
    let history_after_first = network.feedback_history().to_vec();

    // A retry may arrive with a different transport request and learning rate.
    // The persisted validation reference still prevents a second update.
    let retry = network.record_evaluated_feedback(feedback, 0.9).unwrap();

    assert!(retry.already_applied);
    assert_eq!(retry.previous_weight, first.updated_weight);
    assert_eq!(retry.updated_weight, first.updated_weight);
    assert_eq!(retry.observations, first.observations);
    assert_eq!(network.version(), version_after_first);
    assert_eq!(network.feedback_history(), history_after_first);
}

#[test]
fn validation_reference_cannot_be_reused_for_a_conflicting_outcome() {
    let mut network = network();
    let first = CognitiveFeedback {
        capability_id: "mathematics".into(),
        component_id: "local-calculator".into(),
        outcome: FeedbackOutcome::Success,
        validation_ref: "validation-conflict-001".to_owned(),
        notes: None,
    };
    network.record_evaluated_feedback(first, 0.2).unwrap();
    let before_conflict = network.clone();
    let conflicting = CognitiveFeedback {
        capability_id: "mathematics".into(),
        component_id: "local-calculator".into(),
        outcome: FeedbackOutcome::Failure,
        validation_ref: "validation-conflict-001".to_owned(),
        notes: None,
    };

    assert!(matches!(
        network.record_evaluated_feedback(conflicting, 0.2),
        Err(kba_cognitive_runtime::NetworkError::FeedbackReferenceConflict)
    ));
    assert_eq!(network, before_conflict);
}

#[test]
fn carry_learning_discards_changed_component_evidence_and_preserves_other_routes() {
    let mut previous = network();
    previous
        .add_component(component(
            "backup-calculator",
            NeuralComponentKind::DeterministicTool,
            ResourceVector {
                cpu_millis: 80,
                ram_bytes: 500_000,
                ..ResourceVector::default()
            },
            0.8,
        ))
        .unwrap();
    previous
        .add_connection(CognitiveConnection {
            from: NetworkNode::Capability("mathematics".into()),
            to: NetworkNode::Component("backup-calculator".into()),
            kind: ConnectionKind::Supports,
            weight: 0.4,
            observations: 2,
            successes: 1,
        })
        .unwrap();
    previous
        .record_evaluated_feedback(
            CognitiveFeedback {
                capability_id: "mathematics".into(),
                component_id: "local-calculator".into(),
                outcome: FeedbackOutcome::Success,
                validation_ref: "component-revision-validation".to_owned(),
                notes: None,
            },
            0.2,
        )
        .unwrap();

    let mut replacement = network();
    replacement
        .add_component(component(
            "backup-calculator",
            NeuralComponentKind::DeterministicTool,
            ResourceVector {
                cpu_millis: 80,
                ram_bytes: 500_000,
                ..ResourceVector::default()
            },
            0.8,
        ))
        .unwrap();
    replacement
        .add_connection(CognitiveConnection {
            from: NetworkNode::Capability("mathematics".into()),
            to: NetworkNode::Component("backup-calculator".into()),
            kind: ConnectionKind::Supports,
            weight: 0.1,
            observations: 1,
            successes: 0,
        })
        .unwrap();
    let mut replacement_value = serde_json::to_value(replacement).unwrap();
    replacement_value["components"]["local-calculator"]["baseline_quality"] = json!(0.7);
    let mut replacement: AdaptiveCognitiveNetwork =
        serde_json::from_value(replacement_value).unwrap();

    replacement.carry_learning_from(&previous).unwrap();

    let local = replacement
        .connections()
        .iter()
        .find(|edge| edge.to == NetworkNode::Component("local-calculator".into()))
        .unwrap();
    let backup = replacement
        .connections()
        .iter()
        .find(|edge| edge.to == NetworkNode::Component("backup-calculator".into()))
        .unwrap();
    assert_eq!(local.weight, 0.9);
    assert_eq!(local.observations, 10);
    assert_eq!(backup.weight, 0.4);
    assert_eq!(backup.observations, 2);
    assert!(replacement.feedback_history().is_empty());
}

#[test]
fn carry_learning_discards_evidence_when_capability_definition_changes() {
    let mut previous = network();
    previous
        .record_evaluated_feedback(
            CognitiveFeedback {
                capability_id: "mathematics".into(),
                component_id: "local-calculator".into(),
                outcome: FeedbackOutcome::Success,
                validation_ref: "capability-revision-validation".to_owned(),
                notes: None,
            },
            0.2,
        )
        .unwrap();

    let mut replacement_value = serde_json::to_value(network()).unwrap();
    replacement_value["capabilities"]["mathematics"]["intent_tags"] =
        json!(["updated-calculation-intent"]);
    let mut replacement: AdaptiveCognitiveNetwork =
        serde_json::from_value(replacement_value).unwrap();

    replacement.carry_learning_from(&previous).unwrap();

    assert_eq!(replacement.connections()[0].weight, 0.9);
    assert_eq!(replacement.connections()[0].observations, 10);
    assert!(replacement.feedback_history().is_empty());
}

#[test]
fn feedback_payload_metadata_is_bounded_without_mutating_the_network() {
    let mut network = network();
    let initial = network.clone();

    let oversized_reference = CognitiveFeedback {
        capability_id: "mathematics".into(),
        component_id: "local-calculator".into(),
        outcome: FeedbackOutcome::Success,
        validation_ref: "r".repeat(257),
        notes: None,
    };
    assert!(matches!(
        network.record_evaluated_feedback(oversized_reference, 0.1),
        Err(kba_cognitive_runtime::NetworkError::InvalidFeedback(_))
    ));
    assert_eq!(network, initial);

    let oversized_notes = CognitiveFeedback {
        capability_id: "mathematics".into(),
        component_id: "local-calculator".into(),
        outcome: FeedbackOutcome::Success,
        validation_ref: "validation-notes-limit".to_owned(),
        notes: Some("n".repeat(1025)),
    };
    assert!(matches!(
        network.record_evaluated_feedback(oversized_notes, 0.1),
        Err(kba_cognitive_runtime::NetworkError::InvalidFeedback(_))
    ));
    assert_eq!(network, initial);
}

#[test]
fn feedback_without_an_independent_validation_reference_is_rejected() {
    let mut network = network();
    let feedback = CognitiveFeedback {
        capability_id: "mathematics".into(),
        component_id: "local-calculator".into(),
        outcome: FeedbackOutcome::Success,
        validation_ref: " ".to_owned(),
        notes: None,
    };

    assert!(network.record_evaluated_feedback(feedback, 0.1).is_err());
}

#[test]
fn processing_profiles_set_only_the_logical_cpu_budget() {
    let snapshot = snapshot();
    let light = ResourceBudget::from_profile(&snapshot, ProcessingProfile::Light).unwrap();
    let ultra = ResourceBudget::from_profile(&snapshot, ProcessingProfile::Ultra).unwrap();

    assert_eq!(light.max.cpu_millis, 2_640);
    assert_eq!(ultra.max.cpu_millis, 7_600);
    assert_eq!(light.max.vram_bytes, snapshot.available.vram_bytes);
    assert_eq!(light.max.ram_bytes, snapshot.available.ram_bytes);
}

#[test]
fn unsupported_contract_schema_is_rejected_before_planning() {
    let mut invalid = request();
    invalid.schema_version += 1;
    assert!(invalid.validate().is_err());
}

#[test]
fn sequential_plan_reserves_peak_resources_instead_of_summing_components() {
    use kba_cognitive_runtime::CognitiveCapability;

    let mut network = AdaptiveCognitiveNetwork::default();
    network.add_capability(capability()).unwrap();
    network
        .add_capability(CognitiveCapability {
            id: "programming".into(),
            name: "Programação".to_owned(),
            domain: "software".to_owned(),
            intent_tags: BTreeSet::from(["programming".to_owned()]),
            context_tags: BTreeSet::new(),
            enabled: true,
        })
        .unwrap();

    let mut calculator = component(
        "local-calculator",
        NeuralComponentKind::DeterministicTool,
        ResourceVector {
            cpu_millis: 300,
            ram_bytes: 1_000_000_000,
            ..ResourceVector::default()
        },
        0.95,
    );
    calculator.supported_capabilities = BTreeSet::from(["mathematics".into()]);
    network.add_component(calculator).unwrap();

    let mut programmer = component(
        "local-programmer",
        NeuralComponentKind::NeuralSpecialist,
        ResourceVector {
            cpu_millis: 300,
            ram_bytes: 2_000_000_000,
            ..ResourceVector::default()
        },
        0.9,
    );
    programmer.supported_capabilities = BTreeSet::from(["programming".into()]);
    network.add_component(programmer).unwrap();

    let snapshot = ResourceSnapshot {
        total: ResourceVector {
            cpu_millis: 1000,
            ram_bytes: 4_000_000_000,
            ..ResourceVector::default()
        },
        available: ResourceVector {
            cpu_millis: 1000,
            ram_bytes: 4_000_000_000,
            ..ResourceVector::default()
        },
        available_targets: vec![ExecutionTarget::Cpu],
    };
    let budget = ResourceBudget::new(
        ResourceVector {
            cpu_millis: 400,
            ram_bytes: 3_000_000_000,
            ..ResourceVector::default()
        },
        &snapshot,
    )
    .unwrap();
    let mut registry = ExecutorRegistry::default();
    registry.register(ComponentId::from("local-calculator"), MockExecutor);
    registry.register(ComponentId::from("local-programmer"), MockExecutor);
    let runtime = CognitiveRuntime::new(network, snapshot, budget, registry).unwrap();
    let mut request = request();
    request.required_capabilities.push("programming".into());
    request.intent = "calculation and programming".to_owned();

    let plan = runtime.plan(&request).unwrap();

    assert_eq!(plan.selections.len(), 2);
    assert_eq!(plan.reserved_resources.cpu_millis, 300);
    assert_eq!(plan.reserved_resources.ram_bytes, 2_000_000_000);
}

#[test]
fn feedback_history_is_bounded_to_recent_4096_evaluations() {
    let mut network = network();
    for index in 0..4097 {
        network
            .record_evaluated_feedback(
                CognitiveFeedback {
                    capability_id: "mathematics".into(),
                    component_id: "local-calculator".into(),
                    outcome: FeedbackOutcome::Success,
                    validation_ref: format!("validation-{index}"),
                    notes: Some("resultado determinístico reproduzido".to_owned()),
                },
                0.05,
            )
            .unwrap();
    }

    assert_eq!(network.feedback_history().len(), 4096);
    assert_eq!(
        network.feedback_history().first().unwrap().validation_ref,
        "validation-1"
    );
    assert_eq!(
        network.feedback_history().last().unwrap().validation_ref,
        "validation-4096"
    );
}

#[test]
fn network_version_overflow_is_rejected_without_mutating_state() {
    let mut value = serde_json::to_value(network()).unwrap();
    value["version"] = json!(u64::MAX);
    let mut network: AdaptiveCognitiveNetwork = serde_json::from_value(value).unwrap();
    let before = network.clone();

    let mut new_capability = capability();
    new_capability.id = "new-capability".into();
    let result = network.add_capability(new_capability);

    assert!(matches!(
        result,
        Err(kba_cognitive_runtime::NetworkError::VersionOverflow)
    ));
    assert_eq!(network, before);
}

#[test]
fn feedback_counter_overflow_is_rejected_without_mutating_state() {
    let mut value = serde_json::to_value(network()).unwrap();
    value["connections"][0]["observations"] = json!(u64::MAX);
    value["connections"][0]["successes"] = json!(u64::MAX);
    let mut network: AdaptiveCognitiveNetwork = serde_json::from_value(value).unwrap();
    let before = network.clone();
    let feedback = CognitiveFeedback {
        capability_id: "mathematics".into(),
        component_id: "local-calculator".into(),
        outcome: FeedbackOutcome::Success,
        validation_ref: "overflow-validation".to_owned(),
        notes: None,
    };

    let result = network.record_evaluated_feedback(feedback, 0.1);

    assert!(matches!(
        result,
        Err(kba_cognitive_runtime::NetworkError::CounterOverflow)
    ));
    assert_eq!(network, before);
}

#[test]
fn carrying_learning_rejects_version_overflow() {
    let mut value = serde_json::to_value(network()).unwrap();
    value["version"] = json!(u64::MAX);
    let previous: AdaptiveCognitiveNetwork = serde_json::from_value(value).unwrap();
    let mut replacement = AdaptiveCognitiveNetwork::default();

    let result = replacement.carry_learning_from(&previous);

    assert!(matches!(
        result,
        Err(kba_cognitive_runtime::NetworkError::VersionOverflow)
    ));
    assert!(replacement.capabilities().is_empty());
    assert_eq!(replacement.version(), 0);
}
