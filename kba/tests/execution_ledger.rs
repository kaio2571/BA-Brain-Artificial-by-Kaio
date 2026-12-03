// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use kba_cognitive_runtime::{
    AdaptiveCognitiveNetwork, CognitiveCapability, CognitiveConnection, CognitiveRequest,
    CognitiveRuntime, ComponentExecutor, ComponentId, ConnectionKind, DomainSnapshotInput,
    ExecutionControl, ExecutionIntent, ExecutionLedger, ExecutionReceipt, ExecutionTarget,
    ExecutorRegistry, JournalEventInput, JournalEventKind, LedgerStatus, NetworkNode,
    NeuralComponent, NeuralComponentKind, ReceiptOutcome, ResourceBudget, ResourceSnapshot,
    ResourceVector, CONTRACT_SCHEMA_VERSION,
};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let path = std::env::temp_dir().join(format!(
            "kba-execution-ledger-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test directory");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))
                .expect("restrict test directory permissions");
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

fn sample_intent(operation_id: &str) -> ExecutionIntent {
    ExecutionIntent {
        operation_id: operation_id.to_owned(),
        operation_kind: "cognitive_execution".to_owned(),
        target_id: Some("kba-runtime".to_owned()),
        metadata: BTreeMap::from([
            ("capability_count".to_owned(), "1".to_owned()),
            ("selected_component_count".to_owned(), "1".to_owned()),
        ]),
    }
}

fn sample_domain_snapshot(snapshot_id: &str) -> DomainSnapshotInput {
    DomainSnapshotInput {
        snapshot_id: snapshot_id.to_owned(),
        organism_id: "ba-organism-001".to_owned(),
        domain: "developmental".to_owned(),
        artifact_kind: "connectome".to_owned(),
        schema_version: 1,
        source_revision: "connectome-v1".to_owned(),
        parent_snapshot_id: None,
        payload: br#"{"revision":1,"nodes":[1,2],"synapses":[[1,2]]}"#.to_vec(),
    }
}

fn snapshot_commit_event(snapshot_id: &str) -> JournalEventInput {
    JournalEventInput {
        subject_id: snapshot_id.to_owned(),
        correlation_id: Some(snapshot_id.to_owned()),
        kind: JournalEventKind::DomainSnapshotCommitted,
        details: BTreeMap::from([
            (
                "record_type".to_owned(),
                "developmental_snapshot_committed".to_owned(),
            ),
            ("snapshot_id".to_owned(), snapshot_id.to_owned()),
        ]),
    }
}

fn sample_receipt() -> ExecutionReceipt {
    ExecutionReceipt {
        outcome: ReceiptOutcome::Succeeded,
        result_code: "execution_completed".to_owned(),
        selected_count: 1,
        succeeded_count: 1,
        failed_count: 0,
        duration_ms: 4,
        metadata: BTreeMap::from([("event_count".to_owned(), "1".to_owned())]),
    }
}

#[test]
fn ledger_lock_rejects_a_second_live_owner() {
    let directory = TestDirectory::new();
    let database = directory.database();
    let ledger = ExecutionLedger::open(&database).unwrap();
    assert!(ExecutionLedger::open(&database).is_err());
    drop(ledger);
    assert!(ExecutionLedger::open(&database).is_ok());
}

#[test]
fn ledger_state_machine_is_durable_idempotent_and_integrity_checked() {
    let directory = TestDirectory::new();
    let database = directory.database();
    let mut ledger = ExecutionLedger::open(&database).unwrap();

    let prepared = ledger.prepare(&sample_intent("op-001")).unwrap();
    assert_eq!(prepared.status, LedgerStatus::Prepared);
    let retried = ledger.prepare(&sample_intent("op-001")).unwrap();
    assert_eq!(retried.status, LedgerStatus::Prepared);

    let started = ledger.start("op-001").unwrap();
    assert_eq!(started.status, LedgerStatus::Executing);
    let completed = ledger.complete("op-001", &sample_receipt()).unwrap();
    assert_eq!(completed.status, LedgerStatus::Succeeded);

    // A lost acknowledgement can be retried without duplicating the receipt event.
    let retried_receipt = ledger.complete("op-001", &sample_receipt()).unwrap();
    assert_eq!(retried_receipt.status, LedgerStatus::Succeeded);
    assert_eq!(
        ledger
            .list_events()
            .unwrap()
            .iter()
            .filter(|event| event.payload.event_type == "execution_completed")
            .count(),
        1
    );

    ledger.verify_integrity().unwrap();
    drop(ledger);

    let reopened = ExecutionLedger::open(&database).unwrap();
    let operation = reopened.get_operation("op-001").unwrap().unwrap();
    assert_eq!(operation.status, LedgerStatus::Succeeded);
    assert_eq!(operation.receipt, Some(sample_receipt()));
    reopened.verify_integrity().unwrap();
}

#[test]
fn ledger_rejects_conflicting_operation_ids_and_sensitive_metadata() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    ledger.prepare(&sample_intent("op-002")).unwrap();

    let mut conflict = sample_intent("op-002");
    conflict.operation_kind = "different_operation".to_owned();
    assert!(ledger.prepare(&conflict).is_err());

    let mut sensitive = sample_intent("op-003");
    sensitive
        .metadata
        .insert("prompt".to_owned(), "private-user-content".to_owned());
    assert!(ledger.prepare(&sensitive).is_err());

    let mut free_text = sample_intent("op-004");
    free_text.metadata.insert(
        "component_label".to_owned(),
        "a phrase with spaces".to_owned(),
    );
    assert!(ledger.prepare(&free_text).is_err());
}

#[test]
fn ledger_rejects_receipts_with_inconsistent_outcome_counts() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    ledger
        .prepare(&sample_intent("op-invalid-receipt"))
        .unwrap();
    ledger.start("op-invalid-receipt").unwrap();

    let mut invalid = sample_receipt();
    invalid.succeeded_count = 0;
    assert!(ledger.complete("op-invalid-receipt", &invalid).is_err());

    let operation = ledger.get_operation("op-invalid-receipt").unwrap().unwrap();
    assert_eq!(operation.status, LedgerStatus::Executing);
    assert!(operation.receipt.is_none());
}

#[test]
fn ledger_event_rows_reject_update_and_delete() {
    let directory = TestDirectory::new();
    let database = directory.database();
    let mut ledger = ExecutionLedger::open(&database).unwrap();
    ledger
        .prepare(&sample_intent("op-immutable-events"))
        .unwrap();

    let external_connection = rusqlite::Connection::open(&database).unwrap();
    assert!(external_connection
        .execute(
            "UPDATE execution_ledger_events SET event_json='{}' WHERE sequence=1",
            [],
        )
        .is_err());
    assert!(external_connection
        .execute("DELETE FROM execution_ledger_events WHERE sequence=1", [],)
        .is_err());

    ledger.verify_integrity().unwrap();
}

#[test]
fn ledger_requires_authoritative_reconciliation_after_uncertain_execution() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    ledger.prepare(&sample_intent("op-005")).unwrap();
    ledger.start("op-005").unwrap();

    let uncertain = ledger
        .mark_reconciliation_required("op-005", "adapter_outcome_unknown")
        .unwrap();
    assert_eq!(uncertain.status, LedgerStatus::ReconciliationRequired);
    assert!(ledger.start("op-005").is_err());

    let resolved = ledger
        .resolve_reconciliation("op-005", &sample_receipt(), "host-audit-001")
        .unwrap();
    assert_eq!(resolved.status, LedgerStatus::Succeeded);
    ledger.verify_integrity().unwrap();
}

#[test]
fn crash_child_process_helper() {
    let Ok(database) = std::env::var("KBA_LEDGER_CRASH_DB") else {
        return;
    };
    let ready_file = std::env::var("KBA_LEDGER_CRASH_READY").unwrap();
    let mut ledger = ExecutionLedger::open(database).unwrap();
    ledger
        .prepare(&sample_intent("crash-operation-001"))
        .unwrap();
    ledger.start("crash-operation-001").unwrap();

    // The marker is written only after both SQLite commits. The parent then
    // forcibly terminates this helper to simulate an abrupt host-process death.
    fs::write(ready_file, b"ready").unwrap();
    std::thread::park();
}

#[test]
fn restart_marks_interrupted_execution_uncertain_without_replaying_it() {
    let directory = TestDirectory::new();
    let database = directory.database();
    let ready_file = directory.0.join("child-ready");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("crash_child_process_helper")
        .arg("--nocapture")
        .env("KBA_LEDGER_CRASH_DB", &database)
        .env("KBA_LEDGER_CRASH_READY", &ready_file)
        .spawn()
        .unwrap();

    let mut child_running = true;
    let mut ready = false;
    for _ in 0..500 {
        if ready_file.exists() {
            ready = true;
            break;
        }
        if child.try_wait().unwrap().is_some() {
            child_running = false;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if !ready {
        if child_running {
            let _ = child.kill();
            let _ = child.wait();
        }
        panic!("subprocess did not commit intent/start within the bounded wait");
    }

    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert!(
        !status.success(),
        "child helper must be forcibly terminated"
    );

    let mut ledger = ExecutionLedger::open(&database).unwrap();
    assert_eq!(ledger.recover_interrupted().unwrap(), 1);
    let operation = ledger
        .get_operation("crash-operation-001")
        .unwrap()
        .unwrap();
    assert_eq!(operation.status, LedgerStatus::ReconciliationRequired);
    assert_eq!(
        operation.receipt_error_code.as_deref(),
        Some("process_interrupted")
    );
    assert_eq!(ledger.list_recovery_queue().unwrap().len(), 1);
    ledger.verify_integrity().unwrap();
}

fn snapshot() -> ResourceSnapshot {
    ResourceSnapshot {
        total: ResourceVector {
            cpu_millis: 8_000,
            ram_bytes: 16_000_000_000,
            ..ResourceVector::default()
        },
        available: ResourceVector {
            cpu_millis: 8_000,
            ram_bytes: 12_000_000_000,
            ..ResourceVector::default()
        },
        available_targets: vec![ExecutionTarget::Cpu],
    }
}

struct CountingExecutor(Arc<AtomicUsize>);

impl ComponentExecutor for CountingExecutor {
    fn execute(
        &self,
        _request: &CognitiveRequest,
        _component: &NeuralComponent,
    ) -> Result<Value, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(json!({"status": "completed"}))
    }
}

#[test]
fn runtime_commits_intent_before_adapter_and_blocks_duplicate_execution() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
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

    let mut network = AdaptiveCognitiveNetwork::default();
    network
        .add_capability(CognitiveCapability {
            id: "mathematics".into(),
            name: "Mathematics".to_owned(),
            domain: "reasoning".to_owned(),
            intent_tags: BTreeSet::from(["calculation".to_owned()]),
            context_tags: BTreeSet::new(),
            enabled: true,
        })
        .unwrap();
    network
        .add_component(NeuralComponent {
            id: "calculator".into(),
            name: "Calculator".to_owned(),
            kind: NeuralComponentKind::DeterministicTool,
            supported_capabilities: BTreeSet::from(["mathematics".into()]),
            context_tags: BTreeSet::new(),
            execution_target: ExecutionTarget::Cpu,
            estimated_cost: ResourceVector {
                cpu_millis: 100,
                ram_bytes: 1_000_000,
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
            to: NetworkNode::Component("calculator".into()),
            kind: ConnectionKind::Supports,
            weight: 0.9,
            observations: 1,
            successes: 1,
        })
        .unwrap();

    let invocations = Arc::new(AtomicUsize::new(0));
    let mut executors = ExecutorRegistry::default();
    executors.register(
        ComponentId::from("calculator"),
        CountingExecutor(invocations.clone()),
    );
    let runtime = CognitiveRuntime::new(network, snapshot, budget, executors).unwrap();
    let request = CognitiveRequest {
        schema_version: CONTRACT_SCHEMA_VERSION,
        request_id: "runtime-ledger-op-001".to_owned(),
        intent: "calculation".to_owned(),
        context_tags: BTreeSet::new(),
        required_capabilities: vec!["mathematics".into()],
        input: json!({"private_value": "must-not-be-persisted"}),
        max_components: 1,
    };
    let leases = kba_cognitive_runtime::ExecutionLeaseManager::new(
        ResourceVector {
            cpu_millis: 4_000,
            ram_bytes: 4_000_000_000,
            ..ResourceVector::default()
        },
        1,
        0,
    )
    .unwrap();

    let report = runtime
        .execute_with_ledger(
            &request,
            &ExecutionControl::unbounded(),
            &leases,
            &mut ledger,
        )
        .unwrap();
    assert!(report.complete);
    assert_eq!(invocations.load(Ordering::SeqCst), 1);

    let operation = ledger
        .get_operation("runtime-ledger-op-001")
        .unwrap()
        .unwrap();
    assert_eq!(operation.status, LedgerStatus::Succeeded);
    assert_eq!(operation.receipt.unwrap().succeeded_count, 1);

    let duplicate = runtime.execute_with_ledger(
        &request,
        &ExecutionControl::unbounded(),
        &leases,
        &mut ledger,
    );
    assert!(duplicate.is_err());
    assert_eq!(invocations.load(Ordering::SeqCst), 1);

    let serialized = serde_json::to_string(&ledger.list_events().unwrap()).unwrap();
    assert!(!serialized.contains("must-not-be-persisted"));
    ledger.verify_integrity().unwrap();
}

#[test]
fn ledger_recovery_queue_pages_are_bounded_and_use_a_stable_cursor() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();

    ledger.prepare(&sample_intent("page-op-a")).unwrap();
    ledger.prepare(&sample_intent("page-op-b")).unwrap();
    ledger.prepare(&sample_intent("page-op-c")).unwrap();

    let first = ledger.list_recovery_queue_page(None, 1).unwrap();
    assert_eq!(first.operations.len(), 1);
    let cursor = first.next_cursor.expect("more recovery items");

    let second = ledger.list_recovery_queue_page(Some(&cursor), 1).unwrap();
    assert_eq!(second.operations.len(), 1);
    let second_cursor = second.next_cursor.expect("last recovery item remains");

    let third = ledger
        .list_recovery_queue_page(Some(&second_cursor), 1)
        .unwrap();
    assert_eq!(third.operations.len(), 1);
    assert!(third.next_cursor.is_none());

    let ordered_keys = [
        (
            first.operations[0].created_at_unix_ms,
            first.operations[0].intent.operation_id.as_str(),
        ),
        (
            second.operations[0].created_at_unix_ms,
            second.operations[0].intent.operation_id.as_str(),
        ),
        (
            third.operations[0].created_at_unix_ms,
            third.operations[0].intent.operation_id.as_str(),
        ),
    ];
    assert!(ordered_keys[0] < ordered_keys[1]);
    assert!(ordered_keys[1] < ordered_keys[2]);
    let ids = ordered_keys
        .iter()
        .map(|(_, operation_id)| *operation_id)
        .collect::<BTreeSet<_>>();
    assert_eq!(ids, BTreeSet::from(["page-op-a", "page-op-b", "page-op-c"]));
    assert!(ledger.list_recovery_queue_page(None, 0).is_err());
    assert!(ledger
        .list_recovery_queue_page(None, kba_cognitive_runtime::MAX_LEDGER_PAGE_SIZE + 1)
        .is_err());
}

#[test]
fn ledger_event_pages_advance_without_duplicates_and_reject_invalid_cursors() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    ledger.prepare(&sample_intent("event-page-op")).unwrap();
    ledger.start("event-page-op").unwrap();
    ledger.complete("event-page-op", &sample_receipt()).unwrap();

    let first = ledger.list_events_page(0, 2).unwrap();
    assert_eq!(first.events.len(), 2);
    assert_eq!(first.events[0].sequence, 1);
    assert_eq!(first.events[1].sequence, 2);
    let cursor = first.next_after_sequence.expect("third event remains");

    let second = ledger.list_events_page(cursor, 2).unwrap();
    assert_eq!(second.events.len(), 1);
    assert_eq!(second.events[0].sequence, 3);
    assert!(second.next_after_sequence.is_none());

    assert!(ledger.list_events_page(-1, 10).is_err());
    assert!(ledger
        .list_events_page(0, kba_cognitive_runtime::MAX_LEDGER_PAGE_SIZE + 1)
        .is_err());
}

#[cfg(unix)]
#[test]
fn ledger_rejects_shared_parent_without_changing_its_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let directory = TestDirectory::new();
    fs::set_permissions(&directory.0, fs::Permissions::from_mode(0o755)).unwrap();
    let before = fs::metadata(&directory.0).unwrap().permissions().mode() & 0o777;

    let error = ExecutionLedger::open(directory.database())
        .err()
        .expect("shared directory must be rejected");

    let after = fs::metadata(&directory.0).unwrap().permissions().mode() & 0o777;
    assert_eq!(before, 0o755);
    assert_eq!(after, before);
    assert!(error.to_string().contains("permissões Unix 0700"));
}

#[cfg(unix)]
#[test]
fn ledger_creates_a_missing_final_directory_with_private_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let root = TestDirectory::new();
    let private_directory = root.0.join("new-private-ledger");
    let database = private_directory.join("execution-ledger.sqlite3");

    let ledger = ExecutionLedger::open(database).unwrap();
    let mode = fs::metadata(&private_directory)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;

    assert_eq!(mode, 0o700);
    ledger.verify_integrity().unwrap();
}

#[cfg(unix)]
#[test]
fn ledger_rejects_symlink_database_without_mutating_target_file() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    let directory = TestDirectory::new();
    let target = directory.0.join("existing-target.sqlite3");
    let database = directory.0.join("ledger-link.sqlite3");
    fs::write(&target, b"existing user file").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
    symlink(&target, &database).unwrap();

    let original_contents = fs::read(&target).unwrap();
    let original_mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;

    let error = ExecutionLedger::open(&database)
        .err()
        .expect("symlink database path must be rejected");

    assert!(error.to_string().contains("sem symlink"));
    assert_eq!(fs::read(&target).unwrap(), original_contents);
    assert_eq!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        original_mode
    );
}

#[test]
fn developmental_snapshot_and_journal_batch_commit_atomically_and_reopen() {
    let directory = TestDirectory::new();
    let database = directory.database();
    let mut ledger = ExecutionLedger::open(&database).unwrap();
    let input = sample_domain_snapshot("snapshot-001");
    let event = snapshot_commit_event("snapshot-001");

    let receipt = ledger
        .store_domain_snapshot_with_journal_events(input.clone(), vec![event.clone()])
        .unwrap();
    assert!(!receipt.already_present);
    assert_eq!(
        receipt.journal_first_sequence,
        receipt.journal_last_sequence
    );

    let stored = ledger.get_domain_snapshot("snapshot-001").unwrap().unwrap();
    assert_eq!(stored.payload, input.payload);
    assert_eq!(stored.payload_sha256, receipt.payload_sha256);
    assert_eq!(stored.snapshot_hash, receipt.snapshot_hash);

    let journal_before_retry = ledger.list_journal_events_page(0, 100).unwrap();
    assert_eq!(journal_before_retry.events.len(), 1);
    assert_eq!(
        journal_before_retry.events[0].payload.kind,
        JournalEventKind::DomainSnapshotCommitted
    );

    let retried = ledger
        .store_domain_snapshot_with_journal_events(input, vec![event])
        .unwrap();
    assert!(retried.already_present);
    assert_eq!(retried.snapshot_hash, receipt.snapshot_hash);
    assert_eq!(
        ledger
            .list_journal_events_page(0, 100)
            .unwrap()
            .events
            .len(),
        1
    );
    ledger.verify_integrity().unwrap();
    drop(ledger);

    let reopened = ExecutionLedger::open(&database).unwrap();
    let recovered = reopened
        .get_domain_snapshot("snapshot-001")
        .unwrap()
        .unwrap();
    assert_eq!(recovered.snapshot_hash, receipt.snapshot_hash);
    reopened.verify_integrity().unwrap();
}

#[test]
fn developmental_snapshot_rejects_conflicts_and_cross_organism_parents() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let input = sample_domain_snapshot("snapshot-parent");
    ledger
        .store_domain_snapshot_with_journal_events(
            input,
            vec![snapshot_commit_event("snapshot-parent")],
        )
        .unwrap();

    let mut conflict = sample_domain_snapshot("snapshot-parent");
    conflict.payload = b"different immutable state".to_vec();
    assert!(ledger
        .store_domain_snapshot_with_journal_events(
            conflict,
            vec![snapshot_commit_event("snapshot-parent")],
        )
        .is_err());

    let mut missing_parent = sample_domain_snapshot("snapshot-missing-parent");
    missing_parent.parent_snapshot_id = Some("snapshot-does-not-exist".to_owned());
    assert!(ledger
        .store_domain_snapshot_with_journal_events(
            missing_parent,
            vec![snapshot_commit_event("snapshot-missing-parent")],
        )
        .is_err());

    let mut child = sample_domain_snapshot("snapshot-child");
    child.parent_snapshot_id = Some("snapshot-parent".to_owned());
    child.organism_id = "another-organism".to_owned();
    assert!(ledger
        .store_domain_snapshot_with_journal_events(
            child,
            vec![snapshot_commit_event("snapshot-child")],
        )
        .is_err());
    assert_eq!(
        ledger
            .list_journal_events_page(0, 100)
            .unwrap()
            .events
            .len(),
        1
    );
    ledger.verify_integrity().unwrap();
}

#[test]
fn developmental_snapshot_journal_failure_rolls_back_both_domains() {
    let directory = TestDirectory::new();
    let database = directory.database();
    let mut ledger = ExecutionLedger::open(&database).unwrap();
    let connection = Connection::open(&database).unwrap();
    connection
        .execute_batch(
            "CREATE TRIGGER reject_developmental_snapshot
             BEFORE INSERT ON developmental_snapshots
             BEGIN
                 SELECT RAISE(ABORT, 'injected snapshot write failure');
             END;",
        )
        .unwrap();

    let result = ledger.store_domain_snapshot_with_journal_events(
        sample_domain_snapshot("snapshot-rollback"),
        vec![snapshot_commit_event("snapshot-rollback")],
    );
    assert!(result.is_err());
    assert!(ledger
        .get_domain_snapshot("snapshot-rollback")
        .unwrap()
        .is_none());
    assert!(ledger
        .list_journal_events_page(0, 100)
        .unwrap()
        .events
        .is_empty());

    connection
        .execute_batch("DROP TRIGGER reject_developmental_snapshot;")
        .unwrap();
    ledger.verify_integrity().unwrap();
}

#[test]
fn developmental_snapshot_requires_journal_correlation_and_detects_payload_tampering() {
    let directory = TestDirectory::new();
    let database = directory.database();
    let mut ledger = ExecutionLedger::open(&database).unwrap();
    let mut event = snapshot_commit_event("snapshot-tamper");
    event.correlation_id = Some("different-snapshot".to_owned());
    assert!(ledger
        .store_domain_snapshot_with_journal_events(
            sample_domain_snapshot("snapshot-tamper"),
            vec![event],
        )
        .is_err());
    assert!(ledger.list_journal_events_page(0, 100).unwrap().events.is_empty());

    ledger
        .store_domain_snapshot_with_journal_events(
            sample_domain_snapshot("snapshot-tamper"),
            vec![snapshot_commit_event("snapshot-tamper")],
        )
        .unwrap();
    let connection = Connection::open(&database).unwrap();
    connection
        .execute_batch(
            "DROP TRIGGER developmental_snapshots_no_update;
             UPDATE developmental_snapshots
             SET payload = X'00'
             WHERE snapshot_id = 'snapshot-tamper';",
        )
        .unwrap();
    assert!(ledger.verify_integrity().is_err());
}

#[test]
fn developmental_snapshot_schema_migrates_existing_v2_database() {
    let directory = TestDirectory::new();
    let database = directory.database();
    let connection = Connection::open(&database).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE execution_operations (
                operation_id TEXT PRIMARY KEY,
                intent_json TEXT NOT NULL,
                intent_sha256 TEXT NOT NULL,
                status TEXT NOT NULL,
                created_at_unix_ms INTEGER NOT NULL,
                started_at_unix_ms INTEGER,
                finished_at_unix_ms INTEGER,
                receipt_json TEXT,
                receipt_sha256 TEXT,
                receipt_error_code TEXT
             );
             CREATE TABLE execution_ledger_events (
                sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                operation_id TEXT NOT NULL,
                event_json TEXT NOT NULL,
                previous_hash TEXT NOT NULL,
                event_hash TEXT NOT NULL
             );
             CREATE TABLE decision_journal_events (
                sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                event_json TEXT NOT NULL,
                previous_hash TEXT NOT NULL,
                event_hash TEXT NOT NULL
             );
             PRAGMA user_version=2;",
        )
        .unwrap();
    drop(connection);

    let ledger = ExecutionLedger::open(&database).unwrap();
    let version: i64 = Connection::open(&database)
        .unwrap()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 3);
    ledger.verify_integrity().unwrap();
}

#[test]
fn developmental_snapshot_rows_are_append_only() {
    let directory = TestDirectory::new();
    let database = directory.database();
    let mut ledger = ExecutionLedger::open(&database).unwrap();
    ledger
        .store_domain_snapshot_with_journal_events(
            sample_domain_snapshot("snapshot-immutable"),
            vec![snapshot_commit_event("snapshot-immutable")],
        )
        .unwrap();

    let connection = Connection::open(&database).unwrap();
    assert!(connection
        .execute(
            "UPDATE developmental_snapshots SET domain='mutated' WHERE snapshot_id=?1",
            ["snapshot-immutable"],
        )
        .is_err());
    assert!(connection
        .execute(
            "DELETE FROM developmental_snapshots WHERE snapshot_id=?1",
            ["snapshot-immutable"],
        )
        .is_err());
    ledger.verify_integrity().unwrap();
}

#[test]
fn developmental_snapshot_page_and_payload_limits_are_bounded() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    assert!(ledger.list_domain_snapshots_page(0, 0).is_err());
    assert!(ledger.list_domain_snapshots_page(0, 5).is_err());

    let mut oversized = sample_domain_snapshot("snapshot-oversized");
    oversized.payload = vec![0_u8; kba_cognitive_runtime::MAX_DOMAIN_SNAPSHOT_BYTES + 1];
    assert!(ledger
        .store_domain_snapshot_with_journal_events(
            oversized,
            vec![snapshot_commit_event("snapshot-oversized")],
        )
        .is_err());
    assert!(ledger.list_journal_events_page(0, 100).unwrap().events.is_empty());
}

