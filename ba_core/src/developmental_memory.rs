// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Versioned developmental identity references and append-only episode memory.
//!
//! NeuralDNA, NeuralStem and BACKBONE are represented as separately versioned
//! pillar references here. This module does not implement a genome, inheritance,
//! reproduction, structural promotion or mutation of the active phenotype.

use crate::connectome::{ConnectomeEvaluation, PlasticityDecision};
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DevelopmentalPillar {
    NeuralDna,
    NeuralStem,
    Backbone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillarMaturity {
    SpecificationOnly,
    Prototype,
    Implemented,
    IndependentlyValidated,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevelopmentalPillarReference {
    pub pillar: DevelopmentalPillar,
    pub maturity: PillarMaturity,
    pub revision: String,
    pub source_ref: String,
    /// Required for IndependentlyValidated maturity; points to a reproducible report/CI/host record.
    pub validation_ref: Option<String>,
    /// Required for Implemented or IndependentlyValidated maturity.
    /// A Git object ID is not accepted as a SHA-256 content digest unless algorithm/format is known.
    pub content_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevelopmentalIdentityManifest {
    pub schema_version: u16,
    pub identity_id: String,
    /// Reference only; this does not instantiate or mutate a hereditary lineage.
    pub lineage_reference: String,
    pub active_phenotype_snapshot_ref: String,
    pub pillars: Vec<DevelopmentalPillarReference>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DevelopmentalEpisode {
    pub episode_id: String,
    pub identity_id: String,
    pub source_shadow_cycle_id: String,
    pub adaptive_cycle_tick: u64,
    pub phenotype_snapshot_before: String,
    pub phenotype_snapshot_candidate: String,
    pub connectome_evaluation: ConnectomeEvaluation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DevelopmentalMemoryError {
    UnsupportedSchema,
    InvalidIdentity,
    MissingPillar(DevelopmentalPillar),
    DuplicatePillar(DevelopmentalPillar),
    InvalidPillarReference(DevelopmentalPillar),
    InvalidContentDigest(DevelopmentalPillar),
    InvalidEpisode,
    IdentityMismatch,
    ActivePhenotypeMismatch,
    DuplicateEpisode(String),
    InvalidEvaluation,
}

impl Display for DevelopmentalMemoryError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for DevelopmentalMemoryError {}

impl DevelopmentalIdentityManifest {
    pub fn validate(&self) -> Result<(), DevelopmentalMemoryError> {
        if self.schema_version != 1 {
            return Err(DevelopmentalMemoryError::UnsupportedSchema);
        }
        if !valid_identifier(&self.identity_id)
            || self.lineage_reference.trim().is_empty()
            || self.active_phenotype_snapshot_ref.trim().is_empty()
        {
            return Err(DevelopmentalMemoryError::InvalidIdentity);
        }

        let mut found = BTreeSet::new();
        for reference in &self.pillars {
            if !found.insert(reference.pillar) {
                return Err(DevelopmentalMemoryError::DuplicatePillar(reference.pillar));
            }
            if reference.revision.trim().is_empty() || reference.source_ref.trim().is_empty() {
                return Err(DevelopmentalMemoryError::InvalidPillarReference(
                    reference.pillar,
                ));
            }
            if let Some(digest) = &reference.content_sha256 {
                if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return Err(DevelopmentalMemoryError::InvalidContentDigest(
                        reference.pillar,
                    ));
                }
            }
            if matches!(
                reference.maturity,
                PillarMaturity::Implemented | PillarMaturity::IndependentlyValidated
            ) && reference.content_sha256.is_none()
            {
                return Err(DevelopmentalMemoryError::InvalidContentDigest(
                    reference.pillar,
                ));
            }
            if reference.maturity == PillarMaturity::IndependentlyValidated
                && reference
                    .validation_ref
                    .as_deref()
                    .map_or(true, |value| value.trim().is_empty())
            {
                return Err(DevelopmentalMemoryError::InvalidPillarReference(
                    reference.pillar,
                ));
            }
        }

        for pillar in [
            DevelopmentalPillar::NeuralDna,
            DevelopmentalPillar::NeuralStem,
            DevelopmentalPillar::Backbone,
        ] {
            if !found.contains(&pillar) {
                return Err(DevelopmentalMemoryError::MissingPillar(pillar));
            }
        }
        Ok(())
    }

    pub fn pillar(&self, pillar: DevelopmentalPillar) -> Option<&DevelopmentalPillarReference> {
        self.pillars
            .iter()
            .find(|reference| reference.pillar == pillar)
    }
}

impl DevelopmentalEpisode {
    pub fn validate(&self) -> Result<(), DevelopmentalMemoryError> {
        if !valid_identifier(&self.episode_id)
            || !valid_identifier(&self.identity_id)
            || !valid_identifier(&self.source_shadow_cycle_id)
            || self.adaptive_cycle_tick == 0
            || self.phenotype_snapshot_before.trim().is_empty()
            || self.phenotype_snapshot_candidate.trim().is_empty()
            || self.phenotype_snapshot_before == self.phenotype_snapshot_candidate
        {
            return Err(DevelopmentalMemoryError::InvalidEpisode);
        }

        let evaluation = self.connectome_evaluation;
        if evaluation.validation.case_count < 2
            || evaluation.baseline.case_count != evaluation.validation.case_count
            || evaluation.baseline.mean_squared_error < 0.0
            || evaluation.validation.mean_squared_error < 0.0
            || evaluation.baseline.worst_case_squared_error < 0.0
            || evaluation.validation.worst_case_squared_error < 0.0
            || !evaluation.baseline.mean_squared_error.is_finite()
            || !evaluation.validation.mean_squared_error.is_finite()
            || !evaluation.baseline.worst_case_squared_error.is_finite()
            || !evaluation.validation.worst_case_squared_error.is_finite()
            || !evaluation.mean_error_improvement.is_finite()
            || !evaluation.worst_case_regression.is_finite()
            || !evaluation.minimum_mean_error_improvement.is_finite()
            || evaluation.minimum_mean_error_improvement < 0.0
            || !evaluation.maximum_worst_case_regression.is_finite()
            || evaluation.maximum_worst_case_regression < 0.0
            || evaluation.training_case_count == 0
            || evaluation.base_revision.checked_add(1) != Some(evaluation.candidate_revision)
        {
            return Err(DevelopmentalMemoryError::InvalidEvaluation);
        }

        let expected_mean_improvement =
            evaluation.baseline.mean_squared_error - evaluation.validation.mean_squared_error;
        let expected_worst_regression = evaluation.validation.worst_case_squared_error
            - evaluation.baseline.worst_case_squared_error;
        if (expected_mean_improvement - evaluation.mean_error_improvement).abs() > 1e-9
            || (expected_worst_regression - evaluation.worst_case_regression).abs() > 1e-9
        {
            return Err(DevelopmentalMemoryError::InvalidEvaluation);
        }

        let expected_decision = if evaluation.worst_case_regression
            > evaluation.maximum_worst_case_regression
        {
            PlasticityDecision::RejectedWorstCaseRegression
        } else if evaluation.mean_error_improvement < evaluation.minimum_mean_error_improvement {
            PlasticityDecision::RejectedNoMeanImprovement
        } else {
            PlasticityDecision::AcceptedForReview
        };
        if evaluation.decision != expected_decision {
            return Err(DevelopmentalMemoryError::InvalidEvaluation);
        }
        Ok(())
    }
}

/// In-memory append-only episode history. Durable metadata evidence is written
/// separately through the K.BA Journal Bridge; this collection is not a DB.
#[derive(Clone, Debug, PartialEq)]
pub struct DevelopmentalMemory {
    identity: DevelopmentalIdentityManifest,
    episodes: Vec<DevelopmentalEpisode>,
}

impl DevelopmentalMemory {
    pub fn new(identity: DevelopmentalIdentityManifest) -> Result<Self, DevelopmentalMemoryError> {
        identity.validate()?;
        Ok(Self {
            identity,
            episodes: Vec::new(),
        })
    }

    pub fn identity(&self) -> &DevelopmentalIdentityManifest {
        &self.identity
    }

    pub fn episodes(&self) -> &[DevelopmentalEpisode] {
        &self.episodes
    }

    pub fn active_phenotype_snapshot_ref(&self) -> &str {
        &self.identity.active_phenotype_snapshot_ref
    }

    /// Records an experiment without promoting its candidate or changing identity.
    pub fn append_episode(
        &mut self,
        episode: DevelopmentalEpisode,
    ) -> Result<usize, DevelopmentalMemoryError> {
        episode.validate()?;
        if episode.identity_id != self.identity.identity_id {
            return Err(DevelopmentalMemoryError::IdentityMismatch);
        }
        if episode.phenotype_snapshot_before != self.identity.active_phenotype_snapshot_ref {
            return Err(DevelopmentalMemoryError::ActivePhenotypeMismatch);
        }
        if self
            .episodes
            .iter()
            .any(|item| item.episode_id == episode.episode_id)
        {
            return Err(DevelopmentalMemoryError::DuplicateEpisode(
                episode.episode_id,
            ));
        }
        self.episodes.push(episode);
        Ok(self.episodes.len() - 1)
    }
}

fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectome::{ErrorMetrics, PlasticityDecision};

    fn identity() -> DevelopmentalIdentityManifest {
        DevelopmentalIdentityManifest {
            schema_version: 1,
            identity_id: "ba-test-organism".to_owned(),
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

    fn accepted_evaluation() -> ConnectomeEvaluation {
        ConnectomeEvaluation {
            base_revision: 4,
            candidate_revision: 5,
            training_case_count: 8,
            validation: ErrorMetrics {
                case_count: 4,
                mean_squared_error: 0.2,
                worst_case_squared_error: 0.4,
            },
            baseline: ErrorMetrics {
                case_count: 4,
                mean_squared_error: 0.5,
                worst_case_squared_error: 0.45,
            },
            mean_error_improvement: 0.3,
            worst_case_regression: -0.05,
            minimum_mean_error_improvement: 0.05,
            maximum_worst_case_regression: 0.02,
            decision: PlasticityDecision::AcceptedForReview,
        }
    }

    fn episode() -> DevelopmentalEpisode {
        DevelopmentalEpisode {
            episode_id: "episode-001".to_owned(),
            identity_id: "ba-test-organism".to_owned(),
            source_shadow_cycle_id: "shadow-cycle-001".to_owned(),
            adaptive_cycle_tick: 12,
            phenotype_snapshot_before: "phenotype:active-v1".to_owned(),
            phenotype_snapshot_candidate: "phenotype:candidate-v2".to_owned(),
            connectome_evaluation: accepted_evaluation(),
        }
    }

    #[test]
    fn identity_requires_all_three_independently_versioned_pillars() {
        assert!(identity().validate().is_ok());
        let mut missing = identity();
        missing
            .pillars
            .retain(|item| item.pillar != DevelopmentalPillar::Backbone);
        assert_eq!(
            missing.validate(),
            Err(DevelopmentalMemoryError::MissingPillar(
                DevelopmentalPillar::Backbone
            ))
        );
    }

    #[test]
    fn independently_validated_pillar_requires_digest_and_validation_reference() {
        let mut manifest = identity();
        manifest.pillars[0].maturity = PillarMaturity::IndependentlyValidated;
        assert_eq!(
            manifest.validate(),
            Err(DevelopmentalMemoryError::InvalidContentDigest(
                DevelopmentalPillar::NeuralDna
            ))
        );

        manifest.pillars[0].content_sha256 = Some("a".repeat(64));
        assert_eq!(
            manifest.validate(),
            Err(DevelopmentalMemoryError::InvalidPillarReference(
                DevelopmentalPillar::NeuralDna
            ))
        );

        manifest.pillars[0].validation_ref = Some("ci://run/123".to_owned());
        assert!(manifest.validate().is_ok());
    }

    #[test]
    fn memory_records_candidate_without_promoting_active_phenotype() {
        let mut memory = DevelopmentalMemory::new(identity()).unwrap();
        memory.append_episode(episode()).unwrap();
        assert_eq!(memory.episodes().len(), 1);
        assert_eq!(
            memory.active_phenotype_snapshot_ref(),
            "phenotype:active-v1"
        );
        assert_eq!(
            memory.episodes()[0].connectome_evaluation.decision,
            PlasticityDecision::AcceptedForReview
        );
    }

    #[test]
    fn memory_rejects_wrong_identity_active_snapshot_and_duplicate_episode() {
        let mut memory = DevelopmentalMemory::new(identity()).unwrap();
        let mut wrong_identity = episode();
        wrong_identity.identity_id = "other-organism".to_owned();
        assert_eq!(
            memory.append_episode(wrong_identity),
            Err(DevelopmentalMemoryError::IdentityMismatch)
        );

        let mut wrong_parent = episode();
        wrong_parent.phenotype_snapshot_before = "phenotype:other".to_owned();
        assert_eq!(
            memory.append_episode(wrong_parent),
            Err(DevelopmentalMemoryError::ActivePhenotypeMismatch)
        );

        memory.append_episode(episode()).unwrap();
        assert_eq!(
            memory.append_episode(episode()),
            Err(DevelopmentalMemoryError::DuplicateEpisode(
                "episode-001".to_owned()
            ))
        );
    }

    #[test]
    fn episode_cannot_claim_accepted_for_review_when_metrics_fail_the_gate() {
        let mut invalid = episode();
        invalid.connectome_evaluation.decision = PlasticityDecision::AcceptedForReview;
        invalid.connectome_evaluation.mean_error_improvement = -0.1;
        assert_eq!(
            invalid.validate(),
            Err(DevelopmentalMemoryError::InvalidEvaluation)
        );
    }
}
