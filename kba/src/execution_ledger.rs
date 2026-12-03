// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Durable execution intent and receipt ledger.
//!
//! Operational intents and receipts remain metadata-only and reject prompt,
//! input, output, document, credential and free-form content fields. A separate,
//! bounded archive stores opaque versioned domain snapshots supplied by trusted
//! adapters; the Ledger verifies bytes and hashes but does not interpret payloads.
//! A process restart never replays an interrupted operation: it marks it for reconciliation.

use fs2::FileExt;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA_VERSION: i64 = 3;
pub const MAX_DOMAIN_SNAPSHOT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_DOMAIN_SNAPSHOT_PAGE_SIZE: usize = 4;
const ZERO_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const MAX_METADATA_ENTRIES: usize = 32;
const MAX_JSON_BYTES: usize = 16 * 1024;

type OperationRow = (
    String,
    String,
    i64,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerStatus {
    Prepared,
    Executing,
    Succeeded,
    Partial,
    Failed,
    ReconciliationRequired,
}

impl LedgerStatus {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Prepared => "prepared",
            Self::Executing => "executing",
            Self::Succeeded => "succeeded",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::ReconciliationRequired => "reconciliation_required",
        }
    }

    fn from_str(value: &str) -> Result<Self, ExecutionLedgerError> {
        match value {
            "prepared" => Ok(Self::Prepared),
            "executing" => Ok(Self::Executing),
            "succeeded" => Ok(Self::Succeeded),
            "partial" => Ok(Self::Partial),
            "failed" => Ok(Self::Failed),
            "reconciliation_required" => Ok(Self::ReconciliationRequired),
            other => Err(ExecutionLedgerError::Corrupt(format!(
                "Estado desconhecido no Ledger: {other}"
            ))),
        }
    }

    fn is_terminal(&self) -> bool {
        matches!(self, Self::Succeeded | Self::Partial | Self::Failed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptOutcome {
    Succeeded,
    Partial,
    Failed,
}

impl ReceiptOutcome {
    fn status(&self) -> LedgerStatus {
        match self {
            Self::Succeeded => LedgerStatus::Succeeded,
            Self::Partial => LedgerStatus::Partial,
            Self::Failed => LedgerStatus::Failed,
        }
    }
}

/// A declarative, payload-free description persisted before execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionIntent {
    pub operation_id: String,
    pub operation_kind: String,
    pub target_id: Option<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

/// A compact receipt; raw adapter output and user content are never stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionReceipt {
    pub outcome: ReceiptOutcome,
    pub result_code: String,
    pub selected_count: u64,
    pub succeeded_count: u64,
    pub failed_count: u64,
    pub duration_ms: u64,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerOperation {
    pub intent: ExecutionIntent,
    pub status: LedgerStatus,
    pub created_at_unix_ms: i64,
    pub started_at_unix_ms: Option<i64>,
    pub finished_at_unix_ms: Option<i64>,
    pub receipt: Option<ExecutionReceipt>,
    pub receipt_error_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionLedgerEventPayload {
    pub operation_id: String,
    pub event_type: String,
    pub occurred_at_unix_ms: i64,
    #[serde(default)]
    pub details: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionLedgerEvent {
    pub sequence: i64,
    pub payload: ExecutionLedgerEventPayload,
    pub previous_hash: String,
    pub event_hash: String,
}

pub const MAX_LEDGER_PAGE_SIZE: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryQueueCursor {
    pub created_at_unix_ms: i64,
    pub operation_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryQueuePage {
    pub operations: Vec<LedgerOperation>,
    pub next_cursor: Option<RecoveryQueueCursor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEventsPage {
    pub events: Vec<ExecutionLedgerEvent>,
    pub next_after_sequence: Option<i64>,
}

/// Opaque, versioned state artifact. K.BA validates its envelope and integrity;
/// the BA-K.BA Bridge remains responsible for domain semantics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainSnapshotInput {
    pub snapshot_id: String,
    pub organism_id: String,
    pub domain: String,
    pub artifact_kind: String,
    pub schema_version: u16,
    pub source_revision: String,
    pub parent_snapshot_id: Option<String>,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainSnapshot {
    pub sequence: i64,
    pub snapshot_id: String,
    pub organism_id: String,
    pub domain: String,
    pub artifact_kind: String,
    pub schema_version: u16,
    pub source_revision: String,
    pub parent_snapshot_id: Option<String>,
    pub payload: Vec<u8>,
    pub payload_sha256: String,
    pub created_at_unix_ms: i64,
    pub journal_first_sequence: i64,
    pub journal_last_sequence: i64,
    pub previous_hash: String,
    pub snapshot_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainSnapshotReceipt {
    pub sequence: i64,
    pub snapshot_id: String,
    pub organism_id: String,
    pub domain: String,
    pub schema_version: u16,
    pub payload_sha256: String,
    pub snapshot_hash: String,
    pub journal_first_sequence: i64,
    pub journal_last_sequence: i64,
    pub already_present: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainSnapshotsPage {
    pub snapshots: Vec<DomainSnapshot>,
    pub next_after_sequence: Option<i64>,
}

#[derive(Debug)]
pub enum ExecutionLedgerError {
    Sqlite(String),
    InvalidField(&'static str),
    Serialization(String),
    OperationConflict(String),
    InvalidTransition {
        operation_id: String,
        from: LedgerStatus,
        action: &'static str,
    },
    NotFound(String),
    Corrupt(String),
    SnapshotConflict(String),
    SnapshotParentMissing(String),
    SnapshotParentIdentityMismatch(String),
    SnapshotCorrupt(String),
    ClockUnavailable,
}

impl Display for ExecutionLedgerError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(message) => write!(formatter, "SQLite: {message}"),
            Self::InvalidField(field) => write!(formatter, "Campo inválido no Ledger: {field}"),
            Self::Serialization(message) => write!(formatter, "Serialização: {message}"),
            Self::OperationConflict(id) => {
                write!(formatter, "operation_id já existe com outra intenção: {id}")
            }
            Self::InvalidTransition {
                operation_id,
                from,
                action,
            } => write!(
                formatter,
                "Transição inválida para {operation_id}: {action} a partir de {from:?}"
            ),
            Self::NotFound(id) => write!(formatter, "Operação não encontrada: {id}"),
            Self::Corrupt(message) => {
                write!(formatter, "Integridade do Ledger inválida: {message}")
            }
            Self::SnapshotConflict(id) => {
                write!(formatter, "Snapshot ID já existe com outro conteúdo: {id}")
            }
            Self::SnapshotParentMissing(id) => {
                write!(formatter, "Snapshot pai não encontrado: {id}")
            }
            Self::SnapshotParentIdentityMismatch(id) => {
                write!(formatter, "Snapshot pai pertence a outro organismo: {id}")
            }
            Self::SnapshotCorrupt(message) => {
                write!(formatter, "Integridade do snapshot inválida: {message}")
            }
            Self::ClockUnavailable => write!(formatter, "Relógio do sistema indisponível."),
        }
    }
}

impl std::error::Error for ExecutionLedgerError {}

impl From<rusqlite::Error> for ExecutionLedgerError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error.to_string())
    }
}

pub struct ExecutionLedger {
    connection: Connection,
    path: PathBuf,
    _lock_file: fs::File,
}

impl ExecutionLedger {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ExecutionLedgerError> {
        let path = path.as_ref().to_path_buf();
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        ensure_private_ledger_directory(parent)?;

        let mut lock_name = path.as_os_str().to_os_string();
        lock_name.push(".lock");
        let lock_path = PathBuf::from(lock_name);
        validate_ledger_file_path(&path)?;
        validate_ledger_file_path(&lock_path)?;
        let lock_file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(|error| ExecutionLedgerError::Sqlite(error.to_string()))?;
        lock_file.try_lock_exclusive().map_err(|error| {
            ExecutionLedgerError::Sqlite(format!("Outra instância já possui o Ledger: {error}"))
        })?;
        set_private_file_permissions(&lock_path)?;

        let connection = Connection::open(&path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=FULL;
             PRAGMA foreign_keys=ON;
             PRAGMA secure_delete=ON;",
        )?;

        let mut ledger = Self {
            connection,
            path,
            _lock_file: lock_file,
        };
        ledger.initialize()?;
        set_private_file_permissions(&ledger.path)?;
        Ok(ledger)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn initialize(&mut self) -> Result<(), ExecutionLedgerError> {
        let version: i64 = self
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(ExecutionLedgerError::Corrupt(format!(
                "Banco versão {version}; versão suportada {SCHEMA_VERSION}."
            )));
        }
        if version == SCHEMA_VERSION {
            return self.ensure_event_immutability_triggers();
        }

        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS execution_operations (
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
            CREATE INDEX IF NOT EXISTS idx_execution_operations_status
                ON execution_operations(status, created_at_unix_ms);
            CREATE TABLE IF NOT EXISTS execution_ledger_events (
                sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                operation_id TEXT NOT NULL REFERENCES execution_operations(operation_id),
                event_json TEXT NOT NULL,
                previous_hash TEXT NOT NULL,
                event_hash TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_execution_ledger_events_operation
                ON execution_ledger_events(operation_id, sequence);
            CREATE TABLE IF NOT EXISTS decision_journal_events (
                sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                event_json TEXT NOT NULL,
                previous_hash TEXT NOT NULL,
                event_hash TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS developmental_snapshots (
                sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                snapshot_id TEXT NOT NULL UNIQUE,
                organism_id TEXT NOT NULL,
                domain TEXT NOT NULL,
                artifact_kind TEXT NOT NULL,
                schema_version INTEGER NOT NULL,
                source_revision TEXT NOT NULL,
                parent_snapshot_id TEXT REFERENCES developmental_snapshots(snapshot_id),
                payload BLOB NOT NULL,
                payload_sha256 TEXT NOT NULL,
                created_at_unix_ms INTEGER NOT NULL,
                journal_first_sequence INTEGER NOT NULL,
                journal_last_sequence INTEGER NOT NULL,
                previous_hash TEXT NOT NULL,
                snapshot_hash TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_developmental_snapshots_organism_domain
                ON developmental_snapshots(organism_id, domain, sequence);
            CREATE TRIGGER IF NOT EXISTS execution_ledger_events_no_update
                BEFORE UPDATE ON execution_ledger_events
                BEGIN
                    SELECT RAISE(ABORT, 'execution ledger events are immutable');
                END;
            CREATE TRIGGER IF NOT EXISTS execution_ledger_events_no_delete
                BEFORE DELETE ON execution_ledger_events
                BEGIN
                    SELECT RAISE(ABORT, 'execution ledger events are immutable');
                END;",
        )?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        tx.commit()?;
        self.ensure_event_immutability_triggers()
    }

    fn ensure_event_immutability_triggers(&self) -> Result<(), ExecutionLedgerError> {
        self.connection.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS execution_ledger_events_no_update
                BEFORE UPDATE ON execution_ledger_events
                BEGIN
                    SELECT RAISE(ABORT, 'execution ledger events are immutable');
                END;
            CREATE TRIGGER IF NOT EXISTS execution_ledger_events_no_delete
                BEFORE DELETE ON execution_ledger_events
                BEGIN
                    SELECT RAISE(ABORT, 'execution ledger events are immutable');
                END;
            CREATE TRIGGER IF NOT EXISTS decision_journal_events_no_update
                BEFORE UPDATE ON decision_journal_events
                BEGIN
                    SELECT RAISE(ABORT, 'decision journal events are immutable');
                END;
            CREATE TRIGGER IF NOT EXISTS decision_journal_events_no_delete
                BEFORE DELETE ON decision_journal_events
                BEGIN
                    SELECT RAISE(ABORT, 'decision journal events are immutable');
                END;
            CREATE TRIGGER IF NOT EXISTS developmental_snapshots_no_update
                BEFORE UPDATE ON developmental_snapshots
                BEGIN
                    SELECT RAISE(ABORT, 'developmental snapshots are immutable');
                END;
            CREATE TRIGGER IF NOT EXISTS developmental_snapshots_no_delete
                BEFORE DELETE ON developmental_snapshots
                BEGIN
                    SELECT RAISE(ABORT, 'developmental snapshots are immutable');
                END;",
        )?;
        Ok(())
    }

    /// Persist intent before any external side effect. Repeating the exact same
    /// intent is idempotent; reusing its ID for different metadata is rejected.
    pub fn prepare(
        &mut self,
        intent: &ExecutionIntent,
    ) -> Result<LedgerOperation, ExecutionLedgerError> {
        let intent_json = canonical_intent(intent)?;
        let digest = sha256(&intent_json);
        let now = now_ms()?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let existing: Option<(String, String)> = tx
            .query_row(
                "SELECT intent_sha256, intent_json FROM execution_operations WHERE operation_id=?1",
                params![intent.operation_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        if let Some((existing_digest, existing_json)) = existing {
            if existing_digest != digest || existing_json != intent_json {
                return Err(ExecutionLedgerError::OperationConflict(
                    intent.operation_id.clone(),
                ));
            }
            tx.commit()?;
            return self
                .get_operation(&intent.operation_id)?
                .ok_or_else(|| ExecutionLedgerError::NotFound(intent.operation_id.clone()));
        }

        tx.execute(
            "INSERT INTO execution_operations(
                operation_id, intent_json, intent_sha256, status, created_at_unix_ms
             ) VALUES (?1, ?2, ?3, 'prepared', ?4)",
            params![intent.operation_id, intent_json, digest, now],
        )?;
        append_event(
            &tx,
            &intent.operation_id,
            "intent_prepared",
            BTreeMap::new(),
            now,
        )?;
        tx.commit()?;
        set_private_file_permissions(&self.path)?;
        self.get_operation(&intent.operation_id)?
            .ok_or_else(|| ExecutionLedgerError::NotFound(intent.operation_id.clone()))
    }

    /// Mark the operation as executing before the caller invokes an adapter.
    pub fn start(&mut self, operation_id: &str) -> Result<LedgerOperation, ExecutionLedgerError> {
        let now = now_ms()?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let status = read_status(&tx, operation_id)?;
        match status {
            LedgerStatus::Executing => {
                tx.commit()?;
                return self
                    .get_operation(operation_id)?
                    .ok_or_else(|| ExecutionLedgerError::NotFound(operation_id.to_owned()));
            }
            LedgerStatus::Prepared => {}
            other => {
                return Err(ExecutionLedgerError::InvalidTransition {
                    operation_id: operation_id.to_owned(),
                    from: other,
                    action: "start",
                });
            }
        }
        tx.execute(
            "UPDATE execution_operations
             SET status='executing', started_at_unix_ms=?2
             WHERE operation_id=?1 AND status='prepared'",
            params![operation_id, now],
        )?;
        append_event(&tx, operation_id, "execution_started", BTreeMap::new(), now)?;
        tx.commit()?;
        self.get_operation(operation_id)?
            .ok_or_else(|| ExecutionLedgerError::NotFound(operation_id.to_owned()))
    }

    /// Persist a compact receipt after the execution result is known.
    pub fn complete(
        &mut self,
        operation_id: &str,
        receipt: &ExecutionReceipt,
    ) -> Result<LedgerOperation, ExecutionLedgerError> {
        let receipt_json = canonical_receipt(receipt)?;
        let digest = sha256(&receipt_json);
        let now = now_ms()?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let status = read_status(&tx, operation_id)?;

        if status.is_terminal() {
            let existing: Option<String> = tx
                .query_row(
                    "SELECT receipt_json FROM execution_operations WHERE operation_id=?1",
                    params![operation_id],
                    |row| row.get(0),
                )
                .optional()?;
            if existing.as_deref() == Some(receipt_json.as_str()) {
                tx.commit()?;
                return self
                    .get_operation(operation_id)?
                    .ok_or_else(|| ExecutionLedgerError::NotFound(operation_id.to_owned()));
            }
            return Err(ExecutionLedgerError::InvalidTransition {
                operation_id: operation_id.to_owned(),
                from: status,
                action: "complete",
            });
        }
        if status != LedgerStatus::Executing {
            return Err(ExecutionLedgerError::InvalidTransition {
                operation_id: operation_id.to_owned(),
                from: status,
                action: "complete",
            });
        }

        let next_status = receipt.outcome.status();
        tx.execute(
            "UPDATE execution_operations
             SET status=?2, finished_at_unix_ms=?3, receipt_json=?4,
                 receipt_sha256=?5, receipt_error_code=NULL
             WHERE operation_id=?1",
            params![
                operation_id,
                next_status.as_str(),
                now,
                receipt_json,
                digest
            ],
        )?;
        let mut details = BTreeMap::new();
        details.insert("receipt_sha256".to_owned(), digest);
        details.insert("outcome".to_owned(), next_status.as_str().to_owned());
        append_event(&tx, operation_id, "execution_completed", details, now)?;
        tx.commit()?;
        set_private_file_permissions(&self.path)?;
        self.get_operation(operation_id)?
            .ok_or_else(|| ExecutionLedgerError::NotFound(operation_id.to_owned()))
    }

    /// Record uncertainty when the caller cannot prove whether an external effect
    /// happened. Never convert this state into an automatic retry.
    pub fn mark_reconciliation_required(
        &mut self,
        operation_id: &str,
        reason_code: &str,
    ) -> Result<LedgerOperation, ExecutionLedgerError> {
        validate_identifier(reason_code, "reason_code", 64)?;
        let now = now_ms()?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let status = read_status(&tx, operation_id)?;
        if status != LedgerStatus::Executing {
            return Err(ExecutionLedgerError::InvalidTransition {
                operation_id: operation_id.to_owned(),
                from: status,
                action: "mark_reconciliation_required",
            });
        }
        tx.execute(
            "UPDATE execution_operations
             SET status='reconciliation_required', receipt_error_code=?2
             WHERE operation_id=?1",
            params![operation_id, reason_code],
        )?;
        let mut details = BTreeMap::new();
        details.insert("reason_code".to_owned(), reason_code.to_owned());
        append_event(&tx, operation_id, "execution_interrupted", details, now)?;
        tx.commit()?;
        self.get_operation(operation_id)?
            .ok_or_else(|| ExecutionLedgerError::NotFound(operation_id.to_owned()))
    }

    /// The ledger holds an exclusive OS lock for its lifetime, so a second
    /// runtime cannot call recovery while another ledger owner is active.
    /// Executing operations become uncertain; they are never replayed here.
    pub fn recover_interrupted(&mut self) -> Result<usize, ExecutionLedgerError> {
        let now = now_ms()?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let operation_ids = {
            let mut statement = tx.prepare(
                "SELECT operation_id FROM execution_operations WHERE status='executing'
                 ORDER BY created_at_unix_ms, operation_id",
            )?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        for operation_id in &operation_ids {
            tx.execute(
                "UPDATE execution_operations
                 SET status='reconciliation_required', receipt_error_code='process_interrupted'
                 WHERE operation_id=?1 AND status='executing'",
                params![operation_id],
            )?;
            let mut details = BTreeMap::new();
            details.insert("reason_code".to_owned(), "process_interrupted".to_owned());
            append_event(&tx, operation_id, "execution_interrupted", details, now)?;
        }
        tx.commit()?;
        Ok(operation_ids.len())
    }

    /// Resolve an uncertain operation only after an authoritative external check.
    pub fn resolve_reconciliation(
        &mut self,
        operation_id: &str,
        receipt: &ExecutionReceipt,
        evidence_ref: &str,
    ) -> Result<LedgerOperation, ExecutionLedgerError> {
        validate_identifier(evidence_ref, "evidence_ref", 128)?;
        let receipt_json = canonical_receipt(receipt)?;
        let digest = sha256(&receipt_json);
        let now = now_ms()?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let status = read_status(&tx, operation_id)?;
        if status != LedgerStatus::ReconciliationRequired {
            return Err(ExecutionLedgerError::InvalidTransition {
                operation_id: operation_id.to_owned(),
                from: status,
                action: "resolve_reconciliation",
            });
        }
        let next_status = receipt.outcome.status();
        tx.execute(
            "UPDATE execution_operations
             SET status=?2, finished_at_unix_ms=?3, receipt_json=?4,
                 receipt_sha256=?5, receipt_error_code=NULL
             WHERE operation_id=?1",
            params![
                operation_id,
                next_status.as_str(),
                now,
                receipt_json,
                digest
            ],
        )?;
        let mut details = BTreeMap::new();
        details.insert("receipt_sha256".to_owned(), digest);
        details.insert("evidence_ref".to_owned(), evidence_ref.to_owned());
        details.insert("outcome".to_owned(), next_status.as_str().to_owned());
        append_event(&tx, operation_id, "execution_reconciled", details, now)?;
        tx.commit()?;
        self.get_operation(operation_id)?
            .ok_or_else(|| ExecutionLedgerError::NotFound(operation_id.to_owned()))
    }

    /// Atomically persist an opaque developmental snapshot and its Journal events.
    /// Repeating an identical snapshot ID is idempotent and never duplicates events.
    pub fn store_domain_snapshot_with_journal_events(
        &mut self,
        input: DomainSnapshotInput,
        events: Vec<crate::journal::JournalEventInput>,
    ) -> Result<DomainSnapshotReceipt, ExecutionLedgerError> {
        self.store_domain_snapshot_with_journal_events_inner(input, events, || {})
    }

    /// Shared transaction body with a private pre-commit hook for process-crash
    /// testing. Production callers always use the public no-op-hook wrapper.
    fn store_domain_snapshot_with_journal_events_inner<F>(
        &mut self,
        input: DomainSnapshotInput,
        events: Vec<crate::journal::JournalEventInput>,
        before_commit: F,
    ) -> Result<DomainSnapshotReceipt, ExecutionLedgerError>
    where
        F: FnOnce(),
    {
        let payload_sha256 = validate_domain_snapshot_input(&input)?;
        let prepared_events = prepare_journal_events(events)?;
        if prepared_events.iter().any(|(payload, _)| {
            payload.correlation_id.as_deref() != Some(input.snapshot_id.as_str())
        }) || !prepared_events.iter().any(|(payload, _)| {
            payload.kind == crate::journal::JournalEventKind::DomainSnapshotCommitted
                && payload.subject_id == input.snapshot_id
        }) {
            return Err(ExecutionLedgerError::InvalidField(
                "snapshot.journal_correlation",
            ));
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let existing = read_domain_snapshot(&tx, &input.snapshot_id)?;
        if let Some(snapshot) = existing {
            verify_domain_snapshot_payload(&snapshot)?;
            if calculate_domain_snapshot_hash(&snapshot)? != snapshot.snapshot_hash {
                return Err(ExecutionLedgerError::SnapshotCorrupt(format!(
                    "Snapshot hash mismatch for {}.",
                    snapshot.snapshot_id
                )));
            }
            if !snapshot_matches_input(&snapshot, &input, &payload_sha256) {
                return Err(ExecutionLedgerError::SnapshotConflict(
                    input.snapshot_id.clone(),
                ));
            }
            let receipt = snapshot_receipt(&snapshot, true);
            tx.commit()?;
            return Ok(receipt);
        }

        if let Some(parent_id) = &input.parent_snapshot_id {
            let parent = read_domain_snapshot(&tx, parent_id)?
                .ok_or_else(|| ExecutionLedgerError::SnapshotParentMissing(parent_id.clone()))?;
            verify_domain_snapshot_payload(&parent)?;
            if calculate_domain_snapshot_hash(&parent)? != parent.snapshot_hash {
                return Err(ExecutionLedgerError::SnapshotCorrupt(format!(
                    "Parent snapshot hash mismatch for {}.",
                    parent.snapshot_id
                )));
            }
            if parent.organism_id != input.organism_id {
                return Err(ExecutionLedgerError::SnapshotParentIdentityMismatch(
                    parent_id.clone(),
                ));
            }
        }

        let appended = append_journal_events_in_transaction(&tx, prepared_events)?;
        let first_event = appended.first().ok_or_else(|| {
            ExecutionLedgerError::Corrupt("Snapshot commit has no Journal event.".to_owned())
        })?;
        let last_event = appended.last().ok_or_else(|| {
            ExecutionLedgerError::Corrupt("Snapshot commit has no Journal event.".to_owned())
        })?;
        let created_at_unix_ms = now_ms()?;
        let sequence: i64 = tx.query_row(
            "SELECT COALESCE(MAX(sequence), 0) + 1 FROM developmental_snapshots",
            [],
            |row| row.get(0),
        )?;
        let previous_hash: String = tx
            .query_row(
                "SELECT snapshot_hash FROM developmental_snapshots ORDER BY sequence DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_else(|| ZERO_HASH.to_owned());

        let mut snapshot = DomainSnapshot {
            sequence,
            snapshot_id: input.snapshot_id,
            organism_id: input.organism_id,
            domain: input.domain,
            artifact_kind: input.artifact_kind,
            schema_version: input.schema_version,
            source_revision: input.source_revision,
            parent_snapshot_id: input.parent_snapshot_id,
            payload: input.payload,
            payload_sha256,
            created_at_unix_ms,
            journal_first_sequence: first_event.sequence,
            journal_last_sequence: last_event.sequence,
            previous_hash,
            snapshot_hash: String::new(),
        };
        snapshot.snapshot_hash = calculate_domain_snapshot_hash(&snapshot)?;

        tx.execute(
            "INSERT INTO developmental_snapshots(
                sequence, snapshot_id, organism_id, domain, artifact_kind,
                schema_version, source_revision, parent_snapshot_id, payload,
                payload_sha256, created_at_unix_ms, journal_first_sequence,
                journal_last_sequence, previous_hash, snapshot_hash
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15
             )",
            params![
                snapshot.sequence,
                snapshot.snapshot_id,
                snapshot.organism_id,
                snapshot.domain,
                snapshot.artifact_kind,
                i64::from(snapshot.schema_version),
                snapshot.source_revision,
                snapshot.parent_snapshot_id,
                snapshot.payload,
                snapshot.payload_sha256,
                snapshot.created_at_unix_ms,
                snapshot.journal_first_sequence,
                snapshot.journal_last_sequence,
                snapshot.previous_hash,
                snapshot.snapshot_hash,
            ],
        )?;
        // This boundary is deliberately after both Journal and Archive writes
        // and before SQLite COMMIT. The test-only caller aborts the process here
        // to prove that no partial cross-domain state survives recovery.
        before_commit();
        tx.commit()?;
        set_private_file_permissions(&self.path)?;
        Ok(snapshot_receipt(&snapshot, false))
    }

    /// Read one snapshot and verify its payload digest before returning it.
    pub fn get_domain_snapshot(
        &self,
        snapshot_id: &str,
    ) -> Result<Option<DomainSnapshot>, ExecutionLedgerError> {
        validate_identifier(snapshot_id, "snapshot_id", 128)?;
        let snapshot = read_domain_snapshot(&self.connection, snapshot_id)?;
        if let Some(snapshot) = snapshot {
            verify_domain_snapshot_payload(&snapshot)?;
            Ok(Some(snapshot))
        } else {
            Ok(None)
        }
    }

    /// Read a bounded page of snapshots in append order.
    pub fn list_domain_snapshots_page(
        &self,
        after_sequence: i64,
        limit: usize,
    ) -> Result<DomainSnapshotsPage, ExecutionLedgerError> {
        validate_domain_snapshot_page_limit(limit)?;
        if after_sequence < 0 {
            return Err(ExecutionLedgerError::InvalidField(
                "snapshot.after_sequence",
            ));
        }
        let rows = {
            let mut statement = self.connection.prepare(
                "SELECT sequence, snapshot_id, organism_id, domain, artifact_kind,
                        schema_version, source_revision, parent_snapshot_id, payload,
                        payload_sha256, created_at_unix_ms, journal_first_sequence,
                        journal_last_sequence, previous_hash, snapshot_hash
                 FROM developmental_snapshots
                 WHERE sequence > ?1 ORDER BY sequence LIMIT ?2",
            )?;
            let rows = statement.query_map(
                params![after_sequence, (limit + 1) as i64],
                row_to_domain_snapshot,
            )?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let has_more = rows.len() > limit;
        let snapshots = rows.into_iter().take(limit).collect::<Vec<_>>();
        for snapshot in &snapshots {
            verify_domain_snapshot_payload(snapshot)?;
        }
        let next_after_sequence = if has_more {
            snapshots.last().map(|snapshot| snapshot.sequence)
        } else {
            None
        };
        Ok(DomainSnapshotsPage {
            snapshots,
            next_after_sequence,
        })
    }

    pub fn get_operation(
        &self,
        operation_id: &str,
    ) -> Result<Option<LedgerOperation>, ExecutionLedgerError> {
        let row: Option<OperationRow> = self
            .connection
            .query_row(
                "SELECT intent_json, intent_sha256, created_at_unix_ms,
                        started_at_unix_ms, finished_at_unix_ms, status,
                        receipt_json, receipt_sha256
                 FROM execution_operations WHERE operation_id=?1",
                params![operation_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                    ))
                },
            )
            .optional()?;

        let Some((
            intent_json,
            intent_digest,
            created_at,
            started_at,
            finished_at,
            status_value,
            receipt_json,
            receipt_digest,
        )) = row
        else {
            return Ok(None);
        };
        if sha256(&intent_json) != intent_digest {
            return Err(ExecutionLedgerError::Corrupt(format!(
                "Hash da intenção diverge para {operation_id}."
            )));
        }
        let intent: ExecutionIntent = serde_json::from_str(&intent_json)
            .map_err(|error| ExecutionLedgerError::Corrupt(error.to_string()))?;
        let status = LedgerStatus::from_str(
            status_value
                .as_deref()
                .ok_or_else(|| ExecutionLedgerError::Corrupt("Status ausente.".to_owned()))?,
        )?;
        let receipt: Option<ExecutionReceipt> = match (receipt_json, receipt_digest) {
            (Some(json), Some(expected)) => {
                if sha256(&json) != expected {
                    return Err(ExecutionLedgerError::Corrupt(format!(
                        "Hash do recibo diverge para {operation_id}."
                    )));
                }
                Some(
                    serde_json::from_str(&json)
                        .map_err(|error| ExecutionLedgerError::Corrupt(error.to_string()))?,
                )
            }
            (None, None) => None,
            _ => {
                return Err(ExecutionLedgerError::Corrupt(format!(
                    "Recibo incompleto para {operation_id}."
                )));
            }
        };
        let receipt_error_code: Option<String> = self
            .connection
            .query_row(
                "SELECT receipt_error_code FROM execution_operations WHERE operation_id=?1",
                params![operation_id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();

        let has_receipt = receipt.is_some();
        let state_is_consistent = match &status {
            LedgerStatus::Prepared => {
                started_at.is_none()
                    && finished_at.is_none()
                    && !has_receipt
                    && receipt_error_code.is_none()
            }
            LedgerStatus::Executing => {
                started_at.is_some()
                    && finished_at.is_none()
                    && !has_receipt
                    && receipt_error_code.is_none()
            }
            LedgerStatus::ReconciliationRequired => {
                started_at.is_some()
                    && finished_at.is_none()
                    && !has_receipt
                    && receipt_error_code.is_some()
            }
            terminal if terminal.is_terminal() => {
                started_at.is_some()
                    && finished_at.is_some()
                    && receipt_error_code.is_none()
                    && receipt
                        .as_ref()
                        .map(|value| value.outcome.status() == status)
                        .unwrap_or(false)
            }
            _ => false,
        };
        if !state_is_consistent {
            return Err(ExecutionLedgerError::Corrupt(format!(
                "Estado, timestamps e recibo são incompatíveis para {operation_id}."
            )));
        }

        Ok(Some(LedgerOperation {
            intent,
            status,
            created_at_unix_ms: created_at,
            started_at_unix_ms: started_at,
            finished_at_unix_ms: finished_at,
            receipt,
            receipt_error_code,
        }))
    }

    /// Return a bounded page of recoverable operations in stable keyset order.
    pub fn list_recovery_queue_page(
        &self,
        after: Option<&RecoveryQueueCursor>,
        limit: usize,
    ) -> Result<RecoveryQueuePage, ExecutionLedgerError> {
        validate_page_limit(limit)?;
        if let Some(cursor) = after {
            if cursor.created_at_unix_ms < 0 {
                return Err(ExecutionLedgerError::InvalidField("recovery_cursor"));
            }
            validate_identifier(&cursor.operation_id, "recovery_cursor.operation_id", 128)?;
        }

        let rows = {
            let mut statement = self.connection.prepare(
                "SELECT operation_id, created_at_unix_ms
                 FROM execution_operations
                 WHERE status IN ('prepared','reconciliation_required')
                   AND (
                     ?1 IS NULL
                     OR created_at_unix_ms > ?1
                     OR (created_at_unix_ms = ?1 AND operation_id > ?2)
                   )
                 ORDER BY created_at_unix_ms, operation_id
                 LIMIT ?3",
            )?;
            let rows = statement.query_map(
                params![
                    after.map(|cursor| cursor.created_at_unix_ms),
                    after.map(|cursor| cursor.operation_id.as_str()),
                    (limit + 1) as i64
                ],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let has_more = rows.len() > limit;
        let selected = rows.into_iter().take(limit).collect::<Vec<_>>();
        let mut operations = Vec::with_capacity(selected.len());
        for (operation_id, _) in &selected {
            operations.push(
                self.get_operation(operation_id)?
                    .ok_or_else(|| ExecutionLedgerError::NotFound(operation_id.clone()))?,
            );
        }

        let next_cursor = if has_more {
            selected
                .last()
                .map(|(operation_id, created_at_unix_ms)| RecoveryQueueCursor {
                    created_at_unix_ms: *created_at_unix_ms,
                    operation_id: operation_id.clone(),
                })
        } else {
            None
        };

        Ok(RecoveryQueuePage {
            operations,
            next_cursor,
        })
    }

    pub fn list_recovery_queue(&self) -> Result<Vec<LedgerOperation>, ExecutionLedgerError> {
        let ids = {
            let mut statement = self.connection.prepare(
                "SELECT operation_id FROM execution_operations
                 WHERE status IN ('prepared','reconciliation_required')
                 ORDER BY created_at_unix_ms, operation_id",
            )?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        ids.iter()
            .map(|id| {
                self.get_operation(id)?
                    .ok_or_else(|| ExecutionLedgerError::NotFound(id.clone()))
            })
            .collect()
    }

    /// Return a bounded page of append-only events after an exclusive sequence cursor.
    pub fn list_events_page(
        &self,
        after_sequence: i64,
        limit: usize,
    ) -> Result<LedgerEventsPage, ExecutionLedgerError> {
        validate_page_limit(limit)?;
        if after_sequence < 0 {
            return Err(ExecutionLedgerError::InvalidField("events.after_sequence"));
        }

        let rows = {
            let mut statement = self.connection.prepare(
                "SELECT sequence, event_json, previous_hash, event_hash
                 FROM execution_ledger_events
                 WHERE sequence > ?1
                 ORDER BY sequence
                 LIMIT ?2",
            )?;
            let rows = statement.query_map(params![after_sequence, (limit + 1) as i64], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let has_more = rows.len() > limit;
        let mut events = Vec::with_capacity(limit.min(rows.len()));
        for (sequence, event_json, previous_hash, event_hash) in rows.into_iter().take(limit) {
            let payload: ExecutionLedgerEventPayload = serde_json::from_str(&event_json)
                .map_err(|error| ExecutionLedgerError::Corrupt(error.to_string()))?;
            events.push(ExecutionLedgerEvent {
                sequence,
                payload,
                previous_hash,
                event_hash,
            });
        }
        let next_after_sequence = if has_more {
            events.last().map(|event| event.sequence)
        } else {
            None
        };

        Ok(LedgerEventsPage {
            events,
            next_after_sequence,
        })
    }

    pub fn list_events(&self) -> Result<Vec<ExecutionLedgerEvent>, ExecutionLedgerError> {
        let raw_events = {
            let mut statement = self.connection.prepare(
                "SELECT sequence, event_json, previous_hash, event_hash
                 FROM execution_ledger_events ORDER BY sequence",
            )?;
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let mut events = Vec::with_capacity(raw_events.len());
        for (sequence, json, previous_hash, event_hash) in raw_events {
            let payload: ExecutionLedgerEventPayload = serde_json::from_str(&json)
                .map_err(|error| ExecutionLedgerError::Corrupt(error.to_string()))?;
            events.push(ExecutionLedgerEvent {
                sequence,
                payload,
                previous_hash,
                event_hash,
            });
        }
        Ok(events)
    }

    pub(crate) fn append_journal_event(
        &mut self,
        input: crate::journal::JournalEventInput,
    ) -> Result<crate::journal::JournalEvent, ExecutionLedgerError> {
        let mut appended = self.append_journal_events_batch(vec![input])?;
        appended.pop().ok_or(ExecutionLedgerError::Corrupt(
            "Journal append returned no event.".to_owned(),
        ))
    }

    pub(crate) fn append_journal_events_batch(
        &mut self,
        inputs: Vec<crate::journal::JournalEventInput>,
    ) -> Result<Vec<crate::journal::JournalEvent>, ExecutionLedgerError> {
        let prepared = prepare_journal_events(inputs)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let appended = append_journal_events_in_transaction(&tx, prepared)?;
        tx.commit()?;
        Ok(appended)
    }

    pub(crate) fn list_journal_events_page(
        &self,
        after_sequence: i64,
        limit: usize,
    ) -> Result<crate::journal::JournalEventsPage, ExecutionLedgerError> {
        validate_page_limit(limit)?;
        if after_sequence < 0 {
            return Err(ExecutionLedgerError::InvalidField("journal.after_sequence"));
        }

        let rows = {
            let mut statement = self.connection.prepare(
                "SELECT sequence, event_json, previous_hash, event_hash
                 FROM decision_journal_events
                 WHERE sequence > ?1
                 ORDER BY sequence
                 LIMIT ?2",
            )?;
            let rows = statement.query_map(params![after_sequence, (limit + 1) as i64], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let has_more = rows.len() > limit;
        let mut events = Vec::with_capacity(limit.min(rows.len()));
        for (sequence, event_json, previous_hash, event_hash) in rows.into_iter().take(limit) {
            let payload: crate::journal::JournalEventPayload = serde_json::from_str(&event_json)
                .map_err(|error| ExecutionLedgerError::Corrupt(error.to_string()))?;
            events.push(crate::journal::JournalEvent {
                sequence,
                payload,
                previous_hash,
                event_hash,
            });
        }
        let next_after_sequence = if has_more {
            events.last().map(|event| event.sequence)
        } else {
            None
        };

        Ok(crate::journal::JournalEventsPage {
            events,
            next_after_sequence,
        })
    }

    /// Check SQLite structure, intent/receipt digests and both append-only event hash chains.
    pub fn verify_integrity(&self) -> Result<(), ExecutionLedgerError> {
        let quick_check: String =
            self.connection
                .pragma_query_value(None, "quick_check", |row| row.get(0))?;
        if quick_check != "ok" {
            return Err(ExecutionLedgerError::Corrupt(quick_check));
        }

        let ids = {
            let mut statement = self
                .connection
                .prepare("SELECT operation_id FROM execution_operations ORDER BY operation_id")?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        for id in ids {
            if self.get_operation(&id)?.is_none() {
                return Err(ExecutionLedgerError::Corrupt(format!(
                    "Operação sem leitura: {id}"
                )));
            }
        }

        let mut previous = ZERO_HASH.to_owned();
        for event in self.list_events()? {
            if event.previous_hash != previous {
                return Err(ExecutionLedgerError::Corrupt(format!(
                    "Encadeamento de eventos interrompido na sequência {}.",
                    event.sequence
                )));
            }
            let event_json = serde_json::to_string(&event.payload)
                .map_err(|error| ExecutionLedgerError::Serialization(error.to_string()))?;
            let expected = chained_hash(&previous, &event_json);
            if expected != event.event_hash {
                return Err(ExecutionLedgerError::Corrupt(format!(
                    "Hash de evento diverge na sequência {}.",
                    event.sequence
                )));
            }
            previous = event.event_hash;
        }

        let mut journal_previous = ZERO_HASH.to_owned();
        let mut journal_cursor = 0_i64;
        loop {
            let page = self.list_journal_events_page(journal_cursor, MAX_LEDGER_PAGE_SIZE)?;
            for event in page.events {
                if event.previous_hash != journal_previous {
                    return Err(ExecutionLedgerError::Corrupt(format!(
                        "Encadeamento do Journal interrompido na sequência {}.",
                        event.sequence
                    )));
                }
                let event_json = serde_json::to_string(&event.payload)
                    .map_err(|error| ExecutionLedgerError::Serialization(error.to_string()))?;
                let expected = chained_hash(&journal_previous, &event_json);
                if expected != event.event_hash {
                    return Err(ExecutionLedgerError::Corrupt(format!(
                        "Hash do Journal diverge na sequência {}.",
                        event.sequence
                    )));
                }
                journal_previous = event.event_hash;
            }
            match page.next_after_sequence {
                Some(next) => journal_cursor = next,
                None => break,
            }
        }
        let mut snapshot_previous = ZERO_HASH.to_owned();
        let mut snapshot_cursor = 0_i64;
        loop {
            let page =
                self.list_domain_snapshots_page(snapshot_cursor, MAX_DOMAIN_SNAPSHOT_PAGE_SIZE)?;
            for snapshot in page.snapshots {
                if snapshot.previous_hash != snapshot_previous {
                    return Err(ExecutionLedgerError::SnapshotCorrupt(format!(
                        "Snapshot hash chain interrupted at sequence {}.",
                        snapshot.sequence
                    )));
                }
                let expected = calculate_domain_snapshot_hash(&snapshot)?;
                if expected != snapshot.snapshot_hash {
                    return Err(ExecutionLedgerError::SnapshotCorrupt(format!(
                        "Snapshot hash mismatch at sequence {}.",
                        snapshot.sequence
                    )));
                }
                let journal_events = {
                    let mut statement = self.connection.prepare(
                        "SELECT event_json FROM decision_journal_events
                         WHERE sequence BETWEEN ?1 AND ?2 ORDER BY sequence",
                    )?;
                    let rows = statement.query_map(
                        params![
                            snapshot.journal_first_sequence,
                            snapshot.journal_last_sequence
                        ],
                        |row| row.get::<_, String>(0),
                    )?;
                    rows.collect::<Result<Vec<_>, _>>()?
                };
                let expected_count =
                    snapshot.journal_last_sequence - snapshot.journal_first_sequence + 1;
                if journal_events.len() as i64 != expected_count || expected_count <= 0 {
                    return Err(ExecutionLedgerError::SnapshotCorrupt(format!(
                        "Journal sequence range mismatch for snapshot {}.",
                        snapshot.snapshot_id
                    )));
                }
                let mut commit_event_found = false;
                for event_json in journal_events {
                    let payload: crate::journal::JournalEventPayload =
                        serde_json::from_str(&event_json)
                            .map_err(|error| ExecutionLedgerError::Corrupt(error.to_string()))?;
                    if payload.correlation_id.as_deref() != Some(snapshot.snapshot_id.as_str()) {
                        return Err(ExecutionLedgerError::SnapshotCorrupt(format!(
                            "Journal correlation mismatch for snapshot {}.",
                            snapshot.snapshot_id
                        )));
                    }
                    commit_event_found |= payload.subject_id == snapshot.snapshot_id
                        && payload.kind
                            == crate::journal::JournalEventKind::DomainSnapshotCommitted;
                }
                if !commit_event_found {
                    return Err(ExecutionLedgerError::SnapshotCorrupt(format!(
                        "Journal commit event missing for snapshot {}.",
                        snapshot.snapshot_id
                    )));
                }
                snapshot_previous = snapshot.snapshot_hash;
            }
            match page.next_after_sequence {
                Some(next) => snapshot_cursor = next,
                None => break,
            }
        }
        Ok(())
    }
}

const MAX_JOURNAL_BATCH_SIZE: usize = 32;

#[derive(Serialize)]
struct DomainSnapshotHashMetadata<'a> {
    sequence: i64,
    snapshot_id: &'a str,
    organism_id: &'a str,
    domain: &'a str,
    artifact_kind: &'a str,
    schema_version: u16,
    source_revision: &'a str,
    parent_snapshot_id: Option<&'a str>,
    payload_sha256: &'a str,
    created_at_unix_ms: i64,
    journal_first_sequence: i64,
    journal_last_sequence: i64,
}

fn validate_domain_snapshot_input(
    input: &DomainSnapshotInput,
) -> Result<String, ExecutionLedgerError> {
    validate_identifier(&input.snapshot_id, "snapshot_id", 128)?;
    validate_identifier(&input.organism_id, "snapshot.organism_id", 128)?;
    validate_domain_label(&input.domain, "snapshot.domain")?;
    validate_domain_label(&input.artifact_kind, "snapshot.artifact_kind")?;
    validate_identifier(&input.source_revision, "snapshot.source_revision", 128)?;
    if input.schema_version == 0 {
        return Err(ExecutionLedgerError::InvalidField(
            "snapshot.schema_version",
        ));
    }
    if let Some(parent_id) = &input.parent_snapshot_id {
        validate_identifier(parent_id, "snapshot.parent_snapshot_id", 128)?;
        if parent_id == &input.snapshot_id {
            return Err(ExecutionLedgerError::InvalidField(
                "snapshot.parent_snapshot_id",
            ));
        }
    }
    if input.payload.is_empty() || input.payload.len() > MAX_DOMAIN_SNAPSHOT_BYTES {
        return Err(ExecutionLedgerError::InvalidField("snapshot.payload_size"));
    }
    Ok(sha256_bytes(&input.payload))
}

fn validate_domain_label(value: &str, field: &'static str) -> Result<(), ExecutionLedgerError> {
    if value.is_empty()
        || value.len() > 64
        || !value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
    {
        return Err(ExecutionLedgerError::InvalidField(field));
    }
    Ok(())
}

fn prepare_journal_events(
    inputs: Vec<crate::journal::JournalEventInput>,
) -> Result<Vec<(crate::journal::JournalEventPayload, String)>, ExecutionLedgerError> {
    if inputs.is_empty() || inputs.len() > MAX_JOURNAL_BATCH_SIZE {
        return Err(ExecutionLedgerError::InvalidField("journal.batch_size"));
    }
    let mut prepared = Vec::with_capacity(inputs.len());
    for input in inputs {
        validate_identifier(&input.subject_id, "journal.subject_id", 128)?;
        if let Some(correlation_id) = &input.correlation_id {
            validate_identifier(correlation_id, "journal.correlation_id", 128)?;
        }
        validate_metadata(&input.details, "journal.details")?;
        let payload = crate::journal::JournalEventPayload {
            subject_id: input.subject_id,
            correlation_id: input.correlation_id,
            kind: input.kind,
            occurred_at_unix_ms: now_ms()?,
            details: input.details,
        };
        let event_json = serde_json::to_string(&payload)
            .map_err(|error| ExecutionLedgerError::Serialization(error.to_string()))?;
        if event_json.len() > MAX_JSON_BYTES {
            return Err(ExecutionLedgerError::InvalidField("journal.event_size"));
        }
        prepared.push((payload, event_json));
    }
    Ok(prepared)
}

fn append_journal_events_in_transaction(
    tx: &Transaction<'_>,
    prepared: Vec<(crate::journal::JournalEventPayload, String)>,
) -> Result<Vec<crate::journal::JournalEvent>, ExecutionLedgerError> {
    let mut previous_hash: String = tx
        .query_row(
            "SELECT event_hash FROM decision_journal_events ORDER BY sequence DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_else(|| ZERO_HASH.to_owned());
    let mut appended = Vec::with_capacity(prepared.len());
    for (payload, event_json) in prepared {
        let event_hash = chained_hash(&previous_hash, &event_json);
        tx.execute(
            "INSERT INTO decision_journal_events(event_json, previous_hash, event_hash)
             VALUES (?1, ?2, ?3)",
            params![event_json, previous_hash, event_hash],
        )?;
        let sequence = tx.last_insert_rowid();
        appended.push(crate::journal::JournalEvent {
            sequence,
            payload,
            previous_hash: previous_hash.clone(),
            event_hash: event_hash.clone(),
        });
        previous_hash = event_hash;
    }
    Ok(appended)
}

fn read_domain_snapshot(
    connection: &Connection,
    snapshot_id: &str,
) -> Result<Option<DomainSnapshot>, ExecutionLedgerError> {
    connection
        .query_row(
            "SELECT sequence, snapshot_id, organism_id, domain, artifact_kind,
                    schema_version, source_revision, parent_snapshot_id, payload,
                    payload_sha256, created_at_unix_ms, journal_first_sequence,
                    journal_last_sequence, previous_hash, snapshot_hash
             FROM developmental_snapshots WHERE snapshot_id=?1",
            params![snapshot_id],
            row_to_domain_snapshot,
        )
        .optional()
        .map_err(ExecutionLedgerError::from)
}

fn row_to_domain_snapshot(row: &rusqlite::Row<'_>) -> rusqlite::Result<DomainSnapshot> {
    let schema_version: i64 = row.get(5)?;
    let schema_version = u16::try_from(schema_version).map_err(|_| {
        rusqlite::Error::FromSqlConversionFailure(
            5,
            rusqlite::types::Type::Integer,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "snapshot schema version out of range",
            )),
        )
    })?;
    Ok(DomainSnapshot {
        sequence: row.get(0)?,
        snapshot_id: row.get(1)?,
        organism_id: row.get(2)?,
        domain: row.get(3)?,
        artifact_kind: row.get(4)?,
        schema_version,
        source_revision: row.get(6)?,
        parent_snapshot_id: row.get(7)?,
        payload: row.get(8)?,
        payload_sha256: row.get(9)?,
        created_at_unix_ms: row.get(10)?,
        journal_first_sequence: row.get(11)?,
        journal_last_sequence: row.get(12)?,
        previous_hash: row.get(13)?,
        snapshot_hash: row.get(14)?,
    })
}

fn verify_domain_snapshot_payload(snapshot: &DomainSnapshot) -> Result<(), ExecutionLedgerError> {
    if snapshot.payload.is_empty() || snapshot.payload.len() > MAX_DOMAIN_SNAPSHOT_BYTES {
        return Err(ExecutionLedgerError::SnapshotCorrupt(format!(
            "Payload size invalid for {}.",
            snapshot.snapshot_id
        )));
    }
    if sha256_bytes(&snapshot.payload) != snapshot.payload_sha256 {
        return Err(ExecutionLedgerError::SnapshotCorrupt(format!(
            "Payload digest mismatch for {}.",
            snapshot.snapshot_id
        )));
    }
    Ok(())
}

fn calculate_domain_snapshot_hash(
    snapshot: &DomainSnapshot,
) -> Result<String, ExecutionLedgerError> {
    let metadata = DomainSnapshotHashMetadata {
        sequence: snapshot.sequence,
        snapshot_id: &snapshot.snapshot_id,
        organism_id: &snapshot.organism_id,
        domain: &snapshot.domain,
        artifact_kind: &snapshot.artifact_kind,
        schema_version: snapshot.schema_version,
        source_revision: &snapshot.source_revision,
        parent_snapshot_id: snapshot.parent_snapshot_id.as_deref(),
        payload_sha256: &snapshot.payload_sha256,
        created_at_unix_ms: snapshot.created_at_unix_ms,
        journal_first_sequence: snapshot.journal_first_sequence,
        journal_last_sequence: snapshot.journal_last_sequence,
    };
    let json = serde_json::to_string(&metadata)
        .map_err(|error| ExecutionLedgerError::Serialization(error.to_string()))?;
    Ok(chained_hash(&snapshot.previous_hash, &json))
}

fn snapshot_matches_input(
    snapshot: &DomainSnapshot,
    input: &DomainSnapshotInput,
    payload_sha256: &str,
) -> bool {
    snapshot.organism_id == input.organism_id
        && snapshot.domain == input.domain
        && snapshot.artifact_kind == input.artifact_kind
        && snapshot.schema_version == input.schema_version
        && snapshot.source_revision == input.source_revision
        && snapshot.parent_snapshot_id == input.parent_snapshot_id
        && snapshot.payload == input.payload
        && snapshot.payload_sha256 == payload_sha256
}

fn snapshot_receipt(snapshot: &DomainSnapshot, already_present: bool) -> DomainSnapshotReceipt {
    DomainSnapshotReceipt {
        sequence: snapshot.sequence,
        snapshot_id: snapshot.snapshot_id.clone(),
        organism_id: snapshot.organism_id.clone(),
        domain: snapshot.domain.clone(),
        schema_version: snapshot.schema_version,
        payload_sha256: snapshot.payload_sha256.clone(),
        snapshot_hash: snapshot.snapshot_hash.clone(),
        journal_first_sequence: snapshot.journal_first_sequence,
        journal_last_sequence: snapshot.journal_last_sequence,
        already_present,
    }
}

fn sha256_bytes(value: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(value);
    let mut encoded = String::with_capacity(digest.len() * 2);
    for byte in digest {
        encoded.push(HEX[(byte >> 4) as usize] as char);
        encoded.push(HEX[(byte & 0x0f) as usize] as char);
    }
    encoded
}

fn validate_domain_snapshot_page_limit(limit: usize) -> Result<(), ExecutionLedgerError> {
    if limit == 0 || limit > MAX_DOMAIN_SNAPSHOT_PAGE_SIZE {
        return Err(ExecutionLedgerError::InvalidField("snapshot.page.limit"));
    }
    Ok(())
}

fn validate_page_limit(limit: usize) -> Result<(), ExecutionLedgerError> {
    if limit == 0 || limit > MAX_LEDGER_PAGE_SIZE {
        return Err(ExecutionLedgerError::InvalidField("page.limit"));
    }
    Ok(())
}

fn validate_identifier(
    value: &str,
    field: &'static str,
    max_len: usize,
) -> Result<(), ExecutionLedgerError> {
    if value.is_empty()
        || value.len() > max_len
        || !value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':')
        })
    {
        return Err(ExecutionLedgerError::InvalidField(field));
    }
    Ok(())
}

fn validate_metadata(
    metadata: &BTreeMap<String, String>,
    field: &'static str,
) -> Result<(), ExecutionLedgerError> {
    if metadata.len() > MAX_METADATA_ENTRIES {
        return Err(ExecutionLedgerError::InvalidField(field));
    }
    const FORBIDDEN_FRAGMENTS: [&str; 11] = [
        "prompt",
        "input",
        "payload",
        "content",
        "output",
        "response",
        "secret",
        "token",
        "credential",
        "message",
        "raw",
    ];
    for (key, value) in metadata {
        if key.is_empty()
            || key.len() > 64
            || !key.chars().all(|character| {
                character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || matches!(character, '_' | '-')
            })
            || FORBIDDEN_FRAGMENTS.iter().any(|part| key.contains(part))
            || value.len() > 256
            || !value.chars().all(|character| {
                character.is_ascii_alphanumeric()
                    || matches!(character, '-' | '_' | '.' | ':' | ',' | '/')
            })
        {
            return Err(ExecutionLedgerError::InvalidField(field));
        }
    }
    Ok(())
}

fn canonical_intent(intent: &ExecutionIntent) -> Result<String, ExecutionLedgerError> {
    validate_identifier(&intent.operation_id, "operation_id", 128)?;
    validate_identifier(&intent.operation_kind, "operation_kind", 64)?;
    if let Some(target) = &intent.target_id {
        validate_identifier(target, "target_id", 128)?;
    }
    validate_metadata(&intent.metadata, "intent.metadata")?;
    let json = serde_json::to_string(intent)
        .map_err(|error| ExecutionLedgerError::Serialization(error.to_string()))?;
    if json.len() > MAX_JSON_BYTES {
        return Err(ExecutionLedgerError::InvalidField("intent.size"));
    }
    Ok(json)
}

fn canonical_receipt(receipt: &ExecutionReceipt) -> Result<String, ExecutionLedgerError> {
    validate_identifier(&receipt.result_code, "result_code", 64)?;
    validate_metadata(&receipt.metadata, "receipt.metadata")?;
    let counts_are_valid = match &receipt.outcome {
        ReceiptOutcome::Succeeded => {
            receipt.succeeded_count == receipt.selected_count && receipt.failed_count == 0
        }
        ReceiptOutcome::Partial => {
            receipt.succeeded_count > 0
                && receipt.failed_count > 0
                && receipt.succeeded_count.saturating_add(receipt.failed_count)
                    <= receipt.selected_count
        }
        ReceiptOutcome::Failed => {
            receipt.succeeded_count == 0
                && receipt.failed_count > 0
                && receipt.failed_count <= receipt.selected_count
        }
    };
    if !counts_are_valid {
        return Err(ExecutionLedgerError::InvalidField("receipt.outcome_counts"));
    }
    let json = serde_json::to_string(receipt)
        .map_err(|error| ExecutionLedgerError::Serialization(error.to_string()))?;
    if json.len() > MAX_JSON_BYTES {
        return Err(ExecutionLedgerError::InvalidField("receipt.size"));
    }
    Ok(json)
}

fn read_status(
    tx: &Transaction<'_>,
    operation_id: &str,
) -> Result<LedgerStatus, ExecutionLedgerError> {
    let value: Option<String> = tx
        .query_row(
            "SELECT status FROM execution_operations WHERE operation_id=?1",
            params![operation_id],
            |row| row.get(0),
        )
        .optional()?;
    LedgerStatus::from_str(
        value
            .as_deref()
            .ok_or_else(|| ExecutionLedgerError::NotFound(operation_id.to_owned()))?,
    )
}

fn append_event(
    tx: &Transaction<'_>,
    operation_id: &str,
    event_type: &str,
    details: BTreeMap<String, String>,
    now: i64,
) -> Result<(), ExecutionLedgerError> {
    validate_identifier(event_type, "event_type", 64)?;
    validate_metadata(&details, "event.details")?;
    let payload = ExecutionLedgerEventPayload {
        operation_id: operation_id.to_owned(),
        event_type: event_type.to_owned(),
        occurred_at_unix_ms: now,
        details,
    };
    let event_json = serde_json::to_string(&payload)
        .map_err(|error| ExecutionLedgerError::Serialization(error.to_string()))?;
    let previous_hash: String = tx
        .query_row(
            "SELECT event_hash FROM execution_ledger_events ORDER BY sequence DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_else(|| ZERO_HASH.to_owned());
    let event_hash = chained_hash(&previous_hash, &event_json);
    tx.execute(
        "INSERT INTO execution_ledger_events(
            operation_id, event_json, previous_hash, event_hash
         ) VALUES (?1, ?2, ?3, ?4)",
        params![operation_id, event_json, previous_hash, event_hash],
    )?;
    Ok(())
}

fn chained_hash(previous_hash: &str, event_json: &str) -> String {
    sha256(&format!("{previous_hash}:{event_json}"))
}

fn sha256(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(value.as_bytes());
    let mut encoded = String::with_capacity(digest.len() * 2);
    for byte in digest {
        encoded.push(HEX[(byte >> 4) as usize] as char);
        encoded.push(HEX[(byte & 0x0f) as usize] as char);
    }
    encoded
}

fn now_ms() -> Result<i64, ExecutionLedgerError> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| ExecutionLedgerError::ClockUnavailable)?;
    i64::try_from(duration.as_millis()).map_err(|_| ExecutionLedgerError::ClockUnavailable)
}

fn ensure_private_ledger_directory(path: &Path) -> Result<(), ExecutionLedgerError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => validate_private_ledger_directory(path, &metadata),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let ancestor = path
                .parent()
                .filter(|ancestor| !ancestor.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            fs::create_dir_all(ancestor)
                .map_err(|error| ExecutionLedgerError::Sqlite(error.to_string()))?;

            match fs::create_dir(path) {
                Ok(()) => {
                    if let Err(error) = set_private_directory_permissions(path) {
                        let _ = fs::remove_dir(path);
                        return Err(error);
                    }
                    let metadata = fs::symlink_metadata(path)
                        .map_err(|error| ExecutionLedgerError::Sqlite(error.to_string()))?;
                    validate_private_ledger_directory(path, &metadata)
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    let metadata = fs::symlink_metadata(path)
                        .map_err(|error| ExecutionLedgerError::Sqlite(error.to_string()))?;
                    validate_private_ledger_directory(path, &metadata)
                }
                Err(error) => Err(ExecutionLedgerError::Sqlite(error.to_string())),
            }
        }
        Err(error) => Err(ExecutionLedgerError::Sqlite(error.to_string())),
    }
}

fn validate_ledger_file_path(path: &Path) -> Result<(), ExecutionLedgerError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if metadata.nlink() != 1 {
                    return Err(ExecutionLedgerError::Sqlite(format!(
                        "Arquivo do Ledger não pode possuir hard links: {}",
                        path.display()
                    )));
                }
            }
            Ok(())
        }
        Ok(_) => Err(ExecutionLedgerError::Sqlite(format!(
            "Caminho do Ledger precisa ser arquivo regular, sem symlink: {}",
            path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(ExecutionLedgerError::Sqlite(error.to_string())),
    }
}

fn validate_private_ledger_directory(
    path: &Path,
    metadata: &fs::Metadata,
) -> Result<(), ExecutionLedgerError> {
    if !metadata.file_type().is_dir() {
        return Err(ExecutionLedgerError::Sqlite(format!(
            "O diretório do Ledger precisa ser um diretório real, não symlink: {}",
            path.display()
        )));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = metadata.permissions().mode() & 0o777;
        if mode & 0o077 != 0 || mode & 0o700 != 0o700 {
            return Err(ExecutionLedgerError::Sqlite(format!(
                "O diretório existente do Ledger precisa ter permissões Unix 0700;                  o diretório {} não foi alterado automaticamente (modo atual: {:04o}).",
                path.display(),
                mode
            )));
        }
    }

    Ok(())
}

#[cfg(unix)]
fn set_private_directory_permissions(path: &Path) -> Result<(), ExecutionLedgerError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .map_err(|error| ExecutionLedgerError::Sqlite(error.to_string()))
}

#[cfg(not(unix))]
fn set_private_directory_permissions(_path: &Path) -> Result<(), ExecutionLedgerError> {
    Ok(())
}

#[cfg(unix)]
fn set_private_file_permissions(path: &Path) -> Result<(), ExecutionLedgerError> {
    use std::os::unix::fs::PermissionsExt;
    if path.exists() {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .map_err(|error| ExecutionLedgerError::Sqlite(error.to_string()))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn set_private_file_permissions(_path: &Path) -> Result<(), ExecutionLedgerError> {
    Ok(())
}


#[cfg(test)]
mod crash_injection_tests {
    use super::*;
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn crash_test_snapshot() -> DomainSnapshotInput {
        DomainSnapshotInput {
            snapshot_id: "crash-snapshot-001".to_owned(),
            organism_id: "ba-crash-test-organism".to_owned(),
            domain: "developmental".to_owned(),
            artifact_kind: "phenotype".to_owned(),
            schema_version: 1,
            source_revision: "crash-test-v1".to_owned(),
            parent_snapshot_id: None,
            payload: b"versioned-candidate-state".to_vec(),
        }
    }

    fn crash_test_event() -> crate::journal::JournalEventInput {
        crate::journal::JournalEventInput {
            subject_id: "crash-snapshot-001".to_owned(),
            correlation_id: Some("crash-snapshot-001".to_owned()),
            kind: crate::journal::JournalEventKind::DomainSnapshotCommitted,
            details: BTreeMap::from([(
                "record_type".to_owned(),
                "developmental_snapshot_committed".to_owned(),
            )]),
        }
    }

    #[test]
    fn crash_child_aborts_between_archive_and_journal_commit() {
        let Ok(database) = std::env::var("KBA_ARCHIVE_CRASH_DB") else {
            return;
        };
        let ready_file = std::env::var("KBA_ARCHIVE_CRASH_READY").unwrap();
        let mut ledger = ExecutionLedger::open(database).unwrap();
        let _ = ledger.store_domain_snapshot_with_journal_events_inner(
            crash_test_snapshot(),
            vec![crash_test_event()],
            || {
                // The marker proves both writes reached the transaction before
                // the child aborts without running Rust destructors or COMMIT.
                std::fs::write(ready_file, b"transaction-open").unwrap();
                std::process::abort();
            },
        );
        panic!("process abort failpoint was not reached");
    }

    #[test]
    fn archive_and_journal_recover_atomically_after_process_crash() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kba-archive-crash-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))
                .unwrap();
        }
        let database = directory.join("execution-ledger.sqlite3");
        let ready_file = directory.join("child-ready");

        let mut child = Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("execution_ledger::crash_injection_tests::crash_child_aborts_between_archive_and_journal_commit")
            .arg("--nocapture")
            .env("KBA_ARCHIVE_CRASH_DB", &database)
            .env("KBA_ARCHIVE_CRASH_READY", &ready_file)
            .spawn()
            .unwrap();

        let mut ready = false;
        for _ in 0..500 {
            if ready_file.exists() {
                ready = true;
                break;
            }
            if let Some(status) = child.try_wait().unwrap() {
                panic!("crash child exited before reaching the transaction boundary: {status}");
            }
            thread::sleep(Duration::from_millis(10));
        }
        if !ready {
            let _ = child.kill();
            let _ = child.wait();
            panic!("crash child did not reach the bounded pre-commit boundary");
        }

        let status = child.wait().unwrap();
        assert!(!status.success(), "crash child must terminate abnormally");

        // Reopening SQLite must discard the uncommitted Journal event and
        // snapshot together. A partial prefix would fail this assertion.
        let ledger = ExecutionLedger::open(&database).unwrap();
        assert!(ledger
            .get_domain_snapshot("crash-snapshot-001")
            .unwrap()
            .is_none());
        assert!(crate::journal::DecisionJournal
            .list_page(&ledger, 0, 100)
            .unwrap()
            .events
            .is_empty());
        ledger.verify_integrity().unwrap();

        drop(ledger);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
