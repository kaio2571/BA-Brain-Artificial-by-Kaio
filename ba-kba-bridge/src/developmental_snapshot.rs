// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Durable, versioned snapshots for the BA developmental substrate.
//!
//! This adapter serializes validated BA Core state into deterministic DTOs and
//! stores them through K.BA's opaque snapshot archive. BA Core remains unaware
//! of K.BA/SQLite. A manifest is committed last and is the publication point
//! for one coherent capture; earlier artifacts remain immutable if a later
//! write fails and are reported to the caller as unreferenced partial commits.

use ba_core::connectome::{
    Connectome, ConnectomeCandidate, ConnectomeEvaluation, ConnectomeNode, ConnectomeNodeRole,
    ErrorMetrics, PlasticityDecision, Synapse,
};
use ba_core::developmental_memory::{
    DevelopmentalEpisode, DevelopmentalIdentityManifest, DevelopmentalMemory, DevelopmentalPillar,
    DevelopmentalPillarReference, PillarMaturity,
};
use ba_core::integrated_adaptive_loop::AdaptivePhenotype;
use kba_cognitive_runtime::{
    DecisionJournal, DomainSnapshotInput, DomainSnapshotReceipt, ExecutionLedger,
    JournalEventInput, JournalEventKind, MAX_DOMAIN_SNAPSHOT_BYTES,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter};

const SNAPSHOT_SCHEMA_VERSION: u16 = 1;
const ORGANISM_MANIFEST_SCHEMA_WITH_ENVIRONMENT: u16 = 2;
const MAX_CAPTURE_ID_LENGTH: usize = 100;
const MAX_ORGANISM_CAPTURE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrganismStateArchiveError {
    InvalidCaptureId,
    CapturePayloadTooLarge {
        bytes: usize,
        limit: usize,
    },
    InvalidIdentity(String),
    InvalidConnectome(String),
    InvalidMemoryEpisode(String),
    InvalidPhenotype(String),
    InvalidCandidate(String),
    MissingEpisodeJournalRecord(String),
    InvalidParentManifest(String),
    InvalidEnvironmentalSeriesSnapshot(String),
    Serialization(String),
    Archive {
        artifact_kind: String,
        committed_snapshots: Vec<DomainSnapshotReceipt>,
        message: String,
    },
}

impl Display for OrganismStateArchiveError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for OrganismStateArchiveError {}

/// Inputs for one immutable organism-state capture.
///
/// `capture_id` must be globally unique across the Archive. Retrying the same
/// capture ID with the same state is idempotent; changed state conflicts.
pub struct OrganismStateCapture<'a> {
    pub capture_id: &'a str,
    pub memory: &'a DevelopmentalMemory,
    pub connectome: &'a Connectome,
    pub candidate: Option<&'a ConnectomeCandidate>,
    pub phenotypes: &'a [AdaptivePhenotype],
    pub parent_manifest_snapshot_id: Option<&'a str>,
}

/// Receipts for each domain snapshot and the final manifest.
///
/// The manifest is written last. Its presence means all required domain
/// snapshots were committed and referenced by this capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrganismStateArchiveReceipt {
    pub capture_id: String,
    pub identity: DomainSnapshotReceipt,
    pub memory: DomainSnapshotReceipt,
    pub connectome: DomainSnapshotReceipt,
    pub candidate_connectome: Option<DomainSnapshotReceipt>,
    pub phenotype: DomainSnapshotReceipt,
    pub manifest: DomainSnapshotReceipt,
}

pub fn persist_organism_state(
    ledger: &mut ExecutionLedger,
    capture: OrganismStateCapture<'_>,
) -> Result<OrganismStateArchiveReceipt, OrganismStateArchiveError> {
    persist_organism_state_inner(ledger, capture, None)
}

/// Persist an organism capture linked to a previously committed EnvironmentalSeries
/// snapshot for the same organism. Only the manifest moves to schema v2; existing
/// developmental artefacts and environmental archive remain schema v1.
pub fn persist_organism_state_with_environment(
    ledger: &mut ExecutionLedger,
    capture: OrganismStateCapture<'_>,
    environmental_series_snapshot_id: &str,
) -> Result<OrganismStateArchiveReceipt, OrganismStateArchiveError> {
    persist_organism_state_inner(ledger, capture, Some(environmental_series_snapshot_id))
}

fn persist_organism_state_inner(
    ledger: &mut ExecutionLedger,
    capture: OrganismStateCapture<'_>,
    environmental_series_snapshot_id: Option<&str>,
) -> Result<OrganismStateArchiveReceipt, OrganismStateArchiveError> {
    if !valid_capture_id(capture.capture_id) {
        return Err(OrganismStateArchiveError::InvalidCaptureId);
    }
    let identity = capture.memory.identity();
    identity
        .validate()
        .map_err(|error| OrganismStateArchiveError::InvalidIdentity(error.to_string()))?;
    capture
        .connectome
        .validate()
        .map_err(|error| OrganismStateArchiveError::InvalidConnectome(error.to_string()))?;

    let mut phenotype_ids = BTreeSet::new();
    if capture.phenotypes.is_empty() {
        return Err(OrganismStateArchiveError::InvalidPhenotype(
            "empty phenotype set".to_owned(),
        ));
    }
    for phenotype in capture.phenotypes {
        phenotype
            .validate()
            .map_err(|error| OrganismStateArchiveError::InvalidPhenotype(error.to_string()))?;
        if !phenotype_ids.insert(phenotype.region_id) {
            return Err(OrganismStateArchiveError::InvalidPhenotype(format!(
                "duplicate region {}",
                phenotype.region_id
            )));
        }
    }

    for episode in capture.memory.episodes() {
        episode
            .validate()
            .map_err(|error| OrganismStateArchiveError::InvalidMemoryEpisode(error.to_string()))?;
        if episode.identity_id != identity.identity_id
            || episode.phenotype_snapshot_before != identity.active_phenotype_snapshot_ref
        {
            return Err(OrganismStateArchiveError::InvalidMemoryEpisode(
                episode.episode_id.clone(),
            ));
        }
    }

    if let Some(candidate) = capture.candidate {
        candidate
            .connectome()
            .validate()
            .map_err(|error| OrganismStateArchiveError::InvalidCandidate(error.to_string()))?;
        if candidate.base_snapshot() != capture.connectome
            || candidate.base_revision() != capture.connectome.revision
            || candidate.candidate_revision() != candidate.connectome().revision
            || candidate.training_case_count() == 0
        {
            return Err(OrganismStateArchiveError::InvalidCandidate(
                "candidate does not descend from the exact supplied active Connectome".to_owned(),
            ));
        }
    }

    ledger
        .verify_integrity()
        .map_err(|error| archive_error("preflight", Vec::new(), error))?;
    validate_episode_journal_provenance(ledger, capture.memory)?;

    let environmental_series_reference = match environmental_series_snapshot_id {
        Some(snapshot_id) => {
            let snapshot = ledger
                .get_domain_snapshot(snapshot_id)
                .map_err(|error| {
                    OrganismStateArchiveError::InvalidEnvironmentalSeriesSnapshot(error.to_string())
                })?
                .ok_or_else(|| {
                    OrganismStateArchiveError::InvalidEnvironmentalSeriesSnapshot(
                        "snapshot does not exist".to_owned(),
                    )
                })?;
            if snapshot.organism_id != identity.identity_id
                || snapshot.domain != "environment"
                || snapshot.artifact_kind != "environmental_series"
                || snapshot.schema_version != SNAPSHOT_SCHEMA_VERSION
            {
                return Err(
                    OrganismStateArchiveError::InvalidEnvironmentalSeriesSnapshot(
                        "snapshot envelope does not match this organism's EnvironmentalSeries v1"
                            .to_owned(),
                    ),
                );
            }
            crate::environmental_archive::restore_environmental_series(ledger, snapshot_id)
                .map_err(|error| {
                    OrganismStateArchiveError::InvalidEnvironmentalSeriesSnapshot(error.to_string())
                })?;
            Some(snapshot_reference(&snapshot))
        }
        None => None,
    };
    let manifest_schema_version = if environmental_series_reference.is_some() {
        ORGANISM_MANIFEST_SCHEMA_WITH_ENVIRONMENT
    } else {
        SNAPSHOT_SCHEMA_VERSION
    };

    let parent_manifest = match capture.parent_manifest_snapshot_id {
        Some(parent_id) => {
            let parent = ledger
                .get_domain_snapshot(parent_id)
                .map_err(|error| {
                    OrganismStateArchiveError::InvalidParentManifest(error.to_string())
                })?
                .ok_or_else(|| {
                    OrganismStateArchiveError::InvalidParentManifest(
                        "parent snapshot does not exist".to_owned(),
                    )
                })?;
            if parent.organism_id != identity.identity_id
                || parent.domain != "organism"
                || parent.artifact_kind != "organism_state_manifest"
                || !matches!(
                    parent.schema_version,
                    SNAPSHOT_SCHEMA_VERSION | ORGANISM_MANIFEST_SCHEMA_WITH_ENVIRONMENT
                )
            {
                return Err(OrganismStateArchiveError::InvalidParentManifest(
                    "parent is not a compatible manifest for this organism".to_owned(),
                ));
            }
            let parent_value: Value = serde_json::from_slice(&parent.payload).map_err(|error| {
                OrganismStateArchiveError::InvalidParentManifest(error.to_string())
            })?;
            if parent_value["schema_version"].as_u64() != Some(u64::from(parent.schema_version))
                || parent_value["organism_id"].as_str() != Some(identity.identity_id.as_str())
            {
                return Err(OrganismStateArchiveError::InvalidParentManifest(
                    "parent manifest payload identity/schema mismatch".to_owned(),
                ));
            }
            Some(snapshot_reference(&parent))
        }
        None => None,
    };

    // Serialize every domain payload before the first write. A codec failure
    // therefore cannot leave a partial set of immutable snapshots.
    let identity_payload = serde_json::to_vec(&identity_json(identity))
        .map_err(|error| OrganismStateArchiveError::Serialization(error.to_string()))?;
    let memory_payload = serde_json::to_vec(&memory_json(capture.memory))
        .map_err(|error| OrganismStateArchiveError::Serialization(error.to_string()))?;
    let connectome_payload = serde_json::to_vec(&connectome_json(capture.connectome))
        .map_err(|error| OrganismStateArchiveError::Serialization(error.to_string()))?;
    let candidate_payload = capture
        .candidate
        .map(|candidate| serde_json::to_vec(&candidate_json(candidate)))
        .transpose()
        .map_err(|error| OrganismStateArchiveError::Serialization(error.to_string()))?;
    let phenotype_payload = serde_json::to_vec(&phenotype_json(
        identity.active_phenotype_snapshot_ref.as_str(),
        capture.phenotypes,
    ))
    .map_err(|error| OrganismStateArchiveError::Serialization(error.to_string()))?;
    let payload_sizes = [
        identity_payload.len(),
        memory_payload.len(),
        connectome_payload.len(),
        candidate_payload
            .as_ref()
            .map_or(0, |payload| payload.len()),
        phenotype_payload.len(),
    ];
    if let Some(bytes) = payload_sizes
        .iter()
        .copied()
        .find(|bytes| *bytes > MAX_DOMAIN_SNAPSHOT_BYTES)
    {
        return Err(OrganismStateArchiveError::CapturePayloadTooLarge {
            bytes,
            limit: MAX_DOMAIN_SNAPSHOT_BYTES,
        });
    }
    let capture_bytes = payload_sizes
        .iter()
        .copied()
        .fold(0_usize, usize::saturating_add);
    if capture_bytes > MAX_ORGANISM_CAPTURE_BYTES {
        return Err(OrganismStateArchiveError::CapturePayloadTooLarge {
            bytes: capture_bytes,
            limit: MAX_ORGANISM_CAPTURE_BYTES,
        });
    }

    let mut committed = Vec::new();
    let capture_id = capture.capture_id;
    let identity_receipt = store_artifact(
        ledger,
        ArtifactWrite {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            organism_id: identity.identity_id.as_str(),
            capture_id,
            suffix: "identity",
            domain: "developmental_identity",
            artifact_kind: "identity_manifest",
            payload: identity_payload,
            parent_snapshot_id: None,
        },
        &mut committed,
    )?;
    let memory_receipt = store_artifact(
        ledger,
        ArtifactWrite {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            organism_id: identity.identity_id.as_str(),
            capture_id,
            suffix: "memory",
            domain: "developmental_memory",
            artifact_kind: "memory_episodes",
            payload: memory_payload,
            parent_snapshot_id: None,
        },
        &mut committed,
    )?;
    let connectome_receipt = store_artifact(
        ledger,
        ArtifactWrite {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            organism_id: identity.identity_id.as_str(),
            capture_id,
            suffix: "connectome",
            domain: "connectome",
            artifact_kind: "connectome_graph",
            payload: connectome_payload,
            parent_snapshot_id: None,
        },
        &mut committed,
    )?;
    let candidate_receipt = if let Some(payload) = candidate_payload {
        Some(store_artifact(
            ledger,
            ArtifactWrite {
                schema_version: SNAPSHOT_SCHEMA_VERSION,
                organism_id: identity.identity_id.as_str(),
                capture_id,
                suffix: "candidate-connectome",
                domain: "connectome",
                artifact_kind: "connectome_candidate",
                payload,
                parent_snapshot_id: None,
            },
            &mut committed,
        )?)
    } else {
        None
    };
    let phenotype_receipt = store_artifact(
        ledger,
        ArtifactWrite {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            organism_id: identity.identity_id.as_str(),
            capture_id,
            suffix: "phenotype",
            domain: "phenotype",
            artifact_kind: "adaptive_phenotype",
            payload: phenotype_payload,
            parent_snapshot_id: None,
        },
        &mut committed,
    )?;

    let mut manifest = json!({
        "schema_version": manifest_schema_version,
        "organism_id": identity.identity_id,
        "capture_id": capture_id,
        "parent_manifest": parent_manifest,
        "identity": receipt_json(&identity_receipt),
        "developmental_memory": receipt_json(&memory_receipt),
        "connectome": receipt_json(&connectome_receipt),
        "candidate_connectome": candidate_receipt.as_ref().map(receipt_json),
        "candidate_connectome_base": candidate_receipt
            .as_ref()
            .map(|_| receipt_json(&connectome_receipt)),
        "phenotype": receipt_json(&phenotype_receipt),
        "body_topology": Value::Null,
        "environment_state": Value::Null,
        "metabolic_state": Value::Null,
        "temporal_evidence": Value::Null,
        "pillar_maturity": pillar_maturity_json(identity),
        "active_phenotype_promoted": false,
        "hereditary_state_mutated": false,
        "runtime_execution": false,
        "host_resource_mutations": "none",
        "capture_scope": "developmental_connectome_phenotype"
    });
    if let Some(reference) = environmental_series_reference {
        manifest["environmental_series"] = json!(reference);
    }
    let manifest_payload = serde_json::to_vec(&manifest)
        .map_err(|error| archive_error("organism_state_manifest", committed.clone(), error))?;
    let manifest_receipt = store_artifact(
        ledger,
        ArtifactWrite {
            schema_version: manifest_schema_version,
            organism_id: identity.identity_id.as_str(),
            capture_id,
            suffix: "organism-manifest",
            domain: "organism",
            artifact_kind: "organism_state_manifest",
            payload: manifest_payload,
            parent_snapshot_id: capture.parent_manifest_snapshot_id,
        },
        &mut committed,
    )?;

    ledger
        .verify_integrity()
        .map_err(|error| archive_error("post_commit_integrity", committed.clone(), error))?;

    Ok(OrganismStateArchiveReceipt {
        capture_id: capture_id.to_owned(),
        identity: identity_receipt,
        memory: memory_receipt,
        connectome: connectome_receipt,
        candidate_connectome: candidate_receipt,
        phenotype: phenotype_receipt,
        manifest: manifest_receipt,
    })
}

struct ArtifactWrite<'a> {
    schema_version: u16,
    organism_id: &'a str,
    capture_id: &'a str,
    suffix: &'a str,
    domain: &'a str,
    artifact_kind: &'a str,
    payload: Vec<u8>,
    parent_snapshot_id: Option<&'a str>,
}

fn store_artifact(
    ledger: &mut ExecutionLedger,
    write: ArtifactWrite<'_>,
    committed: &mut Vec<DomainSnapshotReceipt>,
) -> Result<DomainSnapshotReceipt, OrganismStateArchiveError> {
    let snapshot_id = format!("{}-{}", write.capture_id, write.suffix);
    let mut details = BTreeMap::new();
    details.insert(
        "record_type".to_owned(),
        "organism_state_snapshot_committed".to_owned(),
    );
    details.insert("capture_id".to_owned(), write.capture_id.to_owned());
    details.insert("artifact_kind".to_owned(), write.artifact_kind.to_owned());
    details.insert("organism_id".to_owned(), write.organism_id.to_owned());
    details.insert(
        "schema_version".to_owned(),
        write.schema_version.to_string(),
    );
    let event = JournalEventInput {
        subject_id: snapshot_id.clone(),
        correlation_id: Some(snapshot_id.clone()),
        kind: JournalEventKind::DomainSnapshotCommitted,
        details,
    };
    let input = DomainSnapshotInput {
        snapshot_id,
        organism_id: write.organism_id.to_owned(),
        domain: write.domain.to_owned(),
        artifact_kind: write.artifact_kind.to_owned(),
        schema_version: write.schema_version,
        source_revision: write.capture_id.to_owned(),
        parent_snapshot_id: write.parent_snapshot_id.map(str::to_owned),
        payload: write.payload,
    };
    match ledger.store_domain_snapshot_with_journal_events(input, vec![event]) {
        Ok(receipt) => {
            committed.push(receipt.clone());
            Ok(receipt)
        }
        Err(error) => Err(archive_error(write.artifact_kind, committed.clone(), error)),
    }
}

fn validate_episode_journal_provenance(
    ledger: &ExecutionLedger,
    memory: &DevelopmentalMemory,
) -> Result<(), OrganismStateArchiveError> {
    if memory.episodes().is_empty() {
        return Ok(());
    }
    let mut accepted_cycles = BTreeMap::new();
    let mut integrated_cycles = BTreeMap::new();
    let mut candidate_episodes = BTreeMap::new();
    let mut recorded_episodes = BTreeMap::new();
    let journal = DecisionJournal;
    let mut after_sequence = 0_i64;
    loop {
        let page = journal
            .list_page(ledger, after_sequence, 100)
            .map_err(|error| archive_error("journal_provenance", Vec::new(), error))?;
        for event in &page.events {
            if event.payload.kind == JournalEventKind::AdaptationAccepted
                && event.payload.details.get("reason").map(String::as_str)
                    == Some("shadow_candidate_accepted")
            {
                accepted_cycles
                    .entry(event.payload.subject_id.clone())
                    .or_insert(event.sequence);
            }
            if event.payload.kind == JournalEventKind::AdaptationEvaluated
                && event.payload.details.get("record_type").map(String::as_str)
                    == Some("integrated_adaptive_cycle")
                && event
                    .payload
                    .details
                    .get("shadow_cycle_id")
                    .map(String::as_str)
                    == Some(event.payload.subject_id.as_str())
                && event.payload.details.get("source_kind").map(String::as_str)
                    == Some("live_linux_shadow_report")
                && event
                    .payload
                    .details
                    .get("component_executor_invoked")
                    .map(String::as_str)
                    == Some("false")
                && event
                    .payload
                    .details
                    .get("host_resource_mutations")
                    .map(String::as_str)
                    == Some("none")
                && event
                    .payload
                    .details
                    .get("dt_ns")
                    .and_then(|value| value.parse::<u128>().ok())
                    .map_or(false, |dt_ns| dt_ns > 0)
            {
                integrated_cycles
                    .entry(event.payload.subject_id.clone())
                    .or_insert(event.sequence);
            }
            if event.payload.kind == JournalEventKind::AdaptationEvaluated {
                match event.payload.details.get("record_type").map(String::as_str) {
                    Some("connectome_candidate_evaluated") => {
                        candidate_episodes
                            .entry(event.payload.subject_id.clone())
                            .or_insert(event.sequence);
                    }
                    Some("developmental_episode_recorded") => {
                        recorded_episodes
                            .entry(event.payload.subject_id.clone())
                            .or_insert(event.sequence);
                    }
                    _ => {}
                }
            }
        }
        match page.next_after_sequence {
            Some(next) => after_sequence = next,
            None => break,
        }
    }

    for episode in memory.episodes() {
        let accepted = accepted_cycles.get(&episode.source_shadow_cycle_id);
        let integrated = integrated_cycles.get(&episode.source_shadow_cycle_id);
        let candidate = candidate_episodes.get(&episode.episode_id);
        let recorded = recorded_episodes.get(&episode.episode_id);
        if accepted
            .zip(integrated)
            .map_or(true, |(accepted, integrated)| accepted >= integrated)
            || integrated
                .zip(candidate)
                .map_or(true, |(integrated, candidate)| integrated >= candidate)
            || candidate
                .zip(recorded)
                .map_or(true, |(candidate, recorded)| candidate >= recorded)
        {
            return Err(OrganismStateArchiveError::MissingEpisodeJournalRecord(
                episode.episode_id.clone(),
            ));
        }
    }
    Ok(())
}

fn identity_json(identity: &DevelopmentalIdentityManifest) -> Value {
    let mut pillars = identity.pillars.iter().collect::<Vec<_>>();
    pillars.sort_by_key(|reference| reference.pillar);
    json!({
        "schema_version": identity.schema_version,
        "identity_id": identity.identity_id,
        "lineage_reference": identity.lineage_reference,
        "active_phenotype_snapshot_ref": identity.active_phenotype_snapshot_ref,
        "pillars": pillars.iter().map(|reference| pillar_json(reference)).collect::<Vec<_>>()
    })
}

fn pillar_json(reference: &DevelopmentalPillarReference) -> Value {
    json!({
        "pillar": pillar_name(reference.pillar),
        "maturity": maturity_name(reference.maturity),
        "revision": reference.revision,
        "source_ref": reference.source_ref,
        "validation_ref": reference.validation_ref,
        "content_sha256": reference.content_sha256
    })
}

fn pillar_maturity_json(identity: &DevelopmentalIdentityManifest) -> Value {
    let mut pillars = identity.pillars.iter().collect::<Vec<_>>();
    pillars.sort_by_key(|reference| reference.pillar);
    Value::Array(
        pillars
            .iter()
            .map(|reference| {
                json!({
                    "pillar": pillar_name(reference.pillar),
                    "maturity": maturity_name(reference.maturity),
                    "revision": reference.revision
                })
            })
            .collect(),
    )
}

fn memory_json(memory: &DevelopmentalMemory) -> Value {
    json!({
        "schema_version": SNAPSHOT_SCHEMA_VERSION,
        "identity_id": memory.identity().identity_id,
        "episode_count": memory.episodes().len(),
        "episodes": memory.episodes().iter().map(episode_json).collect::<Vec<_>>()
    })
}

fn episode_json(episode: &DevelopmentalEpisode) -> Value {
    json!({
        "episode_id": episode.episode_id,
        "identity_id": episode.identity_id,
        "source_shadow_cycle_id": episode.source_shadow_cycle_id,
        "adaptive_cycle_tick": episode.adaptive_cycle_tick,
        "phenotype_snapshot_before": episode.phenotype_snapshot_before,
        "phenotype_snapshot_candidate": episode.phenotype_snapshot_candidate,
        "connectome_evaluation": evaluation_json(episode.connectome_evaluation)
    })
}

fn evaluation_json(evaluation: ConnectomeEvaluation) -> Value {
    json!({
        "base_revision": evaluation.base_revision,
        "candidate_revision": evaluation.candidate_revision,
        "training_case_count": evaluation.training_case_count,
        "validation": error_metrics_json(evaluation.validation),
        "baseline": error_metrics_json(evaluation.baseline),
        "mean_error_improvement": evaluation.mean_error_improvement,
        "worst_case_regression": evaluation.worst_case_regression,
        "minimum_mean_error_improvement": evaluation.minimum_mean_error_improvement,
        "maximum_worst_case_regression": evaluation.maximum_worst_case_regression,
        "decision": decision_name(evaluation.decision)
    })
}

fn error_metrics_json(metrics: ErrorMetrics) -> Value {
    json!({
        "case_count": metrics.case_count,
        "mean_squared_error": metrics.mean_squared_error,
        "worst_case_squared_error": metrics.worst_case_squared_error
    })
}

fn connectome_json(connectome: &Connectome) -> Value {
    let mut nodes = connectome.nodes.iter().collect::<Vec<_>>();
    nodes.sort_by_key(|node| node.id);
    let mut synapses = connectome.synapses.iter().collect::<Vec<_>>();
    synapses.sort_by_key(|synapse| synapse.id);
    json!({
        "schema_version": SNAPSHOT_SCHEMA_VERSION,
        "revision": connectome.revision,
        "nodes": nodes.iter().map(|node| node_json(node)).collect::<Vec<_>>(),
        "synapses": synapses.iter().map(|synapse| synapse_json(synapse)).collect::<Vec<_>>()
    })
}

fn candidate_json(candidate: &ConnectomeCandidate) -> Value {
    json!({
        "schema_version": SNAPSHOT_SCHEMA_VERSION,
        "base_revision": candidate.base_revision(),
        "candidate_revision": candidate.candidate_revision(),
        "training_case_count": candidate.training_case_count(),
        "connectome": connectome_json(candidate.connectome())
    })
}

fn node_json(node: &ConnectomeNode) -> Value {
    json!({
        "id": node.id,
        "layer": node.layer,
        "role": node_role_name(node.role),
        "bias": node.bias
    })
}

fn synapse_json(synapse: &Synapse) -> Value {
    json!({
        "id": synapse.id,
        "source": synapse.source,
        "target": synapse.target,
        "weight": synapse.weight,
        "minimum_weight": synapse.minimum_weight,
        "maximum_weight": synapse.maximum_weight
    })
}

fn phenotype_json(active_ref: &str, phenotypes: &[AdaptivePhenotype]) -> Value {
    let mut ordered = phenotypes.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|phenotype| phenotype.region_id);
    json!({
        "schema_version": SNAPSHOT_SCHEMA_VERSION,
        "active_phenotype_snapshot_ref": active_ref,
        "phenotypes": ordered.iter().map(|phenotype| {
            json!({
                "region_id": phenotype.region_id,
                "axes": phenotype.axes,
                "sensitivity": phenotype.sensitivity,
                "learning_rate": phenotype.learning_rate,
                "max_change_per_step": phenotype.max_change_per_step,
                "plasticity_reserve": phenotype.plasticity_reserve,
                "cost_per_unit": phenotype.cost_per_unit
            })
        }).collect::<Vec<_>>()
    })
}

fn receipt_json(receipt: &DomainSnapshotReceipt) -> Value {
    json!({
        "snapshot_id": receipt.snapshot_id,
        "organism_id": receipt.organism_id,
        "domain": receipt.domain,
        "schema_version": receipt.schema_version,
        "payload_sha256": receipt.payload_sha256,
        "snapshot_hash": receipt.snapshot_hash,
        "sequence": receipt.sequence,
        "journal_first_sequence": receipt.journal_first_sequence,
        "journal_last_sequence": receipt.journal_last_sequence
    })
}

fn snapshot_reference(snapshot: &kba_cognitive_runtime::DomainSnapshot) -> Value {
    json!({
        "snapshot_id": snapshot.snapshot_id,
        "organism_id": snapshot.organism_id,
        "domain": snapshot.domain,
        "artifact_kind": snapshot.artifact_kind,
        "schema_version": snapshot.schema_version,
        "payload_sha256": snapshot.payload_sha256,
        "snapshot_hash": snapshot.snapshot_hash,
        "sequence": snapshot.sequence
    })
}

fn pillar_name(pillar: DevelopmentalPillar) -> &'static str {
    match pillar {
        DevelopmentalPillar::NeuralDna => "neural_dna",
        DevelopmentalPillar::NeuralStem => "neural_stem",
        DevelopmentalPillar::Backbone => "backbone",
    }
}

fn maturity_name(maturity: PillarMaturity) -> &'static str {
    match maturity {
        PillarMaturity::SpecificationOnly => "specification_only",
        PillarMaturity::Prototype => "prototype",
        PillarMaturity::Implemented => "implemented",
        PillarMaturity::IndependentlyValidated => "independently_validated",
    }
}

fn node_role_name(role: ConnectomeNodeRole) -> &'static str {
    match role {
        ConnectomeNodeRole::Input => "input",
        ConnectomeNodeRole::Hidden => "hidden",
        ConnectomeNodeRole::Output => "output",
    }
}

fn decision_name(decision: PlasticityDecision) -> &'static str {
    match decision {
        PlasticityDecision::AcceptedForReview => "accepted_for_review",
        PlasticityDecision::RejectedNoMeanImprovement => "rejected_no_mean_improvement",
        PlasticityDecision::RejectedWorstCaseRegression => "rejected_worst_case_regression",
    }
}

fn valid_capture_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_CAPTURE_ID_LENGTH
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn archive_error(
    artifact_kind: &str,
    committed_snapshots: Vec<DomainSnapshotReceipt>,
    error: impl Display,
) -> OrganismStateArchiveError {
    OrganismStateArchiveError::Archive {
        artifact_kind: artifact_kind.to_owned(),
        committed_snapshots,
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record_developmental_episode;
    use ba_core::connectome::{ConnectomeCase, PlasticityPolicy};
    use ba_core::environmental_series::{EnvironmentalSeries, EnvironmentalSeriesPolicy};
    use ba_core::hardware_telemetry::{
        MetricKind, MetricObservation, MetricScope, MetricUnit, ObservationStatus, SampleTime,
    };
    use ba_core::temporal_evidence::{
        TemporalEvidenceSnapshot, TemporalObservationEvidence, TemporalSequenceAssessment,
    };
    use ba_core::temporal_regulation::TemporalAssessment;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(1);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let id = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("ba-organism-state-{}-{id}", std::process::id()));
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

    fn build_identity() -> DevelopmentalIdentityManifest {
        DevelopmentalIdentityManifest {
            schema_version: 1,
            identity_id: "organism-bridge-test".to_owned(),
            lineage_reference: "lineage-spec-v1".to_owned(),
            active_phenotype_snapshot_ref: "phenotype-active-v1".to_owned(),
            pillars: vec![
                DevelopmentalPillarReference {
                    pillar: DevelopmentalPillar::NeuralDna,
                    maturity: PillarMaturity::SpecificationOnly,
                    revision: "ndna-spec-v1".to_owned(),
                    source_ref: "neural-dna-spec".to_owned(),
                    validation_ref: None,
                    content_sha256: None,
                },
                DevelopmentalPillarReference {
                    pillar: DevelopmentalPillar::NeuralStem,
                    maturity: PillarMaturity::SpecificationOnly,
                    revision: "nstem-spec-v1".to_owned(),
                    source_ref: "neural-stem-spec".to_owned(),
                    validation_ref: None,
                    content_sha256: None,
                },
                DevelopmentalPillarReference {
                    pillar: DevelopmentalPillar::Backbone,
                    maturity: PillarMaturity::SpecificationOnly,
                    revision: "backbone-spec-v1".to_owned(),
                    source_ref: "backbone-spec".to_owned(),
                    validation_ref: None,
                    content_sha256: None,
                },
            ],
        }
    }

    fn build_connectome() -> Connectome {
        Connectome {
            revision: 1,
            nodes: vec![
                ConnectomeNode {
                    id: 1,
                    layer: 0,
                    role: ConnectomeNodeRole::Input,
                    bias: 0.0,
                },
                ConnectomeNode {
                    id: 2,
                    layer: 1,
                    role: ConnectomeNodeRole::Output,
                    bias: 0.0,
                },
            ],
            synapses: vec![Synapse {
                id: 1,
                source: 1,
                target: 2,
                weight: 0.2,
                minimum_weight: -1.0,
                maximum_weight: 1.0,
            }],
        }
    }

    fn build_candidate(connectome: &Connectome) -> (ConnectomeCandidate, ConnectomeEvaluation) {
        let training = vec![ConnectomeCase {
            inputs: BTreeMap::from([(1, 0.25)]),
            targets: BTreeMap::from([(2, 0.45)]),
        }];
        let validation = vec![
            ConnectomeCase {
                inputs: BTreeMap::from([(1, 0.5)]),
                targets: BTreeMap::from([(2, 0.6)]),
            },
            ConnectomeCase {
                inputs: BTreeMap::from([(1, 0.8)]),
                targets: BTreeMap::from([(2, 0.75)]),
            },
        ];
        let policy = PlasticityPolicy {
            learning_rate: 0.2,
            maximum_absolute_weight_change: 0.1,
            minimum_mean_error_improvement: 0.0,
            maximum_worst_case_regression: 1.0,
        };
        let candidate = connectome
            .propose_weight_plasticity(&training, &validation, policy)
            .unwrap();
        let evaluation = connectome
            .evaluate_candidate(&candidate, &validation, policy)
            .unwrap();
        (candidate, evaluation)
    }

    fn build_memory(
        identity: DevelopmentalIdentityManifest,
        evaluation: ConnectomeEvaluation,
    ) -> DevelopmentalMemory {
        let mut memory = DevelopmentalMemory::new(identity.clone()).unwrap();
        memory
            .append_episode(DevelopmentalEpisode {
                episode_id: "episode-bridge-001".to_owned(),
                identity_id: identity.identity_id,
                source_shadow_cycle_id: "shadow-cycle-bridge-001".to_owned(),
                adaptive_cycle_tick: 1,
                phenotype_snapshot_before: "phenotype-active-v1".to_owned(),
                phenotype_snapshot_candidate: "phenotype-candidate-v2".to_owned(),
                connectome_evaluation: evaluation,
            })
            .unwrap();
        memory
    }

    fn add_source_evidence(ledger: &mut ExecutionLedger) {
        let journal = DecisionJournal;
        let mut accepted = BTreeMap::new();
        accepted.insert("reason".to_owned(), "shadow_candidate_accepted".to_owned());
        let mut integrated = BTreeMap::new();
        integrated.insert(
            "record_type".to_owned(),
            "integrated_adaptive_cycle".to_owned(),
        );
        integrated.insert(
            "shadow_cycle_id".to_owned(),
            "shadow-cycle-bridge-001".to_owned(),
        );
        integrated.insert(
            "source_kind".to_owned(),
            "live_linux_shadow_report".to_owned(),
        );
        integrated.insert("component_executor_invoked".to_owned(), "false".to_owned());
        integrated.insert("host_resource_mutations".to_owned(), "none".to_owned());
        integrated.insert("dt_ns".to_owned(), "1000000".to_owned());
        journal
            .append_batch(
                ledger,
                vec![
                    JournalEventInput {
                        subject_id: "shadow-cycle-bridge-001".to_owned(),
                        correlation_id: Some("shadow-cycle-bridge-001".to_owned()),
                        kind: JournalEventKind::AdaptationAccepted,
                        details: accepted,
                    },
                    JournalEventInput {
                        subject_id: "shadow-cycle-bridge-001".to_owned(),
                        correlation_id: Some("shadow-cycle-bridge-001".to_owned()),
                        kind: JournalEventKind::AdaptationEvaluated,
                        details: integrated,
                    },
                ],
            )
            .unwrap();
    }

    fn build_phenotypes() -> Vec<AdaptivePhenotype> {
        vec![AdaptivePhenotype {
            region_id: 1,
            axes: [0.5, 0.4],
            sensitivity: [0.3, 0.2],
            learning_rate: 0.1,
            max_change_per_step: 0.05,
            plasticity_reserve: 10.0,
            cost_per_unit: 1.0,
        }]
    }

    fn build_environmental_series() -> EnvironmentalSeries {
        let sampled_at = SampleTime {
            clock_domain: "linux-clock-boottime@boot-001".to_owned(),
            monotonic_ticks: 1_000_000_000,
            resolution_ns: Some(1),
            sequence: Some(1),
        };
        let observation = MetricObservation {
            metric: MetricKind::CpuUtilization,
            value: Some(0.42),
            unit: MetricUnit::Fraction,
            status: ObservationStatus::Measured,
            provider_id: "linux-procfs-v1".to_owned(),
            device_id: None,
            scope: MetricScope::System,
            sampled_at: Some(sampled_at.clone()),
            confidence: Some(1.0),
            freshness_limit_ms: Some(1_000),
            estimation_method: None,
        };
        let evidence = TemporalObservationEvidence {
            batch_captured_at: sampled_at.clone(),
            observation,
            temporal_assessment: TemporalAssessment::Fresh { age_ns: 20 },
            sequence_assessment: TemporalSequenceAssessment::Qualified,
        };
        let snapshot = TemporalEvidenceSnapshot {
            collected_at: sampled_at,
            provider_reports: Vec::new(),
            observations: vec![evidence],
        };
        let mut series = EnvironmentalSeries::new(EnvironmentalSeriesPolicy {
            max_samples_per_stream: 8,
        })
        .unwrap();
        assert_eq!(series.ingest(&snapshot).accepted_samples, 1);
        series
    }

    #[test]
    fn persists_identity_memory_connectome_phenotype_and_manifest_as_linked_snapshots() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        let identity = build_identity();
        let connectome = build_connectome();
        let (candidate, evaluation) = build_candidate(&connectome);
        let memory = build_memory(identity, evaluation);
        add_source_evidence(&mut ledger);
        record_developmental_episode(
            &mut ledger,
            &DecisionJournal,
            memory.identity(),
            &memory.episodes()[0],
        )
        .unwrap();

        let capture = OrganismStateCapture {
            capture_id: "capture-bridge-001",
            memory: &memory,
            connectome: &connectome,
            candidate: Some(&candidate),
            phenotypes: &build_phenotypes(),
            parent_manifest_snapshot_id: None,
        };
        let receipt = persist_organism_state(&mut ledger, capture).unwrap();
        assert!(!receipt.manifest.already_present);
        assert!(receipt.candidate_connectome.is_some());
        assert_eq!(receipt.identity.domain, "developmental_identity");
        assert_eq!(receipt.memory.domain, "developmental_memory");
        assert_eq!(receipt.connectome.domain, "connectome");
        assert_eq!(receipt.phenotype.domain, "phenotype");

        let manifest = ledger
            .get_domain_snapshot(&receipt.manifest.snapshot_id)
            .unwrap()
            .unwrap();
        let value: Value = serde_json::from_slice(&manifest.payload).unwrap();
        assert_eq!(value["active_phenotype_promoted"], false);
        assert_eq!(value["hereditary_state_mutated"], false);
        assert_eq!(value["body_topology"], Value::Null);
        assert_eq!(value["environment_state"], Value::Null);
        assert_eq!(value["metabolic_state"], Value::Null);
        assert_eq!(value["temporal_evidence"], Value::Null);
        assert_eq!(value["pillar_maturity"].as_array().unwrap().len(), 3);
        assert_eq!(manifest.schema_version, SNAPSHOT_SCHEMA_VERSION);
        assert_eq!(value["schema_version"], SNAPSHOT_SCHEMA_VERSION);
        assert!(value.get("environmental_series").is_none());
        assert_eq!(
            value["identity"]["snapshot_id"].as_str(),
            Some(receipt.identity.snapshot_id.as_str())
        );
        let restored_v1 =
            crate::restore_organism_state(&ledger, &receipt.manifest.snapshot_id).unwrap();
        assert_eq!(restored_v1.identity, *memory.identity());
        assert!(restored_v1.environmental_series.is_none());
        assert!(restored_v1.environmental_series_snapshot_id.is_none());
        ledger.verify_integrity().unwrap();

        let journal_count = DecisionJournal
            .list_page(&ledger, 0, 100)
            .unwrap()
            .events
            .len();
        let retry = persist_organism_state(
            &mut ledger,
            OrganismStateCapture {
                capture_id: "capture-bridge-001",
                memory: &memory,
                connectome: &connectome,
                candidate: Some(&candidate),
                phenotypes: &build_phenotypes(),
                parent_manifest_snapshot_id: None,
            },
        )
        .unwrap();
        assert!(retry.manifest.already_present);
        assert!(retry.identity.already_present);
        assert_eq!(
            DecisionJournal
                .list_page(&ledger, 0, 100)
                .unwrap()
                .events
                .len(),
            journal_count
        );
        ledger.verify_integrity().unwrap();
    }

    #[test]
    fn schema_v2_manifest_links_and_restores_environmental_series_with_v1_children() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        let identity = build_identity();
        let connectome = build_connectome();
        let (candidate, evaluation) = build_candidate(&connectome);
        let memory = build_memory(identity, evaluation);
        add_source_evidence(&mut ledger);
        record_developmental_episode(
            &mut ledger,
            &DecisionJournal,
            memory.identity(),
            &memory.episodes()[0],
        )
        .unwrap();
        let environmental_series = build_environmental_series();
        let environment_receipt = crate::persist_environmental_series(
            &mut ledger,
            "environment-capture-v2",
            &memory.identity().identity_id,
            "linux-shadow-capture-001",
            None,
            &environmental_series,
        )
        .unwrap();

        let phenotypes = build_phenotypes();
        let capture = || OrganismStateCapture {
            capture_id: "capture-with-environment-v2",
            memory: &memory,
            connectome: &connectome,
            candidate: Some(&candidate),
            phenotypes: &phenotypes,
            parent_manifest_snapshot_id: None,
        };
        let receipt = persist_organism_state_with_environment(
            &mut ledger,
            capture(),
            &environment_receipt.snapshot_id,
        )
        .unwrap();
        assert!(!receipt.manifest.already_present);
        assert_eq!(receipt.identity.schema_version, SNAPSHOT_SCHEMA_VERSION);
        assert_eq!(receipt.memory.schema_version, SNAPSHOT_SCHEMA_VERSION);
        assert_eq!(receipt.connectome.schema_version, SNAPSHOT_SCHEMA_VERSION);
        assert_eq!(receipt.phenotype.schema_version, SNAPSHOT_SCHEMA_VERSION);
        assert_eq!(
            receipt.manifest.schema_version,
            ORGANISM_MANIFEST_SCHEMA_WITH_ENVIRONMENT
        );

        let manifest = ledger
            .get_domain_snapshot(&receipt.manifest.snapshot_id)
            .unwrap()
            .unwrap();
        let value: Value = serde_json::from_slice(&manifest.payload).unwrap();
        assert_eq!(
            value["schema_version"],
            ORGANISM_MANIFEST_SCHEMA_WITH_ENVIRONMENT
        );
        assert_eq!(
            value["environmental_series"]["snapshot_id"].as_str(),
            Some(environment_receipt.snapshot_id.as_str())
        );
        assert_eq!(value["environmental_series"]["schema_version"], 1);
        assert_eq!(value["environment_state"], Value::Null);
        assert_eq!(value["temporal_evidence"], Value::Null);

        let restored =
            crate::restore_organism_state(&ledger, &receipt.manifest.snapshot_id).unwrap();
        assert_eq!(
            restored.environmental_series_snapshot_id.as_deref(),
            Some(environment_receipt.snapshot_id.as_str())
        );
        assert_eq!(
            restored.environmental_series.as_ref(),
            Some(&environmental_series)
        );
        assert_eq!(restored.identity, *memory.identity());
        assert_eq!(restored.memory, memory);

        let journal_count = DecisionJournal
            .list_page(&ledger, 0, 100)
            .unwrap()
            .events
            .len();
        let retry = persist_organism_state_with_environment(
            &mut ledger,
            capture(),
            &environment_receipt.snapshot_id,
        )
        .unwrap();
        assert!(retry.manifest.already_present);
        assert!(retry.identity.already_present);
        assert_eq!(
            DecisionJournal
                .list_page(&ledger, 0, 100)
                .unwrap()
                .events
                .len(),
            journal_count
        );
        ledger.verify_integrity().unwrap();
    }

    #[test]
    fn schema_v2_capture_rejects_environment_snapshot_from_another_organism() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        let identity = build_identity();
        let connectome = build_connectome();
        let (_, evaluation) = build_candidate(&connectome);
        let memory = build_memory(identity, evaluation);
        add_source_evidence(&mut ledger);
        record_developmental_episode(
            &mut ledger,
            &DecisionJournal,
            memory.identity(),
            &memory.episodes()[0],
        )
        .unwrap();
        let environmental_series = build_environmental_series();
        let foreign_snapshot = crate::persist_environmental_series(
            &mut ledger,
            "foreign-environment-capture",
            "another-organism",
            "linux-shadow-capture-foreign",
            None,
            &environmental_series,
        )
        .unwrap();
        let error = persist_organism_state_with_environment(
            &mut ledger,
            OrganismStateCapture {
                capture_id: "capture-reject-foreign-environment",
                memory: &memory,
                connectome: &connectome,
                candidate: None,
                phenotypes: &build_phenotypes(),
                parent_manifest_snapshot_id: None,
            },
            &foreign_snapshot.snapshot_id,
        )
        .unwrap_err();
        assert!(matches!(
            error,
            OrganismStateArchiveError::InvalidEnvironmentalSeriesSnapshot(_)
        ));
        assert!(ledger
            .list_domain_snapshots_page(0, 4)
            .unwrap()
            .snapshots
            .iter()
            .all(|snapshot| snapshot.domain != "organism"));
        ledger.verify_integrity().unwrap();
    }

    #[test]
    fn manifest_parent_links_previous_organism_capture() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        let identity = build_identity();
        let connectome = build_connectome();
        let (_, evaluation) = build_candidate(&connectome);
        let memory = build_memory(identity, evaluation);
        add_source_evidence(&mut ledger);
        record_developmental_episode(
            &mut ledger,
            &DecisionJournal,
            memory.identity(),
            &memory.episodes()[0],
        )
        .unwrap();
        let phenotypes = build_phenotypes();

        let first = persist_organism_state(
            &mut ledger,
            OrganismStateCapture {
                capture_id: "capture-bridge-parent",
                memory: &memory,
                connectome: &connectome,
                candidate: None,
                phenotypes: &phenotypes,
                parent_manifest_snapshot_id: None,
            },
        )
        .unwrap();
        let second = persist_organism_state(
            &mut ledger,
            OrganismStateCapture {
                capture_id: "capture-bridge-child",
                memory: &memory,
                connectome: &connectome,
                candidate: None,
                phenotypes: &phenotypes,
                parent_manifest_snapshot_id: Some(&first.manifest.snapshot_id),
            },
        )
        .unwrap();
        let child_manifest = ledger
            .get_domain_snapshot(&second.manifest.snapshot_id)
            .unwrap()
            .unwrap();
        let value: Value = serde_json::from_slice(&child_manifest.payload).unwrap();
        assert_eq!(
            value["parent_manifest"]["snapshot_id"].as_str(),
            Some(first.manifest.snapshot_id.as_str())
        );
        ledger.verify_integrity().unwrap();
    }

    #[test]
    fn refuses_to_persist_memory_without_durable_episode_provenance() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        let identity = build_identity();
        let connectome = build_connectome();
        let (_, evaluation) = build_candidate(&connectome);
        let memory = build_memory(identity, evaluation);
        let result = persist_organism_state(
            &mut ledger,
            OrganismStateCapture {
                capture_id: "capture-no-journal",
                memory: &memory,
                connectome: &connectome,
                candidate: None,
                phenotypes: &build_phenotypes(),
                parent_manifest_snapshot_id: None,
            },
        );
        assert!(matches!(
            result,
            Err(OrganismStateArchiveError::MissingEpisodeJournalRecord(_))
        ));
        assert!(ledger
            .list_domain_snapshots_page(0, 4)
            .unwrap()
            .snapshots
            .is_empty());
    }
    #[test]
    fn rejects_candidate_from_different_base_even_when_revision_matches() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        let identity = build_identity();
        let active_connectome = build_connectome();
        let mut different_base = build_connectome();
        different_base.synapses[0].weight = 0.25;
        let (candidate, evaluation) = build_candidate(&different_base);
        let memory = build_memory(identity, evaluation);

        let result = persist_organism_state(
            &mut ledger,
            OrganismStateCapture {
                capture_id: "capture-wrong-base",
                memory: &memory,
                connectome: &active_connectome,
                candidate: Some(&candidate),
                phenotypes: &build_phenotypes(),
                parent_manifest_snapshot_id: None,
            },
        );
        assert!(matches!(
            result,
            Err(OrganismStateArchiveError::InvalidCandidate(_))
        ));
        assert!(ledger
            .list_domain_snapshots_page(0, 4)
            .unwrap()
            .snapshots
            .is_empty());
    }

    #[test]
    fn rejects_oversized_domain_payload_before_any_archive_write() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        let mut identity = build_identity();
        identity.lineage_reference = "x".repeat(MAX_DOMAIN_SNAPSHOT_BYTES + 1);
        let memory = DevelopmentalMemory::new(identity).unwrap();
        let connectome = build_connectome();

        let result = persist_organism_state(
            &mut ledger,
            OrganismStateCapture {
                capture_id: "capture-oversized",
                memory: &memory,
                connectome: &connectome,
                candidate: None,
                phenotypes: &build_phenotypes(),
                parent_manifest_snapshot_id: None,
            },
        );
        assert!(matches!(
            result,
            Err(OrganismStateArchiveError::CapturePayloadTooLarge { .. })
        ));
        assert!(ledger
            .list_domain_snapshots_page(0, 4)
            .unwrap()
            .snapshots
            .is_empty());
    }
}
