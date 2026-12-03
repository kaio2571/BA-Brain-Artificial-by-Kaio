// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only reconciliation of the developmental snapshot archive and Journal.
//!
//! The report never repairs, deletes, rewrites or replays anything. A successful
//! Ledger hash check is reported separately from cross-domain reconciliation.

use crate::execution_ledger::{
    DomainSnapshot, ExecutionLedger, MAX_DOMAIN_SNAPSHOT_PAGE_SIZE, MAX_LEDGER_PAGE_SIZE,
};
use crate::journal::{DecisionJournal, JournalEventKind};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotReconciliationKind {
    Consistent,
    MissingSnapshot,
    OrphanSnapshot,
    DuplicateCommitEvent,
    CorrelationMismatch,
    MetadataMismatch,
    ParentMissing,
    ParentIdentityMismatch,
    LedgerIntegrityFailure,
    ReadFailure,
    IntegrityNotVerified,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotReconciliationFinding {
    pub kind: SnapshotReconciliationKind,
    pub snapshot_id: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotReconciliationReport {
    pub ledger_integrity_verified: bool,
    pub scanned_snapshots: usize,
    pub scanned_journal_events: usize,
    pub findings: Vec<SnapshotReconciliationFinding>,
}

impl SnapshotReconciliationReport {
    pub fn consistent_snapshots(&self) -> usize {
        self.findings
            .iter()
            .filter(|finding| finding.kind == SnapshotReconciliationKind::Consistent)
            .count()
    }

    pub fn has_inconsistencies(&self) -> bool {
        self.findings.iter().any(|finding| {
            !matches!(
                finding.kind,
                SnapshotReconciliationKind::Consistent
            )
        })
    }
}

/// Compare archive rows with Journal commit events using bounded keyset pages.
///
/// Integrity failure does not stop diagnosis, but it prevents a snapshot from
/// being reported as Consistent. Read APIs independently validate snapshot
/// payload digests and fail closed if a row cannot be trusted.
pub fn reconcile_domain_snapshots(
    ledger: &ExecutionLedger,
) -> SnapshotReconciliationReport {
    let mut report = SnapshotReconciliationReport {
        ledger_integrity_verified: ledger.verify_integrity().is_ok(),
        scanned_snapshots: 0,
        scanned_journal_events: 0,
        findings: Vec::new(),
    };
    if !report.ledger_integrity_verified {
        let detail = ledger
            .verify_integrity()
            .err()
            .map(|error| error.to_string())
            .unwrap_or_else(|| "Ledger integrity could not be established".to_owned());
        report.findings.push(SnapshotReconciliationFinding {
            kind: SnapshotReconciliationKind::LedgerIntegrityFailure,
            snapshot_id: None,
            detail,
        });
    }

    let mut snapshots = BTreeMap::<String, DomainSnapshot>::new();
    let mut snapshot_cursor = 0_i64;
    loop {
        match ledger.list_domain_snapshots_page(snapshot_cursor, MAX_DOMAIN_SNAPSHOT_PAGE_SIZE) {
            Ok(page) => {
                for snapshot in page.snapshots {
                    report.scanned_snapshots += 1;
                    snapshots.insert(snapshot.snapshot_id.clone(), snapshot);
                }
                match page.next_after_sequence {
                    Some(next) => snapshot_cursor = next,
                    None => break,
                }
            }
            Err(error) => {
                report.findings.push(SnapshotReconciliationFinding {
                    kind: SnapshotReconciliationKind::ReadFailure,
                    snapshot_id: None,
                    detail: format!("snapshot archive read failed: {error}"),
                });
                break;
            }
        }
    }

    let mut commits = BTreeMap::<String, Vec<crate::journal::JournalEvent>>::new();
    let mut journal_cursor = 0_i64;
    let mut journal_read_complete = true;
    loop {
        match DecisionJournal.list_page(ledger, journal_cursor, MAX_LEDGER_PAGE_SIZE) {
            Ok(page) => {
                report.scanned_journal_events += page.events.len();
                for event in page.events {
                    if event.payload.kind == JournalEventKind::DomainSnapshotCommitted {
                        commits
                            .entry(event.payload.subject_id.clone())
                            .or_default()
                            .push(event);
                    }
                }
                match page.next_after_sequence {
                    Some(next) => journal_cursor = next,
                    None => break,
                }
            }
            Err(error) => {
                journal_read_complete = false;
                report.findings.push(SnapshotReconciliationFinding {
                    kind: SnapshotReconciliationKind::ReadFailure,
                    snapshot_id: None,
                    detail: format!("Journal read failed: {error}"),
                });
                break;
            }
        }
    }

    for (snapshot_id, events) in &commits {
        if !snapshots.contains_key(snapshot_id) {
            report.findings.push(SnapshotReconciliationFinding {
                kind: SnapshotReconciliationKind::MissingSnapshot,
                snapshot_id: Some(snapshot_id.clone()),
                detail: format!(
                    "{} Journal commit event(s) reference no archive row",
                    events.len()
                ),
            });
        }
    }

    for snapshot in snapshots.values() {
        let events = commits.get(&snapshot.snapshot_id);
        let Some(events) = events else {
            report.findings.push(SnapshotReconciliationFinding {
                kind: SnapshotReconciliationKind::OrphanSnapshot,
                snapshot_id: Some(snapshot.snapshot_id.clone()),
                detail: "archive row has no DomainSnapshotCommitted Journal event".to_owned(),
            });
            continue;
        };

        let mut has_issue = false;
        if events.len() != 1 {
            has_issue = true;
            report.findings.push(SnapshotReconciliationFinding {
                kind: SnapshotReconciliationKind::DuplicateCommitEvent,
                snapshot_id: Some(snapshot.snapshot_id.clone()),
                detail: format!("expected exactly one commit event, found {}", events.len()),
            });
        }
        for event in events {
            let payload = &event.payload;
            if payload.correlation_id.as_deref() != Some(snapshot.snapshot_id.as_str()) {
                has_issue = true;
                report.findings.push(SnapshotReconciliationFinding {
                    kind: SnapshotReconciliationKind::CorrelationMismatch,
                    snapshot_id: Some(snapshot.snapshot_id.clone()),
                    detail: format!(
                        "Journal sequence {} correlation_id does not match snapshot_id",
                        event.sequence
                    ),
                });
            }
            let details = &payload.details;
            let metadata_matches = details
                .get("artifact_kind")
                .map_or(true, |value| value == &snapshot.artifact_kind)
                && details
                    .get("organism_id")
                    .map_or(true, |value| value == &snapshot.organism_id)
                && details
                    .get("schema_version")
                    .map_or(true, |value| value == &snapshot.schema_version.to_string());
            if !metadata_matches {
                has_issue = true;
                report.findings.push(SnapshotReconciliationFinding {
                    kind: SnapshotReconciliationKind::MetadataMismatch,
                    snapshot_id: Some(snapshot.snapshot_id.clone()),
                    detail: format!(
                        "Journal metadata differs from archive envelope at sequence {}",
                        event.sequence
                    ),
                });
            }
        }

        if let Some(parent_id) = &snapshot.parent_snapshot_id {
            match snapshots.get(parent_id) {
                None => {
                    has_issue = true;
                    report.findings.push(SnapshotReconciliationFinding {
                        kind: SnapshotReconciliationKind::ParentMissing,
                        snapshot_id: Some(snapshot.snapshot_id.clone()),
                        detail: format!("parent snapshot {parent_id} is absent"),
                    });
                }
                Some(parent) if parent.organism_id != snapshot.organism_id => {
                    has_issue = true;
                    report.findings.push(SnapshotReconciliationFinding {
                        kind: SnapshotReconciliationKind::ParentIdentityMismatch,
                        snapshot_id: Some(snapshot.snapshot_id.clone()),
                        detail: format!("parent snapshot {parent_id} belongs to another organism"),
                    });
                }
                Some(_) => {}
            }
        }

        if !has_issue {
            if report.ledger_integrity_verified && journal_read_complete {
                report.findings.push(SnapshotReconciliationFinding {
                    kind: SnapshotReconciliationKind::Consistent,
                    snapshot_id: Some(snapshot.snapshot_id.clone()),
                    detail: "archive row, digest, hash chain and Journal commit reference agree"
                        .to_owned(),
                });
            } else {
                report.findings.push(SnapshotReconciliationFinding {
                    kind: SnapshotReconciliationKind::IntegrityNotVerified,
                    snapshot_id: Some(snapshot.snapshot_id.clone()),
                    detail: "cross-reference matches but full Ledger/Journal integrity is unverified"
                        .to_owned(),
                });
            }
        }
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DomainSnapshotInput, JournalEventInput};
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(1);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let id = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "kba-snapshot-reconcile-{}-{id}",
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
            self.0.join("ledger.sqlite3")
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn store_snapshot(ledger: &mut ExecutionLedger, snapshot_id: &str) {
        let mut details = BTreeMap::new();
        details.insert("artifact_kind".to_owned(), "test_snapshot".to_owned());
        details.insert("organism_id".to_owned(), "organism-1".to_owned());
        details.insert("schema_version".to_owned(), "1".to_owned());
        ledger
            .store_domain_snapshot_with_journal_events(
                DomainSnapshotInput {
                    snapshot_id: snapshot_id.to_owned(),
                    organism_id: "organism-1".to_owned(),
                    domain: "test_domain".to_owned(),
                    artifact_kind: "test_snapshot".to_owned(),
                    schema_version: 1,
                    source_revision: "test-revision".to_owned(),
                    parent_snapshot_id: None,
                    payload: b"bounded-test-payload".to_vec(),
                },
                vec![JournalEventInput {
                    subject_id: snapshot_id.to_owned(),
                    correlation_id: Some(snapshot_id.to_owned()),
                    kind: JournalEventKind::DomainSnapshotCommitted,
                    details,
                }],
            )
            .unwrap();
    }

    #[test]
    fn reports_verified_archive_and_journal_pair_as_consistent() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        store_snapshot(&mut ledger, "snapshot-1");
        let report = reconcile_domain_snapshots(&ledger);
        assert!(report.ledger_integrity_verified);
        assert_eq!(report.scanned_snapshots, 1);
        assert_eq!(report.consistent_snapshots(), 1);
        assert!(!report.has_inconsistencies());
    }

    #[test]
    fn reports_journal_commit_without_snapshot() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        DecisionJournal
            .append(
                &mut ledger,
                JournalEventInput {
                    subject_id: "missing-snapshot".to_owned(),
                    correlation_id: Some("missing-snapshot".to_owned()),
                    kind: JournalEventKind::DomainSnapshotCommitted,
                    details: BTreeMap::new(),
                },
            )
            .unwrap();
        let report = reconcile_domain_snapshots(&ledger);
        assert!(report.findings.iter().any(|finding| {
            finding.kind == SnapshotReconciliationKind::MissingSnapshot
                && finding.snapshot_id.as_deref() == Some("missing-snapshot")
        }));
        assert_eq!(report.consistent_snapshots(), 0);
    }

    #[test]
    fn reports_duplicate_commit_events_without_mutating_the_archive() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        store_snapshot(&mut ledger, "snapshot-duplicate");
        DecisionJournal
            .append(
                &mut ledger,
                JournalEventInput {
                    subject_id: "snapshot-duplicate".to_owned(),
                    correlation_id: Some("snapshot-duplicate".to_owned()),
                    kind: JournalEventKind::DomainSnapshotCommitted,
                    details: BTreeMap::new(),
                },
            )
            .unwrap();
        let before = ledger.get_domain_snapshot("snapshot-duplicate").unwrap();
        let report = reconcile_domain_snapshots(&ledger);
        let after = ledger.get_domain_snapshot("snapshot-duplicate").unwrap();
        assert_eq!(before, after);
        assert!(report.findings.iter().any(|finding| {
            finding.kind == SnapshotReconciliationKind::DuplicateCommitEvent
        }));
    }
}
