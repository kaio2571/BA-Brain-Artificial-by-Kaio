// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Durable metadata journal for process-local execution lease lifecycles.
//!
//! The current ExecutionLeaseManager remains process-local. This adapter records
//! lease grant/renew/terminal transitions in the append-only Decision Journal.
//! After restart, an unfinished lease is classified as interrupted; reservations
//! are never recreated and no operation is replayed.

use crate::{
    DecisionJournal, ExecutionLedger, ExecutionLedgerError, JournalEvent, JournalEventInput,
    JournalEventKind, ResourceVector,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

const LEASE_RECORD_SCHEMA: &str = "1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DurableLeaseState {
    ActiveAtLastEvent,
    InterruptedAfterRestart,
    Released,
    Cancelled,
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DurableLeaseRecord {
    pub lease_id: String,
    pub correlation_id: Option<String>,
    pub cost: ResourceVector,
    /// Relative TTL metadata only. It is not used to recreate an Instant deadline.
    pub ttl_ms: Option<u64>,
    pub state: DurableLeaseState,
    pub last_sequence: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DurableLeaseJournalError {
    Ledger(String),
    InvalidLeaseId,
    InvalidTtl,
    LeaseAlreadyRecorded(String),
    LeaseNotFound(String),
    InvalidTransition {
        lease_id: String,
        action: &'static str,
        state: DurableLeaseState,
    },
    CorruptRecord(String),
}

impl Display for DurableLeaseJournalError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for DurableLeaseJournalError {}

impl From<ExecutionLedgerError> for DurableLeaseJournalError {
    fn from(error: ExecutionLedgerError) -> Self {
        Self::Ledger(error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DurableLeaseRecoveryReport {
    pub records: Vec<DurableLeaseRecord>,
    pub interrupted_count: usize,
}

/// Journal adapter for explicit lease lifecycle receipts.
#[derive(Debug, Clone, Copy, Default)]
pub struct LeaseLifecycleJournal;

impl LeaseLifecycleJournal {
    /// Record a lease only after the caller has successfully acquired the
    /// process-local ExecutionLease. If this write fails, the caller must drop
    /// the handle and must not begin the governed operation.
    pub fn record_granted(
        &self,
        ledger: &mut ExecutionLedger,
        lease_id: &str,
        correlation_id: Option<&str>,
        cost: ResourceVector,
        ttl_ms: Option<u64>,
    ) -> Result<JournalEvent, DurableLeaseJournalError> {
        validate_lease_id(lease_id)?;
        validate_ttl(ttl_ms)?;
        let records = read_records(ledger)?;
        if records.contains_key(lease_id) {
            return Err(DurableLeaseJournalError::LeaseAlreadyRecorded(
                lease_id.to_owned(),
            ));
        }
        let details = grant_details(cost, ttl_ms);
        self.append(
            ledger,
            lease_id,
            correlation_id,
            JournalEventKind::LeaseGranted,
            details,
        )
    }

    pub fn record_renewed(
        &self,
        ledger: &mut ExecutionLedger,
        lease_id: &str,
        ttl_ms: u64,
    ) -> Result<JournalEvent, DurableLeaseJournalError> {
        validate_lease_id(lease_id)?;
        validate_ttl(Some(ttl_ms))?;
        let records = read_records(ledger)?;
        let record = records
            .get(lease_id)
            .ok_or_else(|| DurableLeaseJournalError::LeaseNotFound(lease_id.to_owned()))?;
        require_active(record, "renew")?;
        let mut details = schema_details();
        details.insert("ttl_ms".to_owned(), ttl_ms.to_string());
        self.append(
            ledger,
            lease_id,
            record.correlation_id.as_deref(),
            JournalEventKind::LeaseRenewed,
            details,
        )
    }

    pub fn record_released(
        &self,
        ledger: &mut ExecutionLedger,
        lease_id: &str,
    ) -> Result<JournalEvent, DurableLeaseJournalError> {
        self.record_terminal(ledger, lease_id, JournalEventKind::LeaseReleased, "release")
    }

    pub fn record_cancelled(
        &self,
        ledger: &mut ExecutionLedger,
        lease_id: &str,
    ) -> Result<JournalEvent, DurableLeaseJournalError> {
        self.record_terminal(ledger, lease_id, JournalEventKind::LeaseCancelled, "cancel")
    }

    pub fn record_expired(
        &self,
        ledger: &mut ExecutionLedger,
        lease_id: &str,
    ) -> Result<JournalEvent, DurableLeaseJournalError> {
        self.record_terminal(ledger, lease_id, JournalEventKind::LeaseExpired, "expire")
    }

    /// Persist interruption markers for every lease that was still active
    /// when this process opened the Ledger. The operation is restart-safe:
    /// each marker is appended only once, and a crash midway leaves only the
    /// remaining active records for the next startup. No reservation or
    /// process-local handle is reconstructed.
    pub fn reconcile_after_restart(
        &self,
        ledger: &mut ExecutionLedger,
    ) -> Result<DurableLeaseRecoveryReport, DurableLeaseJournalError> {
        let records = read_records(ledger)?;
        let interrupted = records
            .values()
            .filter(|record| record.state == DurableLeaseState::ActiveAtLastEvent)
            .cloned()
            .collect::<Vec<_>>();

        for record in &interrupted {
            self.append(
                ledger,
                &record.lease_id,
                record.correlation_id.as_deref(),
                JournalEventKind::LeaseInterrupted,
                schema_details(),
            )?;
        }

        let mut report = self.recover_after_restart(ledger)?;
        report.interrupted_count = interrupted.len();
        Ok(report)
    }

    /// Recover lifecycle metadata after process restart. Leases whose final
    /// event is still Granted/Renewed become InterruptedAfterRestart. No
    /// ResourceVector is re-reserved and no ExecutionLease handle is recreated.
    pub fn recover_after_restart(
        &self,
        ledger: &ExecutionLedger,
    ) -> Result<DurableLeaseRecoveryReport, DurableLeaseJournalError> {
        let mut records = read_records(ledger)?;
        let mut interrupted_count = 0;
        for record in records.values_mut() {
            if record.state == DurableLeaseState::ActiveAtLastEvent {
                record.state = DurableLeaseState::InterruptedAfterRestart;
                interrupted_count += 1;
            }
        }
        Ok(DurableLeaseRecoveryReport {
            records: records.into_values().collect(),
            interrupted_count,
        })
    }

    fn record_terminal(
        &self,
        ledger: &mut ExecutionLedger,
        lease_id: &str,
        kind: JournalEventKind,
        action: &'static str,
    ) -> Result<JournalEvent, DurableLeaseJournalError> {
        validate_lease_id(lease_id)?;
        let records = read_records(ledger)?;
        let record = records
            .get(lease_id)
            .ok_or_else(|| DurableLeaseJournalError::LeaseNotFound(lease_id.to_owned()))?;
        require_active(record, action)?;
        if kind == JournalEventKind::LeaseExpired && record.ttl_ms.is_none() {
            return Err(DurableLeaseJournalError::InvalidTtl);
        }
        self.append(
            ledger,
            lease_id,
            record.correlation_id.as_deref(),
            kind,
            schema_details(),
        )
    }

    fn append(
        &self,
        ledger: &mut ExecutionLedger,
        lease_id: &str,
        correlation_id: Option<&str>,
        kind: JournalEventKind,
        details: BTreeMap<String, String>,
    ) -> Result<JournalEvent, DurableLeaseJournalError> {
        DecisionJournal
            .append(
                ledger,
                JournalEventInput {
                    subject_id: lease_id.to_owned(),
                    correlation_id: correlation_id.map(str::to_owned),
                    kind,
                    details,
                },
            )
            .map_err(DurableLeaseJournalError::from)
    }
}

fn read_records(
    ledger: &ExecutionLedger,
) -> Result<BTreeMap<String, DurableLeaseRecord>, DurableLeaseJournalError> {
    ledger.verify_integrity()?;
    let mut records = BTreeMap::new();
    let mut after_sequence = 0_i64;
    loop {
        let page = DecisionJournal
            .list_page(ledger, after_sequence, 100)
            .map_err(DurableLeaseJournalError::from)?;
        for event in &page.events {
            if !is_our_lease_event(&event.payload.kind)
                || event
                    .payload
                    .details
                    .get("lease_record_schema")
                    .map(String::as_str)
                    != Some(LEASE_RECORD_SCHEMA)
            {
                continue;
            }
            let lease_id = event.payload.subject_id.as_str();
            validate_lease_id(lease_id)?;
            match event.payload.kind {
                JournalEventKind::LeaseGranted => {
                    if records.contains_key(lease_id) {
                        return Err(DurableLeaseJournalError::LeaseAlreadyRecorded(
                            lease_id.to_owned(),
                        ));
                    }
                    let cost = parse_cost(&event.payload.details)?;
                    let ttl_ms = parse_optional_u64(&event.payload.details, "ttl_ms")?;
                    records.insert(
                        lease_id.to_owned(),
                        DurableLeaseRecord {
                            lease_id: lease_id.to_owned(),
                            correlation_id: event.payload.correlation_id.clone(),
                            cost,
                            ttl_ms,
                            state: DurableLeaseState::ActiveAtLastEvent,
                            last_sequence: event.sequence,
                        },
                    );
                }
                JournalEventKind::LeaseRenewed => {
                    let record = records.get_mut(lease_id).ok_or_else(|| {
                        DurableLeaseJournalError::LeaseNotFound(lease_id.to_owned())
                    })?;
                    require_active(record, "renew")?;
                    let ttl_ms = parse_optional_u64(&event.payload.details, "ttl_ms")?;
                    if ttl_ms.is_none() {
                        return Err(DurableLeaseJournalError::CorruptRecord(format!(
                            "renewal for {lease_id} has no finite ttl"
                        )));
                    }
                    record.ttl_ms = ttl_ms;
                    record.last_sequence = event.sequence;
                    if event.payload.correlation_id != record.correlation_id {
                        return Err(DurableLeaseJournalError::CorruptRecord(format!(
                            "correlation changed for lease {lease_id}"
                        )));
                    }
                }
                JournalEventKind::LeaseReleased
                | JournalEventKind::LeaseCancelled
                | JournalEventKind::LeaseExpired
                | JournalEventKind::LeaseInterrupted => {
                    let record = records.get_mut(lease_id).ok_or_else(|| {
                        DurableLeaseJournalError::LeaseNotFound(lease_id.to_owned())
                    })?;
                    require_active(record, "terminal transition")?;
                    record.state = match event.payload.kind {
                        JournalEventKind::LeaseReleased => DurableLeaseState::Released,
                        JournalEventKind::LeaseCancelled => DurableLeaseState::Cancelled,
                        JournalEventKind::LeaseExpired => DurableLeaseState::Expired,
                        JournalEventKind::LeaseInterrupted => {
                            DurableLeaseState::InterruptedAfterRestart
                        }
                        _ => unreachable!(),
                    };
                    record.last_sequence = event.sequence;
                    if event.payload.correlation_id != record.correlation_id {
                        return Err(DurableLeaseJournalError::CorruptRecord(format!(
                            "correlation changed for lease {lease_id}"
                        )));
                    }
                }
                _ => {}
            }
        }
        match page.next_after_sequence {
            Some(next) => after_sequence = next,
            None => break,
        }
    }
    Ok(records)
}

fn is_our_lease_event(kind: &JournalEventKind) -> bool {
    matches!(
        kind,
        JournalEventKind::LeaseGranted
            | JournalEventKind::LeaseRenewed
            | JournalEventKind::LeaseReleased
            | JournalEventKind::LeaseCancelled
            | JournalEventKind::LeaseExpired
            | JournalEventKind::LeaseInterrupted
    )
}

fn require_active(
    record: &DurableLeaseRecord,
    action: &'static str,
) -> Result<(), DurableLeaseJournalError> {
    if record.state != DurableLeaseState::ActiveAtLastEvent {
        return Err(DurableLeaseJournalError::InvalidTransition {
            lease_id: record.lease_id.clone(),
            action,
            state: record.state,
        });
    }
    Ok(())
}

fn schema_details() -> BTreeMap<String, String> {
    BTreeMap::from([(
        "lease_record_schema".to_owned(),
        LEASE_RECORD_SCHEMA.to_owned(),
    )])
}

fn grant_details(cost: ResourceVector, ttl_ms: Option<u64>) -> BTreeMap<String, String> {
    let mut details = schema_details();
    details.insert("cpu_millis".to_owned(), cost.cpu_millis.to_string());
    details.insert("ram_bytes".to_owned(), cost.ram_bytes.to_string());
    details.insert("gpu_millis".to_owned(), cost.gpu_millis.to_string());
    details.insert("vram_bytes".to_owned(), cost.vram_bytes.to_string());
    details.insert("npu_units".to_owned(), cost.npu_units.to_string());
    details.insert(
        "ttl_ms".to_owned(),
        ttl_ms.map_or_else(|| "none".to_owned(), |value| value.to_string()),
    );
    details
}

fn parse_cost(
    details: &BTreeMap<String, String>,
) -> Result<ResourceVector, DurableLeaseJournalError> {
    Ok(ResourceVector {
        cpu_millis: parse_u32(details, "cpu_millis")?,
        ram_bytes: parse_u64(details, "ram_bytes")?,
        gpu_millis: parse_u32(details, "gpu_millis")?,
        vram_bytes: parse_u64(details, "vram_bytes")?,
        npu_units: parse_u32(details, "npu_units")?,
    })
}

fn parse_optional_u64(
    details: &BTreeMap<String, String>,
    key: &str,
) -> Result<Option<u64>, DurableLeaseJournalError> {
    let value = details
        .get(key)
        .ok_or_else(|| DurableLeaseJournalError::CorruptRecord(format!("missing {key}")))?;
    if value == "none" {
        Ok(None)
    } else {
        let parsed = value
            .parse::<u64>()
            .map_err(|_| DurableLeaseJournalError::CorruptRecord(format!("invalid {key}")))?;
        if parsed == 0 {
            return Err(DurableLeaseJournalError::InvalidTtl);
        }
        Ok(Some(parsed))
    }
}

fn parse_u32(
    details: &BTreeMap<String, String>,
    key: &str,
) -> Result<u32, DurableLeaseJournalError> {
    details
        .get(key)
        .ok_or_else(|| DurableLeaseJournalError::CorruptRecord(format!("missing {key}")))?
        .parse::<u32>()
        .map_err(|_| DurableLeaseJournalError::CorruptRecord(format!("invalid {key}")))
}

fn parse_u64(
    details: &BTreeMap<String, String>,
    key: &str,
) -> Result<u64, DurableLeaseJournalError> {
    details
        .get(key)
        .ok_or_else(|| DurableLeaseJournalError::CorruptRecord(format!("missing {key}")))?
        .parse::<u64>()
        .map_err(|_| DurableLeaseJournalError::CorruptRecord(format!("invalid {key}")))
}

fn validate_ttl(ttl_ms: Option<u64>) -> Result<(), DurableLeaseJournalError> {
    if ttl_ms == Some(0) {
        Err(DurableLeaseJournalError::InvalidTtl)
    } else {
        Ok(())
    }
}

fn validate_lease_id(value: &str) -> Result<(), DurableLeaseJournalError> {
    if !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
    {
        Ok(())
    } else {
        Err(DurableLeaseJournalError::InvalidLeaseId)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(1);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let id = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("kba-lease-journal-{}-{id}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            }
            Self(path)
        }

        fn database(&self) -> PathBuf {
            self.0.join("ledger.sqlite3")
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn cost() -> ResourceVector {
        ResourceVector {
            cpu_millis: 250,
            ram_bytes: 16 * 1024 * 1024,
            gpu_millis: 100,
            vram_bytes: 8 * 1024 * 1024,
            npu_units: 2,
        }
    }

    #[test]
    fn records_complete_lease_lifecycle_metadata() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        let journal = LeaseLifecycleJournal;
        journal
            .record_granted(
                &mut ledger,
                "lease-1",
                Some("operation-1"),
                cost(),
                Some(5000),
            )
            .unwrap();
        journal
            .record_renewed(&mut ledger, "lease-1", 7000)
            .unwrap();
        journal.record_released(&mut ledger, "lease-1").unwrap();

        let report = journal.recover_after_restart(&ledger).unwrap();
        assert_eq!(report.interrupted_count, 0);
        assert_eq!(report.records.len(), 1);
        assert_eq!(report.records[0].state, DurableLeaseState::Released);
        assert_eq!(report.records[0].cost, cost());
        assert_eq!(report.records[0].ttl_ms, Some(7000));
        assert_eq!(
            report.records[0].correlation_id.as_deref(),
            Some("operation-1")
        );
    }

    #[test]
    fn unfinished_lease_is_marked_interrupted_and_never_reactivated_after_restart() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        LeaseLifecycleJournal
            .record_granted(&mut ledger, "lease-active", None, cost(), None)
            .unwrap();
        drop(ledger);

        let reopened = ExecutionLedger::open(directory.database()).unwrap();
        let report = LeaseLifecycleJournal
            .recover_after_restart(&reopened)
            .unwrap();
        assert_eq!(report.interrupted_count, 1);
        assert_eq!(
            report.records[0].state,
            DurableLeaseState::InterruptedAfterRestart
        );
        assert_eq!(report.records[0].cost, cost());
        assert_eq!(report.records[0].ttl_ms, None);
    }

    #[test]
    fn restart_reconciliation_persists_interruption_once_without_reactivating_lease() {
        let directory = TestDirectory::new();
        let database = directory.database();
        {
            let mut ledger = ExecutionLedger::open(&database).unwrap();
            LeaseLifecycleJournal
                .record_granted(
                    &mut ledger,
                    "lease-restart-001",
                    Some("operation-restart-001"),
                    cost(),
                    Some(5_000),
                )
                .unwrap();
        }

        let first_report = {
            let mut ledger = ExecutionLedger::open(&database).unwrap();
            let report = LeaseLifecycleJournal
                .reconcile_after_restart(&mut ledger)
                .unwrap();
            assert_eq!(report.interrupted_count, 1);
            assert_eq!(report.records.len(), 1);
            assert_eq!(
                report.records[0].state,
                DurableLeaseState::InterruptedAfterRestart
            );
            assert_eq!(
                DecisionJournal
                    .list_page(&ledger, 0, 100)
                    .unwrap()
                    .events
                    .iter()
                    .filter(|event| event.payload.kind == JournalEventKind::LeaseInterrupted)
                    .count(),
                1
            );
            report
        };
        assert_eq!(first_report.interrupted_count, 1);

        let mut ledger = ExecutionLedger::open(&database).unwrap();
        let second_report = LeaseLifecycleJournal
            .reconcile_after_restart(&mut ledger)
            .unwrap();
        assert_eq!(second_report.interrupted_count, 0);
        assert_eq!(second_report.records.len(), 1);
        assert_eq!(
            second_report.records[0].state,
            DurableLeaseState::InterruptedAfterRestart
        );
        assert_eq!(
            DecisionJournal
                .list_page(&ledger, 0, 100)
                .unwrap()
                .events
                .iter()
                .filter(|event| event.payload.kind == JournalEventKind::LeaseInterrupted)
                .count(),
            1
        );
        assert!(matches!(
            LeaseLifecycleJournal.record_released(&mut ledger, "lease-restart-001"),
            Err(DurableLeaseJournalError::InvalidTransition { .. })
        ));
        ledger.verify_integrity().unwrap();
    }

    #[test]
    fn rejects_terminal_transition_without_a_grant() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        assert_eq!(
            LeaseLifecycleJournal.record_released(&mut ledger, "missing-lease"),
            Err(DurableLeaseJournalError::LeaseNotFound(
                "missing-lease".to_owned()
            ))
        );
    }

    #[test]
    fn rejects_duplicate_grant_and_renewal_after_release() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        let journal = LeaseLifecycleJournal;
        journal
            .record_granted(&mut ledger, "lease-terminal", None, cost(), Some(1000))
            .unwrap();
        journal
            .record_released(&mut ledger, "lease-terminal")
            .unwrap();
        assert!(matches!(
            journal.record_renewed(&mut ledger, "lease-terminal", 2000),
            Err(DurableLeaseJournalError::InvalidTransition { .. })
        ));
        assert!(matches!(
            journal.record_granted(&mut ledger, "lease-terminal", None, cost(), Some(1000)),
            Err(DurableLeaseJournalError::LeaseAlreadyRecorded(_))
        ));
    }
}
