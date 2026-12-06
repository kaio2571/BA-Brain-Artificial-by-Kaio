// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only semantic reconstruction of persisted developmental organism state.
//!
//! This module is deliberately a reader: it never promotes a candidate,
//! mutates identity, rewires the Connectome, creates leases or executes work.

use ba_core::connectome::{
    Connectome, ConnectomeCandidate, ConnectomeEvaluation, ConnectomeNode, ConnectomeNodeRole,
    ErrorMetrics, PlasticityDecision, Synapse,
};
use ba_core::developmental_memory::{
    DevelopmentalEpisode, DevelopmentalIdentityManifest, DevelopmentalMemory, DevelopmentalPillar,
    DevelopmentalPillarReference, PillarMaturity,
};
use ba_core::environmental_series::EnvironmentalSeries;
use ba_core::integrated_adaptive_loop::AdaptivePhenotype;
use kba_cognitive_runtime::{DomainSnapshot, ExecutionLedger, ExecutionLedgerError};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter};

const ORGANISM_STATE_SCHEMA_VERSION: u16 = 1;
const ORGANISM_MANIFEST_SCHEMA_WITH_ENVIRONMENT: u16 = 2;
const ENVIRONMENTAL_SERIES_ARCHIVE_SCHEMA_VERSION: u16 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrganismStateRestoreError {
    Ledger(String),
    MissingSnapshot(String),
    InvalidManifest(String),
    InvalidReference(String),
    EnvironmentalSeries(String),
    UnsupportedSchema(u64),
    InvalidArtifact {
        artifact_kind: String,
        reason: String,
    },
}

impl Display for OrganismStateRestoreError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for OrganismStateRestoreError {}

impl From<ExecutionLedgerError> for OrganismStateRestoreError {
    fn from(error: ExecutionLedgerError) -> Self {
        Self::Ledger(error.to_string())
    }
}

/// A semantically reconstructed organism state. All fields are detached values;
/// obtaining this object does not activate it or change the live BA Core state.
#[derive(Debug, Clone, PartialEq)]
pub struct RestoredOrganismState {
    pub manifest_snapshot: DomainSnapshot,
    pub parent_manifest_snapshot_id: Option<String>,
    pub identity: DevelopmentalIdentityManifest,
    pub memory: DevelopmentalMemory,
    pub connectome: Connectome,
    pub candidate_connectome: Option<ConnectomeCandidate>,
    pub phenotypes: Vec<AdaptivePhenotype>,
    pub environmental_series_snapshot_id: Option<String>,
    pub environmental_series: Option<EnvironmentalSeries>,
}

/// Reconstruct one manifest and all referenced developmental artifacts.
///
/// The function verifies the Ledger first, resolves every exact snapshot
/// reference, validates each schema and domain envelope, then rebuilds BA Core
/// domain types. It never writes to SQLite and never changes the supplied
/// runtime, active phenotype, candidate status, hereditary references or host.
pub fn restore_organism_state(
    ledger: &ExecutionLedger,
    manifest_snapshot_id: &str,
) -> Result<RestoredOrganismState, OrganismStateRestoreError> {
    ledger.verify_integrity()?;
    let manifest_snapshot = ledger
        .get_domain_snapshot(manifest_snapshot_id)?
        .ok_or_else(|| {
            OrganismStateRestoreError::MissingSnapshot(manifest_snapshot_id.to_owned())
        })?;
    if manifest_snapshot.domain != "organism"
        || manifest_snapshot.artifact_kind != "organism_state_manifest"
        || !matches!(
            manifest_snapshot.schema_version,
            ORGANISM_STATE_SCHEMA_VERSION | ORGANISM_MANIFEST_SCHEMA_WITH_ENVIRONMENT
        )
    {
        return Err(OrganismStateRestoreError::InvalidManifest(
            "manifest envelope is incompatible".to_owned(),
        ));
    }

    let manifest = decode_payload(&manifest_snapshot, "organism_state_manifest")?;
    require_manifest_schema(&manifest, manifest_snapshot.schema_version)?;
    let organism_id = string(&manifest, "organism_id", "organism_state_manifest")?;
    if organism_id != manifest_snapshot.organism_id {
        return Err(OrganismStateRestoreError::InvalidManifest(
            "manifest organism identity differs from its archive envelope".to_owned(),
        ));
    }
    let capture_id = string(&manifest, "capture_id", "organism_state_manifest")?;
    if manifest_snapshot.source_revision != capture_id {
        return Err(OrganismStateRestoreError::InvalidManifest(
            "manifest source_revision differs from capture_id".to_owned(),
        ));
    }
    if capture_id.is_empty() {
        return Err(OrganismStateRestoreError::InvalidManifest(
            "empty capture_id".to_owned(),
        ));
    }
    require_bool(&manifest, "active_phenotype_promoted", false)?;
    require_bool(&manifest, "hereditary_state_mutated", false)?;
    require_bool(&manifest, "runtime_execution", false)?;
    if string(
        &manifest,
        "host_resource_mutations",
        "organism_state_manifest",
    )? != "none"
        || string(&manifest, "capture_scope", "organism_state_manifest")?
            != "developmental_connectome_phenotype"
    {
        return Err(OrganismStateRestoreError::InvalidManifest(
            "manifest claims an unsupported capture scope or side effect".to_owned(),
        ));
    }

    let parent_manifest_snapshot_id = match manifest.get("parent_manifest") {
        None | Some(Value::Null) => None,
        Some(parent_ref) => {
            let parent = load_snapshot_reference(
                ledger,
                parent_ref,
                organism_id,
                "organism",
                "organism_state_manifest",
            )?;
            let parent_value = decode_payload(&parent, "organism_state_manifest parent")?;
            require_manifest_schema(&parent_value, parent.schema_version)?;
            if string(
                &parent_value,
                "organism_id",
                "organism_state_manifest parent",
            )? != organism_id
            {
                return Err(OrganismStateRestoreError::InvalidReference(
                    "parent manifest belongs to another organism".to_owned(),
                ));
            }
            Some(parent.snapshot_id)
        }
    };

    let (environmental_series_snapshot_id, environmental_series) = if manifest_snapshot
        .schema_version
        == ORGANISM_MANIFEST_SCHEMA_WITH_ENVIRONMENT
    {
            let reference = manifest.get("environmental_series").ok_or_else(|| {
                OrganismStateRestoreError::InvalidManifest(
                    "v2 manifest is missing environmental_series".to_owned(),
                )
            })?;
            if reference.is_null() {
                (None, None)
            } else {
                let snapshot =
                    load_environmental_series_reference(ledger, reference, organism_id)?;
                let series = crate::environmental_archive::restore_environmental_series(
                    ledger,
                    &snapshot.snapshot_id,
                )
                .map_err(|error| {
                    OrganismStateRestoreError::EnvironmentalSeries(error.to_string())
                })?;
                (Some(snapshot.snapshot_id), Some(series))
            }
        } else {
            if manifest.get("environmental_series").is_some() {
                return Err(OrganismStateRestoreError::InvalidManifest(
                    "v1 manifest cannot contain environmental_series".to_owned(),
                ));
            }
            (None, None)
        };

    let identity_snapshot = load_receipt_reference(
        ledger,
        &manifest,
        "identity",
        organism_id,
        "developmental_identity",
        "identity_manifest",
    )?;
    let memory_snapshot = load_receipt_reference(
        ledger,
        &manifest,
        "developmental_memory",
        organism_id,
        "developmental_memory",
        "memory_episodes",
    )?;
    let connectome_snapshot = load_receipt_reference(
        ledger,
        &manifest,
        "connectome",
        organism_id,
        "connectome",
        "connectome_graph",
    )?;
    let phenotype_snapshot = load_receipt_reference(
        ledger,
        &manifest,
        "phenotype",
        organism_id,
        "phenotype",
        "adaptive_phenotype",
    )?;
    for snapshot in [
        &identity_snapshot,
        &memory_snapshot,
        &connectome_snapshot,
        &phenotype_snapshot,
    ] {
        if snapshot.source_revision != capture_id {
            return Err(OrganismStateRestoreError::InvalidReference(format!(
                "snapshot {} belongs to another capture",
                snapshot.snapshot_id
            )));
        }
    }
    for key in [
        "body_topology",
        "environment_state",
        "metabolic_state",
        "temporal_evidence",
    ] {
        if manifest.get(key) != Some(&Value::Null) {
            return Err(OrganismStateRestoreError::InvalidManifest(format!(
                "unsupported domain {key} must remain explicitly null in schema v1"
            )));
        }
    }

    let identity_value = decode_payload(&identity_snapshot, "identity_manifest")?;
    let identity = parse_identity(&identity_value)?;
    if identity.identity_id != organism_id {
        return Err(OrganismStateRestoreError::InvalidArtifact {
            artifact_kind: "identity_manifest".to_owned(),
            reason: "identity_id differs from manifest organism_id".to_owned(),
        });
    }

    let memory_value = decode_payload(&memory_snapshot, "memory_episodes")?;
    require_schema(&memory_value, "memory_episodes")?;
    if string(&memory_value, "identity_id", "memory_episodes")? != organism_id {
        return Err(invalid_artifact("memory_episodes", "identity mismatch"));
    }
    let episode_values = array(&memory_value, "episodes", "memory_episodes")?;
    let declared_count = number_usize(&memory_value, "episode_count", "memory_episodes")?;
    if declared_count != episode_values.len() {
        return Err(invalid_artifact(
            "memory_episodes",
            "episode_count mismatch",
        ));
    }
    let mut memory = DevelopmentalMemory::new(identity.clone())
        .map_err(|error| invalid_artifact("memory_episodes", error.to_string()))?;
    for episode_value in episode_values {
        let episode = parse_episode(episode_value)?;
        memory
            .append_episode(episode)
            .map_err(|error| invalid_artifact("memory_episodes", error.to_string()))?;
    }

    let connectome_value = decode_payload(&connectome_snapshot, "connectome_graph")?;
    let connectome = parse_connectome(&connectome_value, "connectome_graph")?;

    let candidate_connectome = match manifest.get("candidate_connectome") {
        None | Some(Value::Null) => {
            if manifest
                .get("candidate_connectome_base")
                .is_some_and(|value| !value.is_null())
            {
                return Err(OrganismStateRestoreError::InvalidManifest(
                    "candidate base is present without a candidate snapshot".to_owned(),
                ));
            }
            None
        }
        Some(candidate_ref) => {
            let candidate_snapshot = load_receipt_value(
                ledger,
                candidate_ref,
                organism_id,
                "connectome",
                "connectome_candidate",
            )?;
            let base_ref = manifest.get("candidate_connectome_base").ok_or_else(|| {
                OrganismStateRestoreError::InvalidManifest(
                    "candidate base reference is missing".to_owned(),
                )
            })?;
            let base_id = string(base_ref, "snapshot_id", "candidate_connectome_base")?;
            if base_id != connectome_snapshot.snapshot_id {
                return Err(OrganismStateRestoreError::InvalidReference(
                    "candidate is not bound to the restored active Connectome snapshot".to_owned(),
                ));
            }
            compare_reference(base_ref, &connectome_snapshot)?;
            if candidate_snapshot.source_revision != capture_id {
                return Err(OrganismStateRestoreError::InvalidReference(
                    "candidate Connectome belongs to another capture".to_owned(),
                ));
            }
            let candidate_value = decode_payload(&candidate_snapshot, "connectome_candidate")?;
            Some(parse_candidate(&candidate_value, &connectome)?)
        }
    };

    let phenotype_value = decode_payload(&phenotype_snapshot, "adaptive_phenotype")?;
    require_schema(&phenotype_value, "adaptive_phenotype")?;
    if string(
        &phenotype_value,
        "active_phenotype_snapshot_ref",
        "adaptive_phenotype",
    )? != identity.active_phenotype_snapshot_ref
    {
        return Err(invalid_artifact(
            "adaptive_phenotype",
            "active phenotype reference mismatch",
        ));
    }
    let phenotypes = parse_phenotypes(&phenotype_value)?;

    validate_pillar_maturity(&manifest, &identity)?;
    validate_episode_provenance(ledger, &memory)?;

    if manifest_snapshot.parent_snapshot_id != parent_manifest_snapshot_id {
        return Err(OrganismStateRestoreError::InvalidManifest(
            "manifest parent pointer differs from its payload".to_owned(),
        ));
    }

    Ok(RestoredOrganismState {
        manifest_snapshot,
        parent_manifest_snapshot_id,
        identity,
        memory,
        connectome,
        candidate_connectome,
        phenotypes,
        environmental_series_snapshot_id,
        environmental_series,
    })
}

fn load_receipt_reference(
    ledger: &ExecutionLedger,
    manifest: &Value,
    key: &str,
    organism_id: &str,
    domain: &str,
    artifact_kind: &str,
) -> Result<DomainSnapshot, OrganismStateRestoreError> {
    let reference = manifest.get(key).ok_or_else(|| {
        OrganismStateRestoreError::InvalidReference(format!("manifest reference {key} is missing"))
    })?;
    load_receipt_value(ledger, reference, organism_id, domain, artifact_kind)
}

fn load_receipt_value(
    ledger: &ExecutionLedger,
    reference: &Value,
    organism_id: &str,
    domain: &str,
    artifact_kind: &str,
) -> Result<DomainSnapshot, OrganismStateRestoreError> {
    let snapshot_id = string(reference, "snapshot_id", "snapshot reference")?;
    let snapshot = ledger
        .get_domain_snapshot(snapshot_id)?
        .ok_or_else(|| OrganismStateRestoreError::MissingSnapshot(snapshot_id.to_owned()))?;
    if snapshot.organism_id != organism_id
        || snapshot.domain != domain
        || snapshot.artifact_kind != artifact_kind
        || snapshot.schema_version != ORGANISM_STATE_SCHEMA_VERSION
    {
        return Err(OrganismStateRestoreError::InvalidReference(format!(
            "snapshot envelope mismatch for {snapshot_id}"
        )));
    }
    compare_reference(reference, &snapshot)?;
    Ok(snapshot)
}

fn load_snapshot_reference(
    ledger: &ExecutionLedger,
    reference: &Value,
    organism_id: &str,
    domain: &str,
    artifact_kind: &str,
) -> Result<DomainSnapshot, OrganismStateRestoreError> {
    let snapshot_id = string(reference, "snapshot_id", "snapshot reference")?;
    let snapshot = ledger
        .get_domain_snapshot(snapshot_id)?
        .ok_or_else(|| OrganismStateRestoreError::MissingSnapshot(snapshot_id.to_owned()))?;
    if snapshot.organism_id != organism_id
        || snapshot.domain != domain
        || snapshot.artifact_kind != artifact_kind
        || !matches!(
            snapshot.schema_version,
            ORGANISM_STATE_SCHEMA_VERSION | ORGANISM_MANIFEST_SCHEMA_WITH_ENVIRONMENT
        )
    {
        return Err(OrganismStateRestoreError::InvalidReference(format!(
            "parent manifest envelope mismatch for {snapshot_id}"
        )));
    }
    compare_reference(reference, &snapshot)?;
    Ok(snapshot)
}

fn load_environmental_series_reference(
    ledger: &ExecutionLedger,
    reference: &Value,
    organism_id: &str,
) -> Result<DomainSnapshot, OrganismStateRestoreError> {
    let snapshot_id = string(reference, "snapshot_id", "environmental_series reference")?;
    let snapshot = ledger
        .get_domain_snapshot(snapshot_id)?
        .ok_or_else(|| OrganismStateRestoreError::MissingSnapshot(snapshot_id.to_owned()))?;
    if snapshot.organism_id != organism_id
        || snapshot.domain != "environment"
        || snapshot.artifact_kind != "environmental_series"
        || snapshot.schema_version != ENVIRONMENTAL_SERIES_ARCHIVE_SCHEMA_VERSION
    {
        return Err(OrganismStateRestoreError::InvalidReference(format!(
            "EnvironmentalSeries envelope mismatch for {snapshot_id}"
        )));
    }
    compare_reference(reference, &snapshot)?;
    Ok(snapshot)
}

fn compare_reference(
    reference: &Value,
    snapshot: &DomainSnapshot,
) -> Result<(), OrganismStateRestoreError> {
    let checks = [
        ("organism_id", snapshot.organism_id.as_str()),
        ("domain", snapshot.domain.as_str()),
        ("payload_sha256", snapshot.payload_sha256.as_str()),
        ("snapshot_hash", snapshot.snapshot_hash.as_str()),
    ];
    for (field, expected) in checks {
        if string(reference, field, "snapshot reference")? != expected {
            return Err(OrganismStateRestoreError::InvalidReference(format!(
                "{field} mismatch for {}",
                snapshot.snapshot_id
            )));
        }
    }
    if number_u64(reference, "schema_version", "snapshot reference")?
        != u64::from(snapshot.schema_version)
        || number_i64(reference, "sequence", "snapshot reference")? != snapshot.sequence
    {
        return Err(OrganismStateRestoreError::InvalidReference(format!(
            "schema or sequence mismatch for {}",
            snapshot.snapshot_id
        )));
    }
    if let Some(ref_kind) = reference.get("artifact_kind") {
        if ref_kind.as_str() != Some(snapshot.artifact_kind.as_str()) {
            return Err(OrganismStateRestoreError::InvalidReference(format!(
                "artifact_kind mismatch for {}",
                snapshot.snapshot_id
            )));
        }
    }
    Ok(())
}

fn decode_payload(
    snapshot: &DomainSnapshot,
    artifact_kind: &str,
) -> Result<Value, OrganismStateRestoreError> {
    serde_json::from_slice(&snapshot.payload)
        .map_err(|error| invalid_artifact(artifact_kind, error.to_string()))
}

fn parse_identity(
    value: &Value,
) -> Result<DevelopmentalIdentityManifest, OrganismStateRestoreError> {
    require_schema(value, "identity_manifest")?;
    let pillars = array(value, "pillars", "identity_manifest")?
        .iter()
        .map(|item| {
            let pillar = match string(item, "pillar", "identity pillar")? {
                "neural_dna" => DevelopmentalPillar::NeuralDna,
                "neural_stem" => DevelopmentalPillar::NeuralStem,
                "backbone" => DevelopmentalPillar::Backbone,
                other => {
                    return Err(invalid_artifact(
                        "identity_manifest",
                        format!("unknown pillar {other}"),
                    ))
                }
            };
            let maturity = parse_maturity(string(item, "maturity", "identity pillar")?)?;
            Ok(DevelopmentalPillarReference {
                pillar,
                maturity,
                revision: string(item, "revision", "identity pillar")?.to_owned(),
                source_ref: string(item, "source_ref", "identity pillar")?.to_owned(),
                validation_ref: optional_string(item, "validation_ref", "identity pillar")?,
                content_sha256: optional_string(item, "content_sha256", "identity pillar")?,
            })
        })
        .collect::<Result<Vec<_>, OrganismStateRestoreError>>()?;
    let identity = DevelopmentalIdentityManifest {
        schema_version: number_u64(value, "schema_version", "identity_manifest")? as u16,
        identity_id: string(value, "identity_id", "identity_manifest")?.to_owned(),
        lineage_reference: string(value, "lineage_reference", "identity_manifest")?.to_owned(),
        active_phenotype_snapshot_ref: string(
            value,
            "active_phenotype_snapshot_ref",
            "identity_manifest",
        )?
        .to_owned(),
        pillars,
    };
    identity
        .validate()
        .map_err(|error| invalid_artifact("identity_manifest", error.to_string()))?;
    Ok(identity)
}

fn parse_maturity(value: &str) -> Result<PillarMaturity, OrganismStateRestoreError> {
    match value {
        "specification_only" => Ok(PillarMaturity::SpecificationOnly),
        "prototype" => Ok(PillarMaturity::Prototype),
        "implemented" => Ok(PillarMaturity::Implemented),
        "independently_validated" => Ok(PillarMaturity::IndependentlyValidated),
        other => Err(invalid_artifact(
            "identity_manifest",
            format!("unknown pillar maturity {other}"),
        )),
    }
}

fn parse_episode(value: &Value) -> Result<DevelopmentalEpisode, OrganismStateRestoreError> {
    let episode = DevelopmentalEpisode {
        episode_id: string(value, "episode_id", "memory episode")?.to_owned(),
        identity_id: string(value, "identity_id", "memory episode")?.to_owned(),
        source_shadow_cycle_id: string(value, "source_shadow_cycle_id", "memory episode")?
            .to_owned(),
        adaptive_cycle_tick: number_u64(value, "adaptive_cycle_tick", "memory episode")?,
        phenotype_snapshot_before: string(value, "phenotype_snapshot_before", "memory episode")?
            .to_owned(),
        phenotype_snapshot_candidate: string(
            value,
            "phenotype_snapshot_candidate",
            "memory episode",
        )?
        .to_owned(),
        connectome_evaluation: parse_evaluation(value.get("connectome_evaluation").ok_or_else(
            || invalid_artifact("memory episode", "connectome_evaluation is missing"),
        )?)?,
    };
    episode
        .validate()
        .map_err(|error| invalid_artifact("memory_episodes", error.to_string()))?;
    Ok(episode)
}

fn parse_evaluation(value: &Value) -> Result<ConnectomeEvaluation, OrganismStateRestoreError> {
    let validation = parse_error_metrics(value.get("validation").ok_or_else(|| {
        invalid_artifact("connectome_evaluation", "validation metrics are missing")
    })?)?;
    let baseline = parse_error_metrics(value.get("baseline").ok_or_else(|| {
        invalid_artifact("connectome_evaluation", "baseline metrics are missing")
    })?)?;
    let decision = match string(value, "decision", "connectome_evaluation")? {
        "accepted_for_review" => PlasticityDecision::AcceptedForReview,
        "rejected_no_mean_improvement" => PlasticityDecision::RejectedNoMeanImprovement,
        "rejected_worst_case_regression" => PlasticityDecision::RejectedWorstCaseRegression,
        other => {
            return Err(invalid_artifact(
                "connectome_evaluation",
                format!("unknown decision {other}"),
            ))
        }
    };
    Ok(ConnectomeEvaluation {
        base_revision: number_u64(value, "base_revision", "connectome_evaluation")?,
        candidate_revision: number_u64(value, "candidate_revision", "connectome_evaluation")?,
        training_case_count: number_usize(value, "training_case_count", "connectome_evaluation")?,
        validation,
        baseline,
        mean_error_improvement: number_f64(
            value,
            "mean_error_improvement",
            "connectome_evaluation",
        )?,
        worst_case_regression: number_f64(value, "worst_case_regression", "connectome_evaluation")?,
        minimum_mean_error_improvement: number_f64(
            value,
            "minimum_mean_error_improvement",
            "connectome_evaluation",
        )?,
        maximum_worst_case_regression: number_f64(
            value,
            "maximum_worst_case_regression",
            "connectome_evaluation",
        )?,
        decision,
    })
}

fn parse_error_metrics(value: &Value) -> Result<ErrorMetrics, OrganismStateRestoreError> {
    Ok(ErrorMetrics {
        case_count: number_usize(value, "case_count", "error_metrics")?,
        mean_squared_error: number_f64(value, "mean_squared_error", "error_metrics")?,
        worst_case_squared_error: number_f64(value, "worst_case_squared_error", "error_metrics")?,
    })
}

fn parse_connectome(
    value: &Value,
    artifact_kind: &str,
) -> Result<Connectome, OrganismStateRestoreError> {
    require_schema(value, artifact_kind)?;
    let nodes = array(value, "nodes", artifact_kind)?
        .iter()
        .map(|item| {
            let role = match string(item, "role", artifact_kind)? {
                "input" => ConnectomeNodeRole::Input,
                "hidden" => ConnectomeNodeRole::Hidden,
                "output" => ConnectomeNodeRole::Output,
                other => {
                    return Err(invalid_artifact(
                        artifact_kind,
                        format!("unknown node role {other}"),
                    ))
                }
            };
            Ok(ConnectomeNode {
                id: number_u32(item, "id", artifact_kind)?,
                layer: number_u16(item, "layer", artifact_kind)?,
                role,
                bias: number_f64(item, "bias", artifact_kind)?,
            })
        })
        .collect::<Result<Vec<_>, OrganismStateRestoreError>>()?;
    let synapses = array(value, "synapses", artifact_kind)?
        .iter()
        .map(|item| {
            Ok(Synapse {
                id: number_u64(item, "id", artifact_kind)?,
                source: number_u32(item, "source", artifact_kind)?,
                target: number_u32(item, "target", artifact_kind)?,
                weight: number_f64(item, "weight", artifact_kind)?,
                minimum_weight: number_f64(item, "minimum_weight", artifact_kind)?,
                maximum_weight: number_f64(item, "maximum_weight", artifact_kind)?,
            })
        })
        .collect::<Result<Vec<_>, OrganismStateRestoreError>>()?;
    let connectome = Connectome {
        revision: number_u64(value, "revision", artifact_kind)?,
        nodes,
        synapses,
    };
    connectome
        .validate()
        .map_err(|error| invalid_artifact(artifact_kind, error.to_string()))?;
    Ok(connectome)
}

fn parse_candidate(
    value: &Value,
    base_snapshot: &Connectome,
) -> Result<ConnectomeCandidate, OrganismStateRestoreError> {
    require_schema(value, "connectome_candidate")?;
    let candidate_graph = parse_connectome(
        value.get("connectome").ok_or_else(|| {
            invalid_artifact("connectome_candidate", "candidate graph is missing")
        })?,
        "connectome_candidate.graph",
    )?;
    let base_revision = number_u64(value, "base_revision", "connectome_candidate")?;
    let candidate_revision = number_u64(value, "candidate_revision", "connectome_candidate")?;
    let training_case_count = number_usize(value, "training_case_count", "connectome_candidate")?;
    if base_revision != base_snapshot.revision || candidate_revision != candidate_graph.revision {
        return Err(invalid_artifact(
            "connectome_candidate",
            "base/candidate revision does not match archived graphs",
        ));
    }
    ConnectomeCandidate::from_persisted_snapshot(
        base_snapshot.clone(),
        candidate_graph,
        training_case_count,
    )
    .map_err(|error| invalid_artifact("connectome_candidate", error.to_string()))
}

fn parse_phenotypes(value: &Value) -> Result<Vec<AdaptivePhenotype>, OrganismStateRestoreError> {
    let phenotypes = array(value, "phenotypes", "adaptive_phenotype")?
        .iter()
        .map(|item| {
            let axes = number_pair(item, "axes", "adaptive_phenotype")?;
            let sensitivity = number_pair(item, "sensitivity", "adaptive_phenotype")?;
            let phenotype = AdaptivePhenotype {
                region_id: number_u32(item, "region_id", "adaptive_phenotype")?,
                axes,
                sensitivity,
                learning_rate: number_f64(item, "learning_rate", "adaptive_phenotype")?,
                max_change_per_step: number_f64(item, "max_change_per_step", "adaptive_phenotype")?,
                plasticity_reserve: number_f64(item, "plasticity_reserve", "adaptive_phenotype")?,
                cost_per_unit: number_f64(item, "cost_per_unit", "adaptive_phenotype")?,
            };
            phenotype
                .validate()
                .map_err(|error| invalid_artifact("adaptive_phenotype", error.to_string()))?;
            Ok(phenotype)
        })
        .collect::<Result<Vec<_>, OrganismStateRestoreError>>()?;
    if phenotypes.is_empty() {
        return Err(invalid_artifact(
            "adaptive_phenotype",
            "empty phenotype set",
        ));
    }
    let mut regions = BTreeSet::new();
    if phenotypes
        .iter()
        .any(|item| !regions.insert(item.region_id))
    {
        return Err(invalid_artifact(
            "adaptive_phenotype",
            "duplicate phenotype region",
        ));
    }
    Ok(phenotypes)
}

fn validate_episode_provenance(
    ledger: &ExecutionLedger,
    memory: &DevelopmentalMemory,
) -> Result<(), OrganismStateRestoreError> {
    let mut accepted = std::collections::BTreeMap::new();
    let mut integrated = std::collections::BTreeMap::new();
    let mut candidate = std::collections::BTreeMap::new();
    let mut recorded = std::collections::BTreeMap::new();
    let mut after_sequence = 0_i64;
    loop {
        let page = kba_cognitive_runtime::DecisionJournal
            .list_page(ledger, after_sequence, 100)
            .map_err(OrganismStateRestoreError::from)?;
        for event in &page.events {
            let details = &event.payload.details;
            if event.payload.kind == kba_cognitive_runtime::JournalEventKind::AdaptationAccepted
                && details.get("reason").map(String::as_str) == Some("shadow_candidate_accepted")
            {
                accepted
                    .entry(event.payload.subject_id.clone())
                    .or_insert(event.sequence);
            }
            if event.payload.kind == kba_cognitive_runtime::JournalEventKind::AdaptationEvaluated
                && details.get("record_type").map(String::as_str)
                    == Some("integrated_adaptive_cycle")
                && details.get("shadow_cycle_id").map(String::as_str)
                    == Some(event.payload.subject_id.as_str())
                && details.get("source_kind").map(String::as_str)
                    == Some("live_linux_shadow_report")
                && details
                    .get("component_executor_invoked")
                    .map(String::as_str)
                    == Some("false")
                && details.get("host_resource_mutations").map(String::as_str) == Some("none")
                && details
                    .get("dt_ns")
                    .and_then(|value| value.parse::<u128>().ok())
                    .is_some_and(|value| value > 0)
            {
                integrated
                    .entry(event.payload.subject_id.clone())
                    .or_insert(event.sequence);
            }
            if event.payload.kind == kba_cognitive_runtime::JournalEventKind::AdaptationEvaluated {
                match details.get("record_type").map(String::as_str) {
                    Some("connectome_candidate_evaluated") => {
                        candidate
                            .entry(event.payload.subject_id.clone())
                            .or_insert(event.sequence);
                    }
                    Some("developmental_episode_recorded") => {
                        recorded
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
        let accepted_sequence = accepted.get(&episode.source_shadow_cycle_id);
        let integrated_sequence = integrated.get(&episode.source_shadow_cycle_id);
        let candidate_sequence = candidate.get(&episode.episode_id);
        let recorded_sequence = recorded.get(&episode.episode_id);
        if accepted_sequence
            .zip(integrated_sequence)
            .map_or(true, |(a, i)| a >= i)
            || integrated_sequence
                .zip(candidate_sequence)
                .map_or(true, |(i, c)| i >= c)
            || candidate_sequence
                .zip(recorded_sequence)
                .map_or(true, |(c, r)| c >= r)
        {
            return Err(invalid_artifact(
                "memory_episodes",
                format!(
                    "episode {} lacks ordered Journal provenance",
                    episode.episode_id
                ),
            ));
        }
    }
    Ok(())
}

fn validate_pillar_maturity(
    manifest: &Value,
    identity: &DevelopmentalIdentityManifest,
) -> Result<(), OrganismStateRestoreError> {
    let summary = array(manifest, "pillar_maturity", "organism_state_manifest")?;
    if summary.len() != identity.pillars.len() {
        return Err(OrganismStateRestoreError::InvalidManifest(
            "pillar maturity summary does not match identity".to_owned(),
        ));
    }
    for reference in &identity.pillars {
        let name = match reference.pillar {
            DevelopmentalPillar::NeuralDna => "neural_dna",
            DevelopmentalPillar::NeuralStem => "neural_stem",
            DevelopmentalPillar::Backbone => "backbone",
        };
        let item = summary
            .iter()
            .find(|item| item.get("pillar").and_then(Value::as_str) == Some(name))
            .ok_or_else(|| {
                OrganismStateRestoreError::InvalidManifest(format!(
                    "pillar {name} missing from manifest summary"
                ))
            })?;
        if string(item, "maturity", "pillar_maturity")? != maturity_name(reference.maturity)
            || string(item, "revision", "pillar_maturity")? != reference.revision
        {
            return Err(OrganismStateRestoreError::InvalidManifest(format!(
                "pillar {name} maturity/revision mismatch"
            )));
        }
    }
    Ok(())
}

fn maturity_name(maturity: PillarMaturity) -> &'static str {
    match maturity {
        PillarMaturity::SpecificationOnly => "specification_only",
        PillarMaturity::Prototype => "prototype",
        PillarMaturity::Implemented => "implemented",
        PillarMaturity::IndependentlyValidated => "independently_validated",
    }
}

fn require_schema(value: &Value, artifact_kind: &str) -> Result<(), OrganismStateRestoreError> {
    let schema = number_u64(value, "schema_version", artifact_kind)?;
    if schema != u64::from(ORGANISM_STATE_SCHEMA_VERSION) {
        return Err(OrganismStateRestoreError::UnsupportedSchema(schema));
    }
    Ok(())
}

fn require_manifest_schema(
    value: &Value,
    expected_envelope_schema: u16,
) -> Result<(), OrganismStateRestoreError> {
    let schema = number_u64(value, "schema_version", "organism_state_manifest")?;
    if schema != u64::from(expected_envelope_schema)
        || !matches!(
            expected_envelope_schema,
            ORGANISM_STATE_SCHEMA_VERSION | ORGANISM_MANIFEST_SCHEMA_WITH_ENVIRONMENT
        )
    {
        return Err(OrganismStateRestoreError::UnsupportedSchema(schema));
    }
    Ok(())
}

fn require_bool(value: &Value, key: &str, expected: bool) -> Result<(), OrganismStateRestoreError> {
    if value.get(key).and_then(Value::as_bool) != Some(expected) {
        return Err(OrganismStateRestoreError::InvalidManifest(format!(
            "{key} must be {expected}"
        )));
    }
    Ok(())
}

fn array<'a>(
    value: &'a Value,
    key: &str,
    artifact_kind: &str,
) -> Result<&'a Vec<Value>, OrganismStateRestoreError> {
    value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| invalid_artifact(artifact_kind, format!("{key} is missing or not an array")))
}

fn string<'a>(
    value: &'a Value,
    key: &str,
    artifact_kind: &str,
) -> Result<&'a str, OrganismStateRestoreError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid_artifact(artifact_kind, format!("{key} is missing or not a string")))
}

fn optional_string(
    value: &Value,
    key: &str,
    artifact_kind: &str,
) -> Result<Option<String>, OrganismStateRestoreError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        _ => Err(invalid_artifact(
            artifact_kind,
            format!("{key} must be a string or null"),
        )),
    }
}

fn number_u64(
    value: &Value,
    key: &str,
    artifact_kind: &str,
) -> Result<u64, OrganismStateRestoreError> {
    value.get(key).and_then(Value::as_u64).ok_or_else(|| {
        invalid_artifact(
            artifact_kind,
            format!("{key} is missing or not an unsigned integer"),
        )
    })
}

fn number_i64(
    value: &Value,
    key: &str,
    artifact_kind: &str,
) -> Result<i64, OrganismStateRestoreError> {
    value.get(key).and_then(Value::as_i64).ok_or_else(|| {
        invalid_artifact(artifact_kind, format!("{key} is missing or not an integer"))
    })
}

fn number_u32(
    value: &Value,
    key: &str,
    artifact_kind: &str,
) -> Result<u32, OrganismStateRestoreError> {
    u32::try_from(number_u64(value, key, artifact_kind)?)
        .map_err(|_| invalid_artifact(artifact_kind, format!("{key} exceeds u32")))
}

fn number_u16(
    value: &Value,
    key: &str,
    artifact_kind: &str,
) -> Result<u16, OrganismStateRestoreError> {
    u16::try_from(number_u64(value, key, artifact_kind)?)
        .map_err(|_| invalid_artifact(artifact_kind, format!("{key} exceeds u16")))
}

fn number_usize(
    value: &Value,
    key: &str,
    artifact_kind: &str,
) -> Result<usize, OrganismStateRestoreError> {
    usize::try_from(number_u64(value, key, artifact_kind)?)
        .map_err(|_| invalid_artifact(artifact_kind, format!("{key} is out of range")))
}

fn number_f64(
    value: &Value,
    key: &str,
    artifact_kind: &str,
) -> Result<f64, OrganismStateRestoreError> {
    let number = value.get(key).and_then(Value::as_f64).ok_or_else(|| {
        invalid_artifact(artifact_kind, format!("{key} is missing or not numeric"))
    })?;
    if !number.is_finite() {
        return Err(invalid_artifact(
            artifact_kind,
            format!("{key} is non-finite"),
        ));
    }
    Ok(number)
}

fn number_pair(
    value: &Value,
    key: &str,
    artifact_kind: &str,
) -> Result<[f64; 2], OrganismStateRestoreError> {
    let values = array(value, key, artifact_kind)?;
    if values.len() != 2 {
        return Err(invalid_artifact(
            artifact_kind,
            format!("{key} must have two axes"),
        ));
    }
    let first = values[0]
        .as_f64()
        .ok_or_else(|| invalid_artifact(artifact_kind, format!("{key}[0] is not numeric")))?;
    let second = values[1]
        .as_f64()
        .ok_or_else(|| invalid_artifact(artifact_kind, format!("{key}[1] is not numeric")))?;
    if !first.is_finite() || !second.is_finite() {
        return Err(invalid_artifact(
            artifact_kind,
            format!("{key} contains non-finite axes"),
        ));
    }
    Ok([first, second])
}

fn invalid_artifact(artifact_kind: &str, reason: impl Into<String>) -> OrganismStateRestoreError {
    OrganismStateRestoreError::InvalidArtifact {
        artifact_kind: artifact_kind.to_owned(),
        reason: reason.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{persist_organism_state, record_developmental_episode, OrganismStateCapture};
    use ba_core::connectome::{ConnectomeCase, PlasticityPolicy};
    use ba_core::developmental_memory::{DevelopmentalPillarReference, PillarMaturity};
    use kba_cognitive_runtime::{DecisionJournal, JournalEventInput, JournalEventKind};
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_RESTORE_DIRECTORY: AtomicU64 = AtomicU64::new(1);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let id = NEXT_RESTORE_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("ba-organism-restore-{}-{id}", std::process::id()));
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

    fn identity() -> DevelopmentalIdentityManifest {
        DevelopmentalIdentityManifest {
            schema_version: 1,
            identity_id: "restore-test-organism".to_owned(),
            lineage_reference: "lineage:restore-test".to_owned(),
            active_phenotype_snapshot_ref: "phenotype:active-v1".to_owned(),
            pillars: vec![
                DevelopmentalPillarReference {
                    pillar: DevelopmentalPillar::NeuralDna,
                    maturity: PillarMaturity::SpecificationOnly,
                    revision: "ndna-v1".to_owned(),
                    source_ref: "docs/neural-dna.md".to_owned(),
                    validation_ref: None,
                    content_sha256: None,
                },
                DevelopmentalPillarReference {
                    pillar: DevelopmentalPillar::NeuralStem,
                    maturity: PillarMaturity::SpecificationOnly,
                    revision: "nstem-v1".to_owned(),
                    source_ref: "docs/neural-stem.md".to_owned(),
                    validation_ref: None,
                    content_sha256: None,
                },
                DevelopmentalPillarReference {
                    pillar: DevelopmentalPillar::Backbone,
                    maturity: PillarMaturity::SpecificationOnly,
                    revision: "backbone-v1".to_owned(),
                    source_ref: "docs/backbone.md".to_owned(),
                    validation_ref: None,
                    content_sha256: None,
                },
            ],
        }
    }

    fn connectome() -> Connectome {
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
                weight: 0.1,
                minimum_weight: -0.8,
                maximum_weight: 0.8,
            }],
        }
    }

    fn build_candidate(base: &Connectome) -> (ConnectomeCandidate, ConnectomeEvaluation) {
        let training = vec![
            ConnectomeCase {
                inputs: BTreeMap::from([(1, 0.3)]),
                targets: BTreeMap::from([(2, 0.7)]),
            },
            ConnectomeCase {
                inputs: BTreeMap::from([(1, 0.8)]),
                targets: BTreeMap::from([(2, 0.7)]),
            },
        ];
        let validation = vec![
            ConnectomeCase {
                inputs: BTreeMap::from([(1, 0.4)]),
                targets: BTreeMap::from([(2, 0.7)]),
            },
            ConnectomeCase {
                inputs: BTreeMap::from([(1, 0.6)]),
                targets: BTreeMap::from([(2, 0.7)]),
            },
        ];
        let policy = PlasticityPolicy {
            learning_rate: 0.3,
            maximum_absolute_weight_change: 0.1,
            minimum_mean_error_improvement: 0.0,
            maximum_worst_case_regression: 1.0,
        };
        let candidate = base
            .propose_weight_plasticity(&training, &validation, policy)
            .unwrap();
        let evaluation = base
            .evaluate_candidate(&candidate, &validation, policy)
            .unwrap();
        (candidate, evaluation)
    }

    fn phenotype() -> Vec<AdaptivePhenotype> {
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

    fn add_source_events(ledger: &mut ExecutionLedger) {
        let mut accepted = BTreeMap::new();
        accepted.insert("reason".to_owned(), "shadow_candidate_accepted".to_owned());
        let mut integrated = BTreeMap::new();
        integrated.insert(
            "record_type".to_owned(),
            "integrated_adaptive_cycle".to_owned(),
        );
        integrated.insert(
            "shadow_cycle_id".to_owned(),
            "shadow-restore-001".to_owned(),
        );
        integrated.insert(
            "source_kind".to_owned(),
            "live_linux_shadow_report".to_owned(),
        );
        integrated.insert("component_executor_invoked".to_owned(), "false".to_owned());
        integrated.insert("host_resource_mutations".to_owned(), "none".to_owned());
        integrated.insert("dt_ns".to_owned(), "1000000".to_owned());
        DecisionJournal
            .append_batch(
                ledger,
                vec![
                    JournalEventInput {
                        subject_id: "shadow-restore-001".to_owned(),
                        correlation_id: Some("shadow-restore-001".to_owned()),
                        kind: JournalEventKind::AdaptationAccepted,
                        details: accepted,
                    },
                    JournalEventInput {
                        subject_id: "shadow-restore-001".to_owned(),
                        correlation_id: Some("shadow-restore-001".to_owned()),
                        kind: JournalEventKind::AdaptationEvaluated,
                        details: integrated,
                    },
                ],
            )
            .unwrap();
    }

    fn assert_f64_round_trip(actual: f64, expected: f64) {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "floating-point snapshot round trip changed the original bit pattern: actual={actual:?}, expected={expected:?}"
        );
    }

    fn assert_evaluation_round_trip(actual: ConnectomeEvaluation, expected: ConnectomeEvaluation) {
        assert_eq!(actual.base_revision, expected.base_revision);
        assert_eq!(actual.candidate_revision, expected.candidate_revision);
        assert_eq!(actual.training_case_count, expected.training_case_count);
        assert_eq!(actual.validation.case_count, expected.validation.case_count);
        assert_f64_round_trip(
            actual.validation.mean_squared_error,
            expected.validation.mean_squared_error,
        );
        assert_f64_round_trip(
            actual.validation.worst_case_squared_error,
            expected.validation.worst_case_squared_error,
        );
        assert_eq!(actual.baseline.case_count, expected.baseline.case_count);
        assert_f64_round_trip(
            actual.baseline.mean_squared_error,
            expected.baseline.mean_squared_error,
        );
        assert_f64_round_trip(
            actual.baseline.worst_case_squared_error,
            expected.baseline.worst_case_squared_error,
        );
        assert_f64_round_trip(
            actual.mean_error_improvement,
            expected.mean_error_improvement,
        );
        assert_f64_round_trip(actual.worst_case_regression, expected.worst_case_regression);
        assert_f64_round_trip(
            actual.minimum_mean_error_improvement,
            expected.minimum_mean_error_improvement,
        );
        assert_f64_round_trip(
            actual.maximum_worst_case_regression,
            expected.maximum_worst_case_regression,
        );
        assert_eq!(actual.decision, expected.decision);
    }

    fn assert_memory_round_trip(actual: &DevelopmentalMemory, expected: &DevelopmentalMemory) {
        assert_eq!(actual.identity(), expected.identity());
        assert_eq!(actual.episodes().len(), expected.episodes().len());
        for (actual_episode, expected_episode) in actual.episodes().iter().zip(expected.episodes())
        {
            assert_eq!(actual_episode.episode_id, expected_episode.episode_id);
            assert_eq!(actual_episode.identity_id, expected_episode.identity_id);
            assert_eq!(
                actual_episode.source_shadow_cycle_id,
                expected_episode.source_shadow_cycle_id
            );
            assert_eq!(
                actual_episode.adaptive_cycle_tick,
                expected_episode.adaptive_cycle_tick
            );
            assert_eq!(
                actual_episode.phenotype_snapshot_before,
                expected_episode.phenotype_snapshot_before
            );
            assert_eq!(
                actual_episode.phenotype_snapshot_candidate,
                expected_episode.phenotype_snapshot_candidate
            );
            assert_evaluation_round_trip(
                actual_episode.connectome_evaluation,
                expected_episode.connectome_evaluation,
            );
        }
    }

    fn assert_connectome_round_trip(actual: &Connectome, expected: &Connectome) {
        assert_eq!(actual.revision, expected.revision);
        assert_eq!(actual.nodes.len(), expected.nodes.len());
        for (actual_node, expected_node) in actual.nodes.iter().zip(&expected.nodes) {
            assert_eq!(actual_node.id, expected_node.id);
            assert_eq!(actual_node.layer, expected_node.layer);
            assert_eq!(actual_node.role, expected_node.role);
            assert_f64_round_trip(actual_node.bias, expected_node.bias);
        }
        assert_eq!(actual.synapses.len(), expected.synapses.len());
        for (actual_edge, expected_edge) in actual.synapses.iter().zip(&expected.synapses) {
            assert_eq!(actual_edge.id, expected_edge.id);
            assert_eq!(actual_edge.source, expected_edge.source);
            assert_eq!(actual_edge.target, expected_edge.target);
            assert_f64_round_trip(actual_edge.weight, expected_edge.weight);
            assert_f64_round_trip(actual_edge.minimum_weight, expected_edge.minimum_weight);
            assert_f64_round_trip(actual_edge.maximum_weight, expected_edge.maximum_weight);
        }
    }

    fn assert_candidate_round_trip(actual: &ConnectomeCandidate, expected: &ConnectomeCandidate) {
        assert_eq!(actual.base_revision(), expected.base_revision());
        assert_eq!(actual.candidate_revision(), expected.candidate_revision());
        assert_eq!(actual.training_case_count(), expected.training_case_count());
        assert_connectome_round_trip(actual.base_snapshot(), expected.base_snapshot());
        assert_connectome_round_trip(actual.connectome(), expected.connectome());
    }

    fn assert_phenotypes_round_trip(actual: &[AdaptivePhenotype], expected: &[AdaptivePhenotype]) {
        assert_eq!(actual.len(), expected.len());
        for (actual_item, expected_item) in actual.iter().zip(expected) {
            assert_eq!(actual_item.region_id, expected_item.region_id);
            for axis in 0..2 {
                assert_f64_round_trip(actual_item.axes[axis], expected_item.axes[axis]);
                assert_f64_round_trip(
                    actual_item.sensitivity[axis],
                    expected_item.sensitivity[axis],
                );
            }
            assert_f64_round_trip(actual_item.learning_rate, expected_item.learning_rate);
            assert_f64_round_trip(
                actual_item.max_change_per_step,
                expected_item.max_change_per_step,
            );
            assert_f64_round_trip(
                actual_item.plasticity_reserve,
                expected_item.plasticity_reserve,
            );
            assert_f64_round_trip(actual_item.cost_per_unit, expected_item.cost_per_unit);
        }
    }

    #[test]
    fn restore_round_trip_rebuilds_validated_domains_without_mutating_active_candidate() {
        let directory = TestDirectory::new();
        let mut ledger = ExecutionLedger::open(directory.database()).unwrap();
        add_source_events(&mut ledger);
        let identity = identity();
        let base = connectome();
        let (candidate, evaluation) = build_candidate(&base);
        let mut memory = DevelopmentalMemory::new(identity.clone()).unwrap();
        let episode = DevelopmentalEpisode {
            episode_id: "episode-restore-001".to_owned(),
            identity_id: identity.identity_id.clone(),
            source_shadow_cycle_id: "shadow-restore-001".to_owned(),
            adaptive_cycle_tick: 10,
            phenotype_snapshot_before: identity.active_phenotype_snapshot_ref.clone(),
            phenotype_snapshot_candidate: "phenotype:candidate-v2".to_owned(),
            connectome_evaluation: evaluation,
        };
        memory.append_episode(episode.clone()).unwrap();
        record_developmental_episode(&mut ledger, &DecisionJournal, &identity, &episode).unwrap();

        let original_active = base.clone();
        let original_phenotype = phenotype();
        let receipt = persist_organism_state(
            &mut ledger,
            OrganismStateCapture {
                capture_id: "restore-capture-001",
                memory: &memory,
                connectome: &base,
                candidate: Some(&candidate),
                phenotypes: &original_phenotype,
                parent_manifest_snapshot_id: None,
            },
        )
        .unwrap();

        let before_events = DecisionJournal
            .list_page(&ledger, 0, 100)
            .unwrap()
            .events
            .len();
        drop(ledger);
        let reopened = ExecutionLedger::open(directory.database()).unwrap();
        let restored = restore_organism_state(&reopened, &receipt.manifest.snapshot_id).unwrap();

        assert_eq!(restored.identity, identity);
        assert_memory_round_trip(&restored.memory, &memory);
        assert_connectome_round_trip(&restored.connectome, &original_active);
        assert_candidate_round_trip(restored.candidate_connectome.as_ref().unwrap(), &candidate);
        assert_phenotypes_round_trip(&restored.phenotypes, &original_phenotype);
        assert_eq!(restored.parent_manifest_snapshot_id, None);
        assert_eq!(
            DecisionJournal
                .list_page(&reopened, 0, 100)
                .unwrap()
                .events
                .len(),
            before_events
        );
        assert_eq!(candidate.base_snapshot(), &original_active);
    }

    #[test]
    fn restore_rejects_missing_manifest_reference() {
        let value = serde_json::json!({"schema_version": 1});
        assert!(array(&value, "episodes", "memory_episodes").is_err());
    }

    #[test]
    fn restore_rejects_unknown_schema() {
        let value = serde_json::json!({"schema_version": 2});
        assert!(matches!(
            require_schema(&value, "connectome_graph"),
            Err(OrganismStateRestoreError::UnsupportedSchema(2))
        ));
    }
}
