// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use kba_cognitive_runtime::{
    AdaptiveCognitiveNetwork, CognitiveCapability, CognitiveConnection, ComponentId,
    ConnectionKind, DecisionJournal, ExecutionIntent, ExecutionLedger, ExecutionTarget, HostState,
    JournalEventKind, LeaseLifecycleJournal, NetworkNode, NeuralComponent, NeuralComponentKind,
    ResourceBudget, ResourceSnapshot, ResourceVector,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn create_private_test_directory(path: &std::path::Path) {
    fs::create_dir_all(path).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
}

fn state() -> HostState {
    let mut network = AdaptiveCognitiveNetwork::default();
    network
        .add_capability(CognitiveCapability {
            id: "mathematics".into(),
            name: "Matemática".to_owned(),
            domain: "reasoning".to_owned(),
            intent_tags: BTreeSet::from(["calculation".to_owned()]),
            context_tags: BTreeSet::new(),
            enabled: true,
        })
        .unwrap();
    network
        .add_component(NeuralComponent {
            id: "local-calculator".into(),
            name: "Calculadora local".to_owned(),
            kind: NeuralComponentKind::DeterministicTool,
            supported_capabilities: BTreeSet::from(["mathematics".into()]),
            context_tags: BTreeSet::new(),
            execution_target: ExecutionTarget::Cpu,
            estimated_cost: ResourceVector {
                cpu_millis: 100,
                ram_bytes: 1024,
                ..ResourceVector::default()
            },
            resource_estimate_available: true,
            baseline_quality: 0.9,
            enabled: true,
            metadata: BTreeMap::new(),
        })
        .unwrap();
    network
        .add_connection(CognitiveConnection {
            from: NetworkNode::Capability("mathematics".into()),
            to: NetworkNode::Component("local-calculator".into()),
            kind: ConnectionKind::Supports,
            weight: 0.8,
            observations: 4,
            successes: 4,
        })
        .unwrap();

    let resources = ResourceSnapshot {
        total: ResourceVector {
            cpu_millis: 4000,
            ram_bytes: 8_000_000,
            ..ResourceVector::default()
        },
        available: ResourceVector {
            cpu_millis: 4000,
            ram_bytes: 8_000_000,
            ..ResourceVector::default()
        },
        available_targets: vec![ExecutionTarget::Cpu],
    };
    let budget = ResourceBudget::new(
        ResourceVector {
            cpu_millis: 2000,
            ram_bytes: 4_000_000,
            ..ResourceVector::default()
        },
        &resources,
    )
    .unwrap();
    HostState {
        network,
        resources,
        budget,
        available_executors: BTreeSet::from([ComponentId::from("local-calculator")]),
    }
}

fn send(writer: &mut impl Write, value: serde_json::Value) {
    serde_json::to_writer(&mut *writer, &value).unwrap();
    writeln!(writer).unwrap();
    writer.flush().unwrap();
}

fn read(reader: &mut impl BufRead) -> serde_json::Value {
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

#[test]
fn host_process_handles_health_state_sync_plan_and_shutdown_over_jsonl() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kba-runtime-host"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "health-1",
            "command": {"type": "health"}
        }),
    );
    let health = read(&mut output);
    assert_eq!(health["ok"], true);
    assert_eq!(health["request_id"], "health-1");
    assert_eq!(health["result"]["service"], "kba-cognitive-runtime");
    assert_eq!(health["result"]["protocol_version"], 2);

    let state = serde_json::to_value(state()).unwrap();
    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "state-1",
            "command": {
                "type": "replace_state",
                "payload": {"state": state}
            }
        }),
    );
    let replaced = read(&mut output);
    assert_eq!(replaced["ok"], true);
    assert_eq!(replaced["result"]["capability_count"], 1);
    assert_eq!(replaced["result"]["component_count"], 1);

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "plan-1",
            "command": {
                "type": "plan",
                "payload": {
                    "request": {
                        "schema_version": 1,
                        "request_id": "task-1",
                        "intent": "calculation",
                        "context_tags": [],
                        "required_capabilities": ["mathematics"],
                        "input": {"number": 42},
                        "max_components": 2
                    }
                }
            }
        }),
    );
    let plan = read(&mut output);
    assert_eq!(plan["ok"], true);
    assert_eq!(
        plan["result"]["selections"][0]["component_id"],
        "local-calculator"
    );

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "feedback-1",
            "command": {
                "type": "record_feedback",
                "payload": {
                    "feedback": {
                        "capability_id": "mathematics",
                        "component_id": "local-calculator",
                        "outcome": "success",
                        "validation_ref": "independent-validation-1",
                        "notes": null
                    },
                    "learning_rate": 0.2
                }
            }
        }),
    );
    let feedback = read(&mut output);
    assert_eq!(feedback["ok"], true);
    assert_eq!(feedback["result"]["already_applied"], false);
    assert!(feedback["result"]["updated_weight"].as_f64().unwrap() > 0.8);

    // A transport retry with the same validation reference reconciles without
    // incrementing observations, counters or the network version.
    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "feedback-retry-1",
            "command": {
                "type": "record_feedback",
                "payload": {
                    "feedback": {
                        "capability_id": "mathematics",
                        "component_id": "local-calculator",
                        "outcome": "success",
                        "validation_ref": "independent-validation-1",
                        "notes": null
                    },
                    "learning_rate": 0.9
                }
            }
        }),
    );
    let retried_feedback = read(&mut output);
    assert_eq!(retried_feedback["ok"], true);
    assert_eq!(retried_feedback["result"]["already_applied"], true);
    assert_eq!(retried_feedback["result"]["observations"], 5);

    // Reusing the same identity for a conflicting outcome is rejected.
    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "feedback-conflict-1",
            "command": {
                "type": "record_feedback",
                "payload": {
                    "feedback": {
                        "capability_id": "mathematics",
                        "component_id": "local-calculator",
                        "outcome": "failure",
                        "validation_ref": "independent-validation-1",
                        "notes": null
                    },
                    "learning_rate": 0.2
                }
            }
        }),
    );
    let conflicting_feedback = read(&mut output);
    assert_eq!(conflicting_feedback["ok"], false);
    assert_eq!(conflicting_feedback["error"]["code"], "feedback_rejected");

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "inspect-1",
            "command": {"type": "inspect"}
        }),
    );
    let inspection = read(&mut output);
    assert_eq!(inspection["result"]["feedback_count"], 1);
    assert_eq!(inspection["result"]["network_version"], 4);

    // Uma sincronização normal não pode zerar a prioridade aprendida.
    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "state-2",
            "command": {
                "type": "replace_state",
                "payload": {"state": state}
            }
        }),
    );
    let resynced = read(&mut output);
    assert_eq!(resynced["ok"], true);
    assert_eq!(resynced["result"]["feedback_count"], 1);
    assert_eq!(resynced["result"]["network_version"], 4);

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "plan-2",
            "command": {
                "type": "plan",
                "payload": {
                    "request": {
                        "schema_version": 1,
                        "request_id": "task-2",
                        "intent": "calculation",
                        "context_tags": [],
                        "required_capabilities": ["mathematics"],
                        "input": {"number": 42},
                        "max_components": 2
                    }
                }
            }
        }),
    );
    let plan_after_learning = read(&mut output);
    assert_eq!(plan_after_learning["ok"], true);
    assert!(
        plan_after_learning["result"]["selections"][0]["routing_score"]
            .as_f64()
            .unwrap()
            > plan["result"]["selections"][0]["routing_score"]
                .as_f64()
                .unwrap()
    );

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "shutdown-1",
            "command": {"type": "shutdown"}
        }),
    );
    let shutdown = read(&mut output);
    assert_eq!(shutdown["ok"], true);
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[test]
fn host_rejects_unsupported_protocol_versions() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kba-runtime-host"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());

    send(
        &mut input,
        json!({
            "protocol_version": 99,
            "request_id": "future-1",
            "command": {"type": "health"}
        }),
    );
    let response = read(&mut output);
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "unsupported_protocol");

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "shutdown-2",
            "command": {"type": "shutdown"}
        }),
    );
    let _ = read(&mut output);
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[test]
fn host_restores_persisted_learning_before_fresh_resource_state_and_exports_it() {
    use kba_cognitive_runtime::{CognitiveFeedback, FeedbackOutcome};

    let mut persisted_network = state().network;
    persisted_network
        .record_evaluated_feedback(
            CognitiveFeedback {
                capability_id: "mathematics".into(),
                component_id: "local-calculator".into(),
                outcome: FeedbackOutcome::Success,
                validation_ref: "persisted-validation-1".to_owned(),
                notes: None,
            },
            0.5,
        )
        .unwrap();
    let persisted = serde_json::to_value(persisted_network).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_kba-runtime-host"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "restore-1",
            "command": {
                "type": "restore_learning",
                "payload": {"network": persisted}
            }
        }),
    );
    let restored = read(&mut output);
    assert_eq!(restored["ok"], true);
    assert_eq!(restored["result"]["feedback_count"], 1);

    // O estado operacional novo substitui recursos/executores, mas conserva a
    // prioridade e a avaliação já persistidas no snapshot cognitivo.
    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "replace-1",
            "command": {
                "type": "replace_state",
                "payload": {"state": serde_json::to_value(state()).unwrap()}
            }
        }),
    );
    let replaced = read(&mut output);
    assert_eq!(replaced["ok"], true);
    assert_eq!(replaced["result"]["feedback_count"], 1);

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "export-1",
            "command": {"type": "export_network"}
        }),
    );
    let exported = read(&mut output);
    assert_eq!(exported["ok"], true);
    assert_eq!(
        exported["result"]["network"]["feedback_history"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(
        exported["result"]["network"]["connections"][0]["weight"]
            .as_f64()
            .unwrap()
            > 0.8
    );
    assert_eq!(
        exported["result"]["network"]["connections"][0]["observations"],
        5
    );

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "shutdown-restore",
            "command": {"type": "shutdown"}
        }),
    );
    let _ = read(&mut output);
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[test]
fn host_reports_ledger_not_configured_without_creating_an_implicit_database() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kba-runtime-host"))
        .env_remove("KBA_EXECUTION_LEDGER_PATH")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-unconfigured",
            "command": {"type": "ledger_verify_integrity"}
        }),
    );
    let response = read(&mut output);
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "ledger_not_configured");

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-unconfigured-shutdown",
            "command": {"type": "shutdown"}
        }),
    );
    let _ = read(&mut output);
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[test]
fn host_owns_configured_ledger_recovers_interrupted_work_and_exposes_read_only_pages() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("kba-host-ledger-{}-{nonce}", std::process::id()));
    create_private_test_directory(&directory);
    let database = directory.join("execution-ledger.sqlite3");

    {
        let mut ledger = ExecutionLedger::open(&database).unwrap();
        ledger
            .prepare(&ExecutionIntent {
                operation_id: "host-prepared".to_owned(),
                operation_kind: "host_test".to_owned(),
                target_id: None,
                metadata: BTreeMap::new(),
            })
            .unwrap();
        ledger
            .prepare(&ExecutionIntent {
                operation_id: "host-interrupted".to_owned(),
                operation_kind: "host_test".to_owned(),
                target_id: None,
                metadata: BTreeMap::new(),
            })
            .unwrap();
        ledger.start("host-interrupted").unwrap();
        LeaseLifecycleJournal
            .record_granted(
                &mut ledger,
                "host-lease-interrupted",
                Some("host-interrupted"),
                ResourceVector {
                    cpu_millis: 25,
                    ram_bytes: 4096,
                    ..ResourceVector::default()
                },
                Some(5_000),
            )
            .unwrap();
    }

    let mut child = Command::new(env!("CARGO_BIN_EXE_kba-runtime-host"))
        .env("KBA_EXECUTION_LEDGER_PATH", &database)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-health",
            "command": {"type": "health"}
        }),
    );
    let health = read(&mut output);
    assert_eq!(health["ok"], true);
    assert_eq!(health["result"]["execution_ledger_configured"], true);
    assert_eq!(health["result"]["recovered_interrupted_on_startup"], 1);
    assert_eq!(
        health["result"]["recovered_interrupted_leases_on_startup"],
        1
    );
    assert!(health["result"].get("execution_ledger_path").is_none());

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-lease-recovery",
            "command": {"type": "ledger_startup_lease_recovery"}
        }),
    );
    let lease_recovery = read(&mut output);
    assert_eq!(lease_recovery["ok"], true);
    assert_eq!(lease_recovery["result"]["interrupted_count"], 1);
    assert_eq!(
        lease_recovery["result"]["records"][0]["state"],
        "interrupted_after_restart"
    );

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-get",
            "command": {
                "type": "ledger_get_operation",
                "payload": {"operation_id": "host-interrupted"}
            }
        }),
    );
    let operation = read(&mut output);
    assert_eq!(operation["ok"], true);
    assert_eq!(
        operation["result"]["operation"]["status"],
        "reconciliation_required"
    );

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-recovery-page-1",
            "command": {
                "type": "ledger_recovery_queue",
                "payload": {"limit": 1}
            }
        }),
    );
    let first_page = read(&mut output);
    assert_eq!(first_page["ok"], true);
    assert_eq!(
        first_page["result"]["operations"].as_array().unwrap().len(),
        1
    );
    let cursor = first_page["result"]["next_cursor"].clone();
    assert!(cursor.is_object());

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-recovery-page-2",
            "command": {
                "type": "ledger_recovery_queue",
                "payload": {"after": cursor, "limit": 1}
            }
        }),
    );
    let second_page = read(&mut output);
    assert_eq!(second_page["ok"], true);
    assert_eq!(
        second_page["result"]["operations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(second_page["result"]["next_cursor"].is_null());

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-events-page-1",
            "command": {
                "type": "ledger_list_events",
                "payload": {"after_sequence": 0, "limit": 2}
            }
        }),
    );
    let events_page = read(&mut output);
    assert_eq!(events_page["ok"], true);
    assert_eq!(events_page["result"]["events"].as_array().unwrap().len(), 2);
    let next_sequence = events_page["result"]["next_after_sequence"]
        .as_i64()
        .unwrap();

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-events-page-2",
            "command": {
                "type": "ledger_list_events",
                "payload": {"after_sequence": next_sequence, "limit": 2}
            }
        }),
    );
    let remaining_events = read(&mut output);
    assert_eq!(remaining_events["ok"], true);
    assert_eq!(
        remaining_events["result"]["events"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(remaining_events["result"]["next_after_sequence"].is_null());

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-integrity",
            "command": {"type": "ledger_verify_integrity"}
        }),
    );
    let integrity = read(&mut output);
    assert_eq!(integrity["ok"], true);
    assert_eq!(integrity["result"]["integrity"], "verified");

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-invalid-page",
            "command": {
                "type": "ledger_list_events",
                "payload": {"after_sequence": 0, "limit": 101}
            }
        }),
    );
    let invalid_page = read(&mut output);
    assert_eq!(invalid_page["ok"], false);
    assert_eq!(invalid_page["error"]["code"], "ledger_invalid_query");

    send(
        &mut input,
        json!({
            "protocol_version": 2,
            "request_id": "ledger-shutdown",
            "command": {"type": "shutdown"}
        }),
    );
    let _ = read(&mut output);
    drop(input);
    assert!(child.wait().unwrap().success());

    let ledger = ExecutionLedger::open(&database).unwrap();
    assert_eq!(
        ledger
            .get_operation("host-interrupted")
            .unwrap()
            .unwrap()
            .status,
        kba_cognitive_runtime::LedgerStatus::ReconciliationRequired
    );
    let lease_events = DecisionJournal.list_page(&ledger, 0, 100).unwrap();
    assert_eq!(
        lease_events
            .events
            .iter()
            .filter(|event| event.payload.kind == JournalEventKind::LeaseInterrupted)
            .count(),
        1
    );
    ledger.verify_integrity().unwrap();
    drop(ledger);
    let mut second_ledger = ExecutionLedger::open(&database).unwrap();
    let second_reconciliation = LeaseLifecycleJournal
        .reconcile_after_restart(&mut second_ledger)
        .unwrap();
    assert_eq!(second_reconciliation.interrupted_count, 0);
    assert_eq!(
        DecisionJournal
            .list_page(&second_ledger, 0, 100)
            .unwrap()
            .events
            .iter()
            .filter(|event| event.payload.kind == JournalEventKind::LeaseInterrupted)
            .count(),
        1
    );
    second_ledger.verify_integrity().unwrap();
    drop(second_ledger);
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn host_fails_closed_when_another_process_owns_the_configured_ledger() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "kba-host-ledger-lock-{}-{nonce}",
        std::process::id()
    ));
    create_private_test_directory(&directory);
    let database = directory.join("execution-ledger.sqlite3");
    let ledger = ExecutionLedger::open(&database).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_kba-runtime-host"))
        .env("KBA_EXECUTION_LEDGER_PATH", &database)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("ERROR [KBA-RUNTIME-HOST/ledger_startup]"));

    drop(ledger);
    fs::remove_dir_all(&directory).unwrap();
}

#[cfg(unix)]
#[test]
fn host_rejects_shared_ledger_parent_without_changing_its_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "kba-host-ledger-shared-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o755)).unwrap();
    let database = directory.join("execution-ledger.sqlite3");

    let output = Command::new(env!("CARGO_BIN_EXE_kba-runtime-host"))
        .env("KBA_EXECUTION_LEDGER_PATH", &database)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("ERROR [KBA-RUNTIME-HOST/ledger_startup]"));

    let mode = fs::metadata(&directory).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o755);
    fs::remove_dir_all(&directory).unwrap();
}
