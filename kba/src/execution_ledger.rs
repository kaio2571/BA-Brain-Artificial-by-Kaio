// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Durable execution intent and receipt ledger.
//!
//! The ledger stores operational metadata only. It deliberately rejects prompt,
//! input, output, document, credential and free-form content fields. A process
//! restart never replays an interrupted operation: it marks it for reconciliation.

use fs2::FileExt;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA_VERSION: i64 = 2;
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
        const MAX_JOURNAL_BATCH_SIZE: usize = 32;
        if inputs.is_empty() || inputs.len() > MAX_JOURNAL_BATCH_SIZE {
            return Err(ExecutionLedgerError::InvalidField("journal.batch_size"));
        }

        // Validate and serialize the complete batch before opening the transaction.
        let mut payloads = Vec::with_capacity(inputs.len());
        let mut serialized = Vec::with_capacity(inputs.len());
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
            payloads.push(payload);
            serialized.push(event_json);
        }

        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut previous_hash: String = tx
            .query_row(
                "SELECT event_hash FROM decision_journal_events ORDER BY sequence DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_else(|| ZERO_HASH.to_owned());
        let mut appended = Vec::with_capacity(payloads.len());

        for (payload, event_json) in payloads.into_iter().zip(serialized.into_iter()) {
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
        Ok(())
    }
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
