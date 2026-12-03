// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use ba_core::connectome::{ConnectomeEvaluation, ErrorMetrics, PlasticityDecision};
use ba_core::developmental_memory::{
    DevelopmentalEpisode, DevelopmentalIdentityManifest, DevelopmentalPillar,
    DevelopmentalPillarReference, PillarMaturity,
};
use ba_kba_resource_bridge::{record_developmental_episode, DevelopmentalJournalError};
use kba_cognitive_runtime::{
    DecisionJournal, ExecutionLedger, JournalEventInput, JournalEventKind,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sequence = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ba-developmental-journal-{}-{nonce}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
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

fn identity() -> DevelopmentalIdentityManifest {
    DevelopmentalIdentityManifest {
        schema_version: 1,
        identity_id: "journal-test-organism".to_owned(),
        lineage_reference: "lineage:uninitialized".to_owned(),
        active_phenotype_snapshot_ref: "phenotype:active-v1".to_owned(),
        pillars: vec![
            DevelopmentalPillarReference {
                pillar: DevelopmentalPillar::NeuralDna,
                maturity: PillarMaturity::SpecificationOnly,
                revision: "contract-v0.1".to_owned(),
                source_ref: "docs/BA_DEVELOPMENTAL_SUBSTRATE_V0.1.md".to_owned(),
                validation_ref: None,
                content_sha256: None,
            },
            DevelopmentalPillarReference {
                pillar: DevelopmentalPillar::NeuralStem,
                maturity: PillarMaturity::SpecificationOnly,
                revision: "contract-v0.1".to_owned(),
                source_ref: "docs/BA_DEVELOPMENTAL_SUBSTRATE_V0.1.md".to_owned(),
                validation_ref: None,
                content_sha256: None,
            },
            DevelopmentalPillarReference {
                pillar: DevelopmentalPillar::Backbone,
                maturity: PillarMaturity::SpecificationOnly,
                revision: "roadmap-reference-v0.1".to_owned(),
                source_ref: "docs/BA_ROADMAP.md".to_owned(),
                validation_ref: None,
                content_sha256: None,
            },
        ],
    }
}

fn episode() -> DevelopmentalEpisode {
    DevelopmentalEpisode {
        episode_id: "developmental-episode-001".to_owned(),
        identity_id: "journal-test-organism".to_owned(),
        source_shadow_cycle_id: "shadow-cycle-accepted-001".to_owned(),
        adaptive_cycle_tick: 24,
        phenotype_snapshot_before: "phenotype:active-v1".to_owned(),
        phenotype_snapshot_candidate: "phenotype:candidate-v2".to_owned(),
        connectome_evaluation: ConnectomeEvaluation {
            base_revision: 4,
            candidate_revision: 5,
            training_case_count: 6,
            validation: ErrorMetrics {
                case_count: 3,
                mean_squared_error: 0.2,
                worst_case_squared_error: 0.4,
            },
            baseline: ErrorMetrics {
                case_count: 3,
                mean_squared_error: 0.5,
                worst_case_squared_error: 0.45,
            },
            mean_error_improvement: 0.3,
            worst_case_regression: -0.05,
            minimum_mean_error_improvement: 0.05,
            maximum_worst_case_regression: 0.02,
            decision: PlasticityDecision::AcceptedForReview,
        },
    }
}

#[test]
fn episode_is_recorded_only_after_persisted_accepted_shadow_source_and_integrity_verifies() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;

    // Put the accepted source beyond the first 100-event page to verify
    // the bridge searches with the Journal's bounded pagination contract.
    let source_events = (0..105)
        .map(|index| JournalEventInput {
            subject_id: format!("filler-{index}"),
            correlation_id: None,
            kind: JournalEventKind::ActionProposed,
            details: BTreeMap::new(),
        })
        .collect::<Vec<_>>();
    for batch in source_events.chunks(25) {
        journal.append_batch(&mut ledger, batch.to_vec()).unwrap();
    }
    journal
        .append(
            &mut ledger,
            JournalEventInput {
                subject_id: "shadow-cycle-accepted-001".to_owned(),
                correlation_id: Some("shadow-cycle-accepted-001".to_owned()),
                kind: JournalEventKind::AdaptationAccepted,
                details: BTreeMap::from([(
                    "reason".to_owned(),
                    "shadow_candidate_accepted".to_owned(),
                )]),
            },
        )
        .unwrap();
    journal
        .append(
            &mut ledger,
            JournalEventInput {
                subject_id: "shadow-cycle-accepted-001".to_owned(),
                correlation_id: Some("shadow-cycle-accepted-001".to_owned()),
                kind: JournalEventKind::AdaptationEvaluated,
                details: BTreeMap::from([
                    (
                        "record_type".to_owned(),
                        "integrated_adaptive_cycle".to_owned(),
                    ),
                    (
                        "source_kind".to_owned(),
                        "live_linux_shadow_report".to_owned(),
                    ),
                    (
                        "shadow_cycle_id".to_owned(),
                        "shadow-cycle-accepted-001".to_owned(),
                    ),
                    ("dt_ns".to_owned(), "1000000".to_owned()),
                    ("component_executor_invoked".to_owned(), "false".to_owned()),
                    ("host_resource_mutations".to_owned(), "none".to_owned()),
                ]),
            },
        )
        .unwrap();

    let mut identity_manifest = identity();
    let expected_digest = "a".repeat(64);
    identity_manifest.pillars[0].maturity = PillarMaturity::IndependentlyValidated;
    identity_manifest.pillars[0].content_sha256 = Some(expected_digest.clone());
    identity_manifest.pillars[0].validation_ref = Some("ci://run/123".to_owned());

    let receipt =
        record_developmental_episode(&mut ledger, &journal, &identity_manifest, &episode())
            .unwrap();

    assert_eq!(receipt.episode_id, "developmental-episode-001");
    assert!(receipt.integrated_cycle_sequence > 100);
    assert!(receipt.first_sequence > receipt.integrated_cycle_sequence);
    assert_eq!(receipt.last_sequence - receipt.first_sequence, 1);

    let recorded = journal
        .list_page(&ledger, receipt.first_sequence - 1, 10)
        .unwrap();
    assert_eq!(recorded.events.len(), 2);
    assert_eq!(
        recorded.events[0].payload.kind,
        JournalEventKind::AdaptationEvaluated
    );
    assert_eq!(
        recorded.events[1].payload.kind,
        JournalEventKind::AdaptationEvaluated
    );
    assert_eq!(
        recorded.events[0].payload.details.get("record_type"),
        Some(&"connectome_candidate_evaluated".to_owned())
    );
    assert_eq!(
        recorded.events[1].payload.details.get("record_type"),
        Some(&"developmental_episode_recorded".to_owned())
    );
    assert_eq!(
        recorded.events[1]
            .payload
            .details
            .get("active_phenotype_promoted"),
        Some(&"false".to_owned())
    );

    // The candidate event owns connectome metrics; the episode event owns
    // identity/snapshot provenance and remains within the Ledger metadata cap.
    assert_eq!(
        recorded.events[0]
            .payload
            .details
            .get("candidate_mean_squared_error"),
        Some(&"0.2".to_owned())
    );
    let episode_details = &recorded.events[1].payload.details;
    assert!(episode_details.len() <= 32);
    assert_eq!(
        episode_details.get("pillar_neuraldna_sha256"),
        Some(&expected_digest)
    );
    assert_eq!(
        episode_details.get("pillar_neuraldna_validation_ref"),
        Some(&"ci://run/123".to_owned())
    );
    assert!(!episode_details.keys().any(|key| key.contains("content")));

    // Developmental evidence is not an execution intent or receipt.
    assert!(ledger.list_events_page(0, 10).unwrap().events.is_empty());
    ledger.verify_integrity().unwrap();
}

#[test]
fn duplicate_episode_id_is_rejected_without_appending_a_second_batch() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    journal
        .append(
            &mut ledger,
            JournalEventInput {
                subject_id: "shadow-cycle-accepted-001".to_owned(),
                correlation_id: None,
                kind: JournalEventKind::AdaptationAccepted,
                details: BTreeMap::from([(
                    "reason".to_owned(),
                    "shadow_candidate_accepted".to_owned(),
                )]),
            },
        )
        .unwrap();
    journal
        .append(
            &mut ledger,
            JournalEventInput {
                subject_id: "shadow-cycle-accepted-001".to_owned(),
                correlation_id: Some("shadow-cycle-accepted-001".to_owned()),
                kind: JournalEventKind::AdaptationEvaluated,
                details: BTreeMap::from([
                    (
                        "record_type".to_owned(),
                        "integrated_adaptive_cycle".to_owned(),
                    ),
                    (
                        "source_kind".to_owned(),
                        "live_linux_shadow_report".to_owned(),
                    ),
                    (
                        "shadow_cycle_id".to_owned(),
                        "shadow-cycle-accepted-001".to_owned(),
                    ),
                    ("dt_ns".to_owned(), "1000000".to_owned()),
                    ("component_executor_invoked".to_owned(), "false".to_owned()),
                    ("host_resource_mutations".to_owned(), "none".to_owned()),
                ]),
            },
        )
        .unwrap();

    let identity = identity();
    let episode = episode();
    record_developmental_episode(&mut ledger, &journal, &identity, &episode).unwrap();
    let count_before = journal.list_page(&ledger, 0, 100).unwrap().events.len();

    assert_eq!(
        record_developmental_episode(&mut ledger, &journal, &identity, &episode),
        Err(DevelopmentalJournalError::DuplicateEpisode(
            "developmental-episode-001".to_owned()
        ))
    );
    assert_eq!(
        journal.list_page(&ledger, 0, 100).unwrap().events.len(),
        count_before
    );
    ledger.verify_integrity().unwrap();
}

#[test]
fn episode_without_integrated_cycle_receipt_is_not_persisted() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    journal
        .append(
            &mut ledger,
            JournalEventInput {
                subject_id: "shadow-cycle-accepted-001".to_owned(),
                correlation_id: None,
                kind: JournalEventKind::AdaptationAccepted,
                details: BTreeMap::from([(
                    "reason".to_owned(),
                    "shadow_candidate_accepted".to_owned(),
                )]),
            },
        )
        .unwrap();

    assert_eq!(
        record_developmental_episode(&mut ledger, &journal, &identity(), &episode()),
        Err(DevelopmentalJournalError::IntegratedAdaptiveCycleMissing(
            "shadow-cycle-accepted-001".to_owned()
        ))
    );
    assert_eq!(journal.list_page(&ledger, 0, 10).unwrap().events.len(), 1);
    ledger.verify_integrity().unwrap();
}

#[test]
fn episode_without_an_accepted_shadow_source_is_not_persisted() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;

    let result = record_developmental_episode(&mut ledger, &journal, &identity(), &episode());

    assert_eq!(
        result,
        Err(DevelopmentalJournalError::AcceptedShadowCycleMissing(
            "shadow-cycle-accepted-001".to_owned()
        ))
    );
    assert!(journal.list_page(&ledger, 0, 10).unwrap().events.is_empty());
    ledger.verify_integrity().unwrap();
}

#[test]
fn episode_from_another_active_phenotype_is_rejected_before_append() {
    let directory = TestDirectory::new();
    let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
    let journal = DecisionJournal;
    journal
        .append(
            &mut ledger,
            JournalEventInput {
                subject_id: "shadow-cycle-accepted-001".to_owned(),
                correlation_id: None,
                kind: JournalEventKind::AdaptationAccepted,
                details: BTreeMap::from([(
                    "reason".to_owned(),
                    "shadow_candidate_accepted".to_owned(),
                )]),
            },
        )
        .unwrap();

    let mut wrong = episode();
    wrong.phenotype_snapshot_before = "phenotype:other".to_owned();
    let result = record_developmental_episode(&mut ledger, &journal, &identity(), &wrong);

    assert_eq!(result, Err(DevelopmentalJournalError::IdentityMismatch));
    assert_eq!(journal.list_page(&ledger, 0, 10).unwrap().events.len(), 1);
    ledger.verify_integrity().unwrap();
}
