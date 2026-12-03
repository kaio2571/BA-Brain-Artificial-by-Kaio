// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use kba_cognitive_runtime::{
    ActionEvidence, ActionProposal, ActionRisk, AdaptiveCognitiveNetwork, CognitiveCapability,
    CognitiveConnection, CognitiveRequest, CognitiveRuntime, ComponentExecutor, ComponentId,
    ConnectionKind, DecisionJournal, DurableLeaseState, EvidenceAuthority, EvidenceFreshness,
    EvidenceVerificationError, ExecutionControl, ExecutionLeaseManager, ExecutionLedger,
    ExecutionStatus, ExecutionTarget, ExecutorRegistry, GovernedExecutionContext, Guardian,
    GuardianPolicy, GuardianReason, HumanApprovalAuthority, HumanApprovalReceipt,
    HumanApprovalVerificationError, JournalEventInput, JournalEventKind, LeaseLifecycleJournal,
    LedgerStatus, NetworkNode, NeuralComponent, NeuralComponentKind, ResourceBudget,
    ResourceSnapshot, ResourceVector, RuntimeError, VerifiedEvidence, VerifiedHumanApproval,
    CONTRACT_SCHEMA_VERSION,
};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kba-governed-middleware-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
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

struct CountingExecutor {
    calls: Arc<AtomicUsize>,
    delay: Duration,
}

impl ComponentExecutor for CountingExecutor {
    fn execute(
        &self,
        _request: &CognitiveRequest,
        _component: &NeuralComponent,
    ) -> Result<Value, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(json!({"result": "ok"}))
    }

    fn execute_controlled(
        &self,
        _request: &CognitiveRequest,
        _component: &NeuralComponent,
        control: &ExecutionControl,
    ) -> Result<Value, String> {
        control.check().map_err(|error| error.to_string())?;
        self.calls.fetch_add(1, Ordering::SeqCst);
        if !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
        control.check().map_err(|error| error.to_string())?;
        Ok(json!({"result": "ok"}))
    }
}

fn runtime() -> (CognitiveRuntime, ResourceBudget, Arc<AtomicUsize>) {
    runtime_with_delay(Duration::ZERO)
}

fn runtime_with_delay(delay: Duration) -> (CognitiveRuntime, ResourceBudget, Arc<AtomicUsize>) {
    let available = ResourceVector {
        cpu_millis: 8_000,
        ram_bytes: 12_000_000_000,
        gpu_millis: 0,
        vram_bytes: 0,
        npu_units: 0,
    };
    let snapshot = ResourceSnapshot {
        total: ResourceVector {
            cpu_millis: 8_000,
            ram_bytes: 16_000_000_000,
            ..ResourceVector::default()
        },
        available,
        available_targets: vec![ExecutionTarget::Cpu],
    };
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
            id: "reasoning".into(),
            name: "Reasoning".to_owned(),
            domain: "reasoning".to_owned(),
            intent_tags: BTreeSet::from(["calculation".to_owned()]),
            context_tags: BTreeSet::new(),
            enabled: true,
        })
        .unwrap();
    network
        .add_component(NeuralComponent {
            id: "deterministic-tool".into(),
            name: "Deterministic tool".to_owned(),
            kind: NeuralComponentKind::DeterministicTool,
            supported_capabilities: BTreeSet::from(["reasoning".into()]),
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
            from: NetworkNode::Capability("reasoning".into()),
            to: NetworkNode::Component("deterministic-tool".into()),
            kind: ConnectionKind::Supports,
            weight: 0.9,
            observations: 1,
            successes: 1,
        })
        .unwrap();

    let calls = Arc::new(AtomicUsize::new(0));
    let mut executors = ExecutorRegistry::default();
    executors.register(
        ComponentId::from("deterministic-tool"),
        CountingExecutor {
            calls: calls.clone(),
            delay,
        },
    );
    (
        CognitiveRuntime::new(network, snapshot, budget, executors).unwrap(),
        ResourceBudget::new(
            ResourceVector {
                cpu_millis: 4_000,
                ram_bytes: 4_000_000_000,
                ..ResourceVector::default()
            },
            &ResourceSnapshot {
                total: ResourceVector {
                    cpu_millis: 8_000,
                    ram_bytes: 16_000_000_000,
                    ..ResourceVector::default()
                },
                available,
                available_targets: vec![ExecutionTarget::Cpu],
            },
        )
        .unwrap(),
        calls,
    )
}

fn request(id: &str) -> CognitiveRequest {
    CognitiveRequest {
        schema_version: CONTRACT_SCHEMA_VERSION,
        request_id: id.to_owned(),
        intent: "calculation".to_owned(),
        context_tags: BTreeSet::new(),
        required_capabilities: vec!["reasoning".into()],
        input: json!({"value": 7, "private_data": "never persist"}),
        max_components: 1,
    }
}

fn proposal(id: &str, risk: ActionRisk) -> ActionProposal {
    ActionProposal {
        action_id: id.to_owned(),
        action_kind: "cognitive_execution".to_owned(),
        target_id: Some("kba-runtime".to_owned()),
        risk,
        resources: ResourceVector {
            cpu_millis: 500,
            ram_bytes: 1_000_000,
            ..ResourceVector::default()
        },
        requested_duration_ms: 5_000,
        evidence: ActionEvidence {
            freshness: EvidenceFreshness::Fresh,
            verifier_ref: Some("verifier-run-001".to_owned()),
            snapshot_ref: Some("snapshot-001".to_owned()),
        },
    }
}

#[derive(Debug)]
struct TestEvidenceAuthority;

impl EvidenceAuthority for TestEvidenceAuthority {
    fn verify(
        &self,
        proposal: &ActionProposal,
    ) -> Result<VerifiedEvidence, EvidenceVerificationError> {
        if proposal.evidence.freshness != EvidenceFreshness::Fresh {
            return Err(EvidenceVerificationError::Malformed);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| EvidenceVerificationError::Unavailable)?
            .as_millis() as i64;
        Ok(VerifiedEvidence {
            evidence_id: proposal
                .evidence
                .verifier_ref
                .clone()
                .ok_or(EvidenceVerificationError::Malformed)?,
            issuer_id: "test-evidence-authority".to_owned(),
            subject_id: proposal.action_id.clone(),
            action_kind: proposal.action_kind.clone(),
            target_id: proposal.target_id.clone(),
            snapshot_ref: proposal
                .evidence
                .snapshot_ref
                .clone()
                .ok_or(EvidenceVerificationError::Malformed)?,
            issued_at_unix_ms: now.saturating_sub(1),
            expires_at_unix_ms: now.saturating_add(60_000),
        })
    }
}

fn guardian(budget: ResourceBudget) -> Guardian {
    let mut policy = GuardianPolicy::conservative(budget.max, 30_000);
    policy
        .component_risk_floors
        .insert("deterministic-tool".to_owned(), ActionRisk::Reversible);
    Guardian::with_evidence_authority(policy, Arc::new(TestEvidenceAuthority)).unwrap()
}

#[test]
fn governed_runtime_denies_irreversible_action_before_adapter_invocation() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    let (runtime, budget, calls) = runtime();
    let leases = ExecutionLeaseManager::new(budget.max, 1, 0).unwrap();
    let control = ExecutionControl::unbounded();
    let guardian = guardian(budget);

    let result = runtime.execute_governed_with_ledger(
        &request("deny-operation-001"),
        &proposal("deny-operation-001", ActionRisk::Irreversible),
        GovernedExecutionContext {
            guardian: &guardian,
            control: &control,
            leases: &leases,
            ledger: &mut ledger,
            journal: &journal,
            lease_ttl: Duration::from_secs(2),
        },
    );

    assert!(matches!(
        result,
        Err(RuntimeError::GovernanceDenied(
            GuardianReason::IrreversibleActionDenied
        ))
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(ledger
        .get_operation("deny-operation-001")
        .unwrap()
        .is_none());

    let events = journal.list_page(&ledger, 0, 10).unwrap().events;
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].payload.kind, JournalEventKind::ActionProposed);
    assert_eq!(events[1].payload.kind, JournalEventKind::ActionDenied);
    ledger.verify_integrity().unwrap();
}

#[test]
fn governed_runtime_journals_decision_and_executes_only_after_permit() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    let (runtime, budget, calls) = runtime();
    let leases = ExecutionLeaseManager::new(budget.max, 1, 0).unwrap();
    let control = ExecutionControl::unbounded();
    let guardian = guardian(budget);

    let report = runtime
        .execute_governed_with_ledger(
            &request("permit-operation-001"),
            &proposal("permit-operation-001", ActionRisk::Reversible),
            GovernedExecutionContext {
                guardian: &guardian,
                control: &control,
                leases: &leases,
                ledger: &mut ledger,
                journal: &journal,
                lease_ttl: Duration::from_secs(2),
            },
        )
        .unwrap();

    assert!(report.complete);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        ledger
            .get_operation("permit-operation-001")
            .unwrap()
            .unwrap()
            .status,
        LedgerStatus::Succeeded
    );

    let events = journal.list_page(&ledger, 0, 10).unwrap().events;
    assert_eq!(events.len(), 5);
    assert_eq!(events[0].payload.kind, JournalEventKind::ActionProposed);
    assert_eq!(events[1].payload.kind, JournalEventKind::ActionPermitted);
    assert_eq!(events[2].payload.kind, JournalEventKind::LeaseGranted);
    assert_eq!(events[3].payload.kind, JournalEventKind::LeaseReleased);
    assert_eq!(events[4].payload.kind, JournalEventKind::ExecutionObserved);

    let recovered = LeaseLifecycleJournal
        .recover_after_restart(&ledger)
        .unwrap();
    assert_eq!(recovered.interrupted_count, 0);
    assert_eq!(recovered.records.len(), 1);
    assert_eq!(recovered.records[0].state, DurableLeaseState::Released);
    assert_eq!(
        recovered.records[0].correlation_id.as_deref(),
        Some("permit-operation-001")
    );

    let ledger_events = serde_json::to_string(&ledger.list_events().unwrap()).unwrap();
    let journal_events = serde_json::to_string(&events).unwrap();
    assert!(!ledger_events.contains("never persist"));
    assert!(!journal_events.contains("never persist"));
    ledger.verify_integrity().unwrap();
}

#[test]
fn governed_runtime_fails_closed_when_durable_lease_grant_cannot_be_recorded() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let external = Connection::open(directory.database()).unwrap();
    external
        .execute_batch(
            "CREATE TRIGGER reject_durable_lease_grant
             BEFORE INSERT ON decision_journal_events
             WHEN instr(NEW.event_json, 'lease_record_schema') > 0
             BEGIN
                 SELECT RAISE(ABORT, 'injected durable lease grant failure');
             END;",
        )
        .unwrap();

    let journal = DecisionJournal;
    let (runtime, budget, calls) = runtime();
    let leases = ExecutionLeaseManager::new(budget.max, 1, 0).unwrap();
    let control = ExecutionControl::unbounded();
    let guardian = guardian(budget);

    let result = runtime.execute_governed_with_ledger(
        &request("durable-lease-denied-operation-001"),
        &proposal("durable-lease-denied-operation-001", ActionRisk::Reversible),
        GovernedExecutionContext {
            guardian: &guardian,
            control: &control,
            leases: &leases,
            ledger: &mut ledger,
            journal: &journal,
            lease_ttl: Duration::from_secs(2),
        },
    );

    match result {
        Err(RuntimeError::GovernanceJournal(error)) => {
            assert!(error.contains("injected durable lease grant failure"));
        }
        other => panic!("expected fail-closed durable lease error, got {other:?}"),
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(leases.snapshot().unwrap().active, 0);
    assert_eq!(
        ledger
            .get_operation("durable-lease-denied-operation-001")
            .unwrap()
            .unwrap()
            .status,
        LedgerStatus::Executing
    );

    external
        .execute_batch("DROP TRIGGER reject_durable_lease_grant;")
        .unwrap();
    assert_eq!(ledger.recover_interrupted().unwrap(), 1);
    assert_eq!(
        ledger
            .get_operation("durable-lease-denied-operation-001")
            .unwrap()
            .unwrap()
            .status,
        LedgerStatus::ReconciliationRequired
    );
    ledger.verify_integrity().unwrap();
}

#[derive(Debug)]
struct TestHumanApprovalAuthority;

impl HumanApprovalAuthority for TestHumanApprovalAuthority {
    fn verify(
        &self,
        approval: &HumanApprovalReceipt,
        proposal: &ActionProposal,
        policy: &GuardianPolicy,
    ) -> Result<VerifiedHumanApproval, HumanApprovalVerificationError> {
        if approval.action_id != proposal.action_id
            || approval.action_kind != proposal.action_kind
            || approval.target_id != proposal.target_id
            || approval.snapshot_ref
                != proposal
                    .evidence
                    .snapshot_ref
                    .as_deref()
                    .unwrap_or_default()
            || approval.policy_id != policy.policy_id
            || approval.policy_version != policy.version
        {
            return Err(HumanApprovalVerificationError::ScopeMismatch);
        }
        Ok(VerifiedHumanApproval {
            approval_id: approval.approval_id.clone(),
            approver_id: approval.approver_id.clone(),
            action_id: approval.action_id.clone(),
            action_kind: approval.action_kind.clone(),
            target_id: approval.target_id.clone(),
            snapshot_ref: approval.snapshot_ref.clone(),
            policy_id: approval.policy_id.clone(),
            policy_version: approval.policy_version,
            issued_at_unix_ms: approval.issued_at_unix_ms,
            expires_at_unix_ms: approval.expires_at_unix_ms,
        })
    }
}

#[test]
fn selected_component_risk_overrides_caller_observational_claim() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    let (runtime, budget, calls) = runtime();
    let leases = ExecutionLeaseManager::new(budget.max, 1, 0).unwrap();
    let control = ExecutionControl::unbounded();
    let mut policy = GuardianPolicy::conservative(budget.max, 30_000);
    policy
        .component_risk_floors
        .insert("deterministic-tool".to_owned(), ActionRisk::Privileged);
    let guardian =
        Guardian::with_evidence_authority(policy, Arc::new(TestEvidenceAuthority)).unwrap();

    let result = runtime.execute_governed_with_ledger(
        &request("risk-floor-operation-001"),
        &proposal("risk-floor-operation-001", ActionRisk::Observational),
        GovernedExecutionContext {
            guardian: &guardian,
            control: &control,
            leases: &leases,
            ledger: &mut ledger,
            journal: &journal,
            lease_ttl: Duration::from_secs(2),
        },
    );

    assert!(matches!(
        result,
        Err(RuntimeError::HumanApprovalRequired(_))
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let events = journal.list_page(&ledger, 0, 10).unwrap().events;
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[0]
            .payload
            .details
            .get("effective_risk")
            .map(String::as_str),
        Some("privileged")
    );
}

#[test]
fn privileged_runtime_executes_only_with_scoped_human_approval() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    let (runtime, budget, calls) = runtime();
    let leases = ExecutionLeaseManager::new(budget.max, 1, 0).unwrap();
    let control = ExecutionControl::unbounded();
    let guardian = guardian(budget);
    let action = proposal("approved-operation-001", ActionRisk::Privileged);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let approval = HumanApprovalReceipt {
        approval_id: "approval-001".to_owned(),
        approver_id: "operator-001".to_owned(),
        action_id: action.action_id.clone(),
        action_kind: action.action_kind.clone(),
        target_id: action.target_id.clone(),
        snapshot_ref: action.evidence.snapshot_ref.clone().unwrap(),
        policy_id: guardian.policy().policy_id.clone(),
        policy_version: guardian.policy().version,
        issued_at_unix_ms: now.saturating_sub(1),
        expires_at_unix_ms: now.saturating_add(60_000),
    };

    let report = runtime
        .execute_governed_with_approval(
            &request("approved-operation-001"),
            &action,
            Some(&approval),
            Some(&TestHumanApprovalAuthority),
            GovernedExecutionContext {
                guardian: &guardian,
                control: &control,
                leases: &leases,
                ledger: &mut ledger,
                journal: &journal,
                lease_ttl: Duration::from_secs(2),
            },
        )
        .unwrap();

    assert!(report.complete);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let events = journal.list_page(&ledger, 0, 20).unwrap().events;
    assert!(events
        .iter()
        .any(|event| event.payload.kind == JournalEventKind::HumanApprovalVerified));
    assert_eq!(
        ledger
            .get_operation(&action.action_id)
            .unwrap()
            .unwrap()
            .status,
        LedgerStatus::Succeeded
    );
}

#[test]
fn governed_runtime_preserves_report_when_final_journal_append_fails() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let external = Connection::open(directory.database()).unwrap();
    external
        .execute_batch(
            "CREATE TRIGGER reject_execution_observed
         BEFORE INSERT ON decision_journal_events
         WHEN instr(NEW.event_json, 'execution_observed') > 0
         BEGIN SELECT RAISE(ABORT, 'injected final journal failure'); END;",
        )
        .unwrap();

    let journal = DecisionJournal;
    let (runtime, budget, calls) = runtime();
    let leases = ExecutionLeaseManager::new(budget.max, 1, 0).unwrap();
    let control = ExecutionControl::unbounded();
    let guardian = guardian(budget);
    let result = runtime.execute_governed_with_ledger(
        &request("journal-failure-operation-001"),
        &proposal("journal-failure-operation-001", ActionRisk::Reversible),
        GovernedExecutionContext {
            guardian: &guardian,
            control: &control,
            leases: &leases,
            ledger: &mut ledger,
            journal: &journal,
            lease_ttl: Duration::from_secs(2),
        },
    );

    match result {
        Err(RuntimeError::GovernanceJournalAfterExecution {
            report,
            journal_error,
        }) => {
            assert!(report.complete);
            assert!(journal_error.contains("injected final journal failure"));
            assert_eq!(report.events.len(), 1);
        }
        other => panic!("expected recoverable post-execution journal error, got {other:?}"),
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        ledger
            .get_operation("journal-failure-operation-001")
            .unwrap()
            .unwrap()
            .status,
        LedgerStatus::Succeeded
    );
    assert!(ledger.verify_integrity().is_ok());
}

#[test]
fn journal_batch_is_atomic_when_a_later_event_is_invalid() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    let batch = vec![
        JournalEventInput {
            subject_id: "valid-subject".to_owned(),
            correlation_id: None,
            kind: JournalEventKind::ActionProposed,
            details: BTreeMap::new(),
        },
        JournalEventInput {
            subject_id: "invalid subject".to_owned(),
            correlation_id: None,
            kind: JournalEventKind::ActionDenied,
            details: BTreeMap::new(),
        },
    ];
    assert!(journal.append_batch(&mut ledger, batch).is_err());
    assert!(journal.list_page(&ledger, 0, 10).unwrap().events.is_empty());

    let valid = journal
        .append_batch(
            &mut ledger,
            vec![
                JournalEventInput {
                    subject_id: "batch-one".to_owned(),
                    correlation_id: None,
                    kind: JournalEventKind::ActionProposed,
                    details: BTreeMap::new(),
                },
                JournalEventInput {
                    subject_id: "batch-one".to_owned(),
                    correlation_id: None,
                    kind: JournalEventKind::ActionDenied,
                    details: BTreeMap::new(),
                },
            ],
        )
        .unwrap();
    assert_eq!(valid.len(), 2);
    assert_eq!(valid[1].sequence, valid[0].sequence + 1);
    ledger.verify_integrity().unwrap();
}

#[test]
fn governed_runtime_observes_lease_deadline_in_cooperative_executor() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    let (runtime, budget, calls) = runtime_with_delay(Duration::from_millis(200));
    let leases = ExecutionLeaseManager::new(budget.max, 1, 0).unwrap();
    let control = ExecutionControl::unbounded();
    let guardian = guardian(budget);

    let report = runtime
        .execute_governed_with_ledger(
            &request("lease-timeout-operation-001"),
            &proposal("lease-timeout-operation-001", ActionRisk::Reversible),
            GovernedExecutionContext {
                guardian: &guardian,
                control: &control,
                leases: &leases,
                ledger: &mut ledger,
                journal: &journal,
                lease_ttl: Duration::from_millis(100),
            },
        )
        .unwrap();

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(!report.complete);
    assert_eq!(report.events[0].status, ExecutionStatus::TimedOut);
    assert_eq!(
        ledger
            .get_operation("lease-timeout-operation-001")
            .unwrap()
            .unwrap()
            .status,
        LedgerStatus::Failed
    );
    assert!(control.check().is_ok());
    ledger.verify_integrity().unwrap();
}

#[test]
fn decision_journal_is_append_only_persistent_and_keyset_paginated() {
    let directory = TestDirectory::new();
    let database = directory.database();
    let journal = DecisionJournal;
    let mut ledger = ExecutionLedger::open(&database).unwrap();

    for index in 0..105 {
        journal
            .append(
                &mut ledger,
                JournalEventInput {
                    subject_id: format!("action-{index:03}"),
                    correlation_id: Some("journal-operation-001".to_owned()),
                    kind: JournalEventKind::ActionProposed,
                    details: BTreeMap::from([("policy_version".to_owned(), "1".to_owned())]),
                },
            )
            .unwrap();
    }

    let first = journal.list_page(&ledger, 0, 100).unwrap();
    assert_eq!(first.events.len(), 100);
    let cursor = first.next_after_sequence.unwrap();
    let second = journal.list_page(&ledger, cursor, 100).unwrap();
    assert_eq!(second.events.len(), 5);
    assert!(second.next_after_sequence.is_none());
    assert_eq!(first.events[0].sequence, 1);
    assert_eq!(second.events[4].sequence, 105);
    assert!(journal.list_page(&ledger, -1, 10).is_err());
    assert!(journal.list_page(&ledger, 0, 0).is_err());

    let external = Connection::open(&database).unwrap();
    assert!(external
        .execute(
            "UPDATE decision_journal_events SET event_json='{}' WHERE sequence=1",
            [],
        )
        .is_err());
    assert!(external
        .execute("DELETE FROM decision_journal_events WHERE sequence=1", [])
        .is_err());

    ledger.verify_integrity().unwrap();
    drop(ledger);

    let reopened = ExecutionLedger::open(&database).unwrap();
    let persisted = journal.list_page(&reopened, 100, 10).unwrap();
    assert_eq!(persisted.events.len(), 5);
    assert_eq!(persisted.events[0].sequence, 101);
    reopened.verify_integrity().unwrap();
}

#[test]
fn ledger_v1_database_migrates_to_v3_without_losing_execution_rows() {
    let directory = TestDirectory::new();
    let database = directory.database();
    {
        let connection = Connection::open(&database).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE execution_operations (
                    operation_id TEXT PRIMARY KEY,
                    intent_json TEXT NOT NULL,
                    intent_sha256 TEXT NOT NULL,
                    status TEXT NOT NULL CHECK (
                        status IN ('prepared','executing','succeeded','partial','failed','reconciliation_required')
                    ),
                    created_at_unix_ms INTEGER NOT NULL,
                    started_at_unix_ms INTEGER,
                    finished_at_unix_ms INTEGER,
                    receipt_json TEXT,
                    receipt_sha256 TEXT,
                    receipt_error_code TEXT
                );
                CREATE INDEX idx_execution_operations_status
                    ON execution_operations(status, created_at_unix_ms);
                CREATE TABLE execution_ledger_events (
                    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                    operation_id TEXT NOT NULL REFERENCES execution_operations(operation_id),
                    event_json TEXT NOT NULL,
                    previous_hash TEXT NOT NULL,
                    event_hash TEXT NOT NULL
                );
                CREATE INDEX idx_execution_ledger_events_operation
                    ON execution_ledger_events(operation_id, sequence);
                CREATE TRIGGER execution_ledger_events_no_update
                    BEFORE UPDATE ON execution_ledger_events
                    BEGIN SELECT RAISE(ABORT, 'immutable'); END;
                CREATE TRIGGER execution_ledger_events_no_delete
                    BEFORE DELETE ON execution_ledger_events
                    BEGIN SELECT RAISE(ABORT, 'immutable'); END;
                INSERT INTO execution_operations(
                    operation_id, intent_json, intent_sha256, status, created_at_unix_ms
                ) VALUES (
                    'legacy-operation-001',
                    '{\"operation_id\":\"legacy-operation-001\",\"operation_kind\":\"cognitive_execution\",\"target_id\":\"kba-runtime\",\"metadata\":{}}',
                    'legacy-fixture-digest',
                    'prepared',
                    1
                );
                PRAGMA user_version=1;",
            )
            .unwrap();
    }

    let ledger = ExecutionLedger::open(&database).unwrap();
    let journal = DecisionJournal;
    let version: i64 = Connection::open(&database)
        .unwrap()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 3);

    // Migration retains the existing operation row. Its intentionally synthetic digest
    // is detected as corrupt on read; the schema migration itself must not delete it.
    let row_count: i64 = Connection::open(&database)
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM execution_operations WHERE operation_id='legacy-operation-001'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(row_count, 1);
    assert!(journal.list_page(&ledger, 0, 10).unwrap().events.is_empty());
    drop(ledger);
}
