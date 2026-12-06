// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Durable decision and governance journal.
//!
//! The journal is a separate event domain stored in the same protected SQLite
//! file as the Execution Ledger. It reuses the Ledger's exclusive process lock,
//! transaction policy and integrity primitives, but has its own sequence and
//! hash chain. It stores metadata/references only, never prompts or raw payloads.

use crate::{ExecutionLedger, ExecutionLedgerError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalEventKind {
    ActionProposed,
    ActionPermitted,
    ActionDenied,
    HumanApprovalRequired,
    HumanApprovalVerified,
    HumanApprovalRejected,
    LeaseGranted,
    LeaseRenewed,
    LeaseExpired,
    LeaseReleased,
    LeaseCancelled,
    LeaseInterrupted,
    ExecutionObserved,
    AdaptationEvaluated,
    AdaptationAccepted,
    AdaptationRejected,
    DomainSnapshotCommitted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEventInput {
    /// Stable ID of the action, lease, adaptation or other governed subject.
    pub subject_id: String,
    /// Optional request/operation ID used to correlate with the Execution Ledger.
    pub correlation_id: Option<String>,
    pub kind: JournalEventKind,
    #[serde(default)]
    pub details: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEventPayload {
    pub subject_id: String,
    pub correlation_id: Option<String>,
    pub kind: JournalEventKind,
    pub occurred_at_unix_ms: i64,
    #[serde(default)]
    pub details: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEvent {
    pub sequence: i64,
    pub payload: JournalEventPayload,
    pub previous_hash: String,
    pub event_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEventsPage {
    pub events: Vec<JournalEvent>,
    pub next_after_sequence: Option<i64>,
}

/// Facade over the Ledger-owned SQLite connection; it does not open a second DB.
#[derive(Debug, Clone, Copy, Default)]
pub struct DecisionJournal;

impl DecisionJournal {
    /// Append a metadata-only event. The timestamp and hash chain are produced by
    /// the storage boundary, not supplied by the caller.
    pub fn append(
        &self,
        ledger: &mut ExecutionLedger,
        event: JournalEventInput,
    ) -> Result<JournalEvent, ExecutionLedgerError> {
        ledger.append_journal_event(event)
    }

    /// Append a related group of events atomically in one SQLite transaction.
    /// Empty batches and oversized batches are rejected; no prefix is persisted.
    pub fn append_batch(
        &self,
        ledger: &mut ExecutionLedger,
        events: Vec<JournalEventInput>,
    ) -> Result<Vec<JournalEvent>, ExecutionLedgerError> {
        ledger.append_journal_events_batch(events)
    }

    /// Read a bounded page after an exclusive sequence cursor.
    pub fn list_page(
        &self,
        ledger: &ExecutionLedger,
        after_sequence: i64,
        limit: usize,
    ) -> Result<JournalEventsPage, ExecutionLedgerError> {
        ledger.list_journal_events_page(after_sequence, limit)
    }
}
