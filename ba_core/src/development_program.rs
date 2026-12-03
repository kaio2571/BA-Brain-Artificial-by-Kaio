// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, review-gated developmental programs for the BA substrate.
//!
//! This module coordinates staged candidate evaluation. It does not mutate the
//! active phenotype, instantiate a genome, perform inheritance, or execute host
//! operations. Approval means a stage passed its independent evidence gate and
//! is accepted for a later integration decision; it is not automatic promotion.

use crate::developmental_memory::DevelopmentalPillar;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter};

pub const DEVELOPMENT_PROGRAM_SCHEMA_VERSION: u16 = 1;
pub const MAX_DEVELOPMENT_STAGES: usize = 64;
pub const MAX_STAGE_EVIDENCE_REFS: usize = 32;
pub const MAX_STAGE_REGION_COUNT: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub struct DevelopmentStageSpec {
    pub stage_id: String,
    pub pillar: DevelopmentalPillar,
    pub prerequisites: Vec<String>,
    pub required_evidence_refs: Vec<String>,
    pub minimum_validation_cases: u32,
    pub minimum_mean_region_fitness: f64,
    pub minimum_worst_region_fitness: f64,
    pub maximum_worst_region_regression: f64,
    pub minimum_retention_score: f64,
    pub minimum_resilience_score: f64,
    pub minimum_diversity_score: f64,
    pub maximum_resource_cost: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DevelopmentProgramSpec {
    pub schema_version: u16,
    pub program_id: String,
    pub identity_id: String,
    pub lineage_reference: String,
    pub active_phenotype_snapshot_ref: String,
    pub stages: Vec<DevelopmentStageSpec>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegionalFitnessObservation {
    pub region_id: u32,
    pub baseline_fitness: f64,
    pub candidate_fitness: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DevelopmentStageEvaluation {
    pub baseline_phenotype_snapshot_ref: String,
    pub candidate_phenotype_snapshot_ref: String,
    pub validation_case_count: u32,
    pub regional_fitness: Vec<RegionalFitnessObservation>,
    pub retention_score: f64,
    pub resilience_score: f64,
    pub diversity_score: f64,
    pub resource_cost: f64,
    pub evidence_refs: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DevelopmentFitnessVector {
    pub mean_region_fitness: f64,
    pub worst_region_fitness: f64,
    /// Largest per-region decrease from baseline to candidate; negative changes
    /// are improvements and are reported as zero regression.
    pub worst_region_regression: f64,
    pub retention_score: f64,
    pub resilience_score: f64,
    pub diversity_score: f64,
    pub resource_cost: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DevelopmentStageStatus {
    Pending,
    InProgress,
    AcceptedForReview,
    Rejected,
    Approved,
    RolledBack,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DevelopmentStageRecord {
    pub specification: DevelopmentStageSpec,
    pub status: DevelopmentStageStatus,
    pub evaluation: Option<DevelopmentStageEvaluation>,
    pub fitness: Option<DevelopmentFitnessVector>,
    pub approval_ref: Option<String>,
    pub rollback_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DevelopmentProgramError {
    UnsupportedSchema,
    InvalidProgramIdentity,
    InvalidStageCount,
    InvalidStageId(String),
    DuplicateStage(String),
    UnknownPrerequisite {
        stage_id: String,
        prerequisite: String,
    },
    DuplicatePrerequisite {
        stage_id: String,
        prerequisite: String,
    },
    CyclicPrerequisites,
    InvalidStagePolicy(String),
    StageNotFound(String),
    PrerequisitesNotApproved(String),
    InvalidStageTransition {
        stage_id: String,
        from: DevelopmentStageStatus,
        action: &'static str,
    },
    InvalidReference(&'static str),
    StaleBaseline,
    InvalidEvaluation(&'static str),
    TooManyRegions,
}

impl Display for DevelopmentProgramError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for DevelopmentProgramError {}

/// An explicit program identity and immutable active phenotype reference plus
/// an ordered set of independently evaluated development stages.
#[derive(Clone, Debug, PartialEq)]
pub struct DevelopmentProgram {
    schema_version: u16,
    program_id: String,
    identity_id: String,
    lineage_reference: String,
    active_phenotype_snapshot_ref: String,
    stages: BTreeMap<String, DevelopmentStageRecord>,
}

impl DevelopmentProgram {
    pub fn new(specification: DevelopmentProgramSpec) -> Result<Self, DevelopmentProgramError> {
        if specification.schema_version != DEVELOPMENT_PROGRAM_SCHEMA_VERSION {
            return Err(DevelopmentProgramError::UnsupportedSchema);
        }
        validate_reference(&specification.program_id, "program_id")?;
        validate_reference(&specification.identity_id, "identity_id")?;
        validate_reference(&specification.lineage_reference, "lineage_reference")?;
        validate_reference(
            &specification.active_phenotype_snapshot_ref,
            "active_phenotype_snapshot_ref",
        )?;
        if specification.stages.is_empty() || specification.stages.len() > MAX_DEVELOPMENT_STAGES {
            return Err(DevelopmentProgramError::InvalidStageCount);
        }

        let mut specs = BTreeMap::new();
        for stage in specification.stages {
            validate_stage_spec(&stage)?;
            let stage_id = stage.stage_id.clone();
            if specs.insert(stage_id.clone(), stage).is_some() {
                return Err(DevelopmentProgramError::DuplicateStage(stage_id));
            }
        }

        for (stage_id, stage) in &specs {
            let mut seen = BTreeSet::new();
            for prerequisite in &stage.prerequisites {
                if !seen.insert(prerequisite) {
                    return Err(DevelopmentProgramError::DuplicatePrerequisite {
                        stage_id: stage_id.clone(),
                        prerequisite: prerequisite.clone(),
                    });
                }
                if !specs.contains_key(prerequisite) {
                    return Err(DevelopmentProgramError::UnknownPrerequisite {
                        stage_id: stage_id.clone(),
                        prerequisite: prerequisite.clone(),
                    });
                }
            }
        }
        validate_acyclic(&specs)?;

        let stages = specs
            .into_iter()
            .map(|(stage_id, specification)| {
                (
                    stage_id,
                    DevelopmentStageRecord {
                        specification,
                        status: DevelopmentStageStatus::Pending,
                        evaluation: None,
                        fitness: None,
                        approval_ref: None,
                        rollback_ref: None,
                    },
                )
            })
            .collect();

        Ok(Self {
            schema_version: specification.schema_version,
            program_id: specification.program_id,
            identity_id: specification.identity_id,
            lineage_reference: specification.lineage_reference,
            active_phenotype_snapshot_ref: specification.active_phenotype_snapshot_ref,
            stages,
        })
    }

    pub fn schema_version(&self) -> u16 {
        self.schema_version
    }

    pub fn program_id(&self) -> &str {
        &self.program_id
    }

    pub fn identity_id(&self) -> &str {
        &self.identity_id
    }

    pub fn lineage_reference(&self) -> &str {
        &self.lineage_reference
    }

    /// The active phenotype is immutable within this program. This module has
    /// no method that promotes a candidate into the active state.
    pub fn active_phenotype_snapshot_ref(&self) -> &str {
        &self.active_phenotype_snapshot_ref
    }

    pub fn stages(&self) -> impl Iterator<Item = &DevelopmentStageRecord> {
        self.stages.values()
    }

    pub fn stage(&self, stage_id: &str) -> Option<&DevelopmentStageRecord> {
        self.stages.get(stage_id)
    }

    /// Return pending stages whose dependencies have all been explicitly approved.
    pub fn ready_stage_ids(&self) -> Vec<String> {
        self.stages
            .iter()
            .filter(|(_, record)| {
                record.status == DevelopmentStageStatus::Pending
                    && record.specification.prerequisites.iter().all(|dependency| {
                        self.stages
                            .get(dependency)
                            .is_some_and(|item| item.status == DevelopmentStageStatus::Approved)
                    })
            })
            .map(|(stage_id, _)| stage_id.clone())
            .collect()
    }

    pub fn begin_stage(&mut self, stage_id: &str) -> Result<(), DevelopmentProgramError> {
        let record = self
            .stages
            .get(stage_id)
            .ok_or_else(|| DevelopmentProgramError::StageNotFound(stage_id.to_owned()))?;
        if record.status != DevelopmentStageStatus::Pending {
            return Err(DevelopmentProgramError::InvalidStageTransition {
                stage_id: stage_id.to_owned(),
                from: record.status,
                action: "begin",
            });
        }
        if record.specification.prerequisites.iter().any(|dependency| {
            self.stages
                .get(dependency)
                .map_or(true, |item| item.status != DevelopmentStageStatus::Approved)
        }) {
            return Err(DevelopmentProgramError::PrerequisitesNotApproved(
                stage_id.to_owned(),
            ));
        }
        self.stages
            .get_mut(stage_id)
            .expect("stage was validated")
            .status = DevelopmentStageStatus::InProgress;
        Ok(())
    }

    pub fn evaluate_stage(
        &mut self,
        stage_id: &str,
        evaluation: DevelopmentStageEvaluation,
    ) -> Result<DevelopmentStageStatus, DevelopmentProgramError> {
        let record = self
            .stages
            .get(stage_id)
            .ok_or_else(|| DevelopmentProgramError::StageNotFound(stage_id.to_owned()))?;
        if record.status != DevelopmentStageStatus::InProgress {
            return Err(DevelopmentProgramError::InvalidStageTransition {
                stage_id: stage_id.to_owned(),
                from: record.status,
                action: "evaluate",
            });
        }
        if evaluation.baseline_phenotype_snapshot_ref != self.active_phenotype_snapshot_ref {
            return Err(DevelopmentProgramError::StaleBaseline);
        }
        validate_evaluation(&evaluation)?;

        let fitness = derive_fitness(&evaluation);
        let policy = &record.specification;
        let evidence_present = policy.required_evidence_refs.iter().all(|required| {
            evaluation
                .evidence_refs
                .iter()
                .any(|provided| provided == required)
        });
        let accepted = evidence_present
            && evaluation.validation_case_count >= policy.minimum_validation_cases
            && fitness.mean_region_fitness >= policy.minimum_mean_region_fitness
            && fitness.worst_region_fitness >= policy.minimum_worst_region_fitness
            && fitness.worst_region_regression <= policy.maximum_worst_region_regression
            && fitness.retention_score >= policy.minimum_retention_score
            && fitness.resilience_score >= policy.minimum_resilience_score
            && fitness.diversity_score >= policy.minimum_diversity_score
            && fitness.resource_cost <= policy.maximum_resource_cost;

        let record = self.stages.get_mut(stage_id).expect("stage was validated");
        record.fitness = Some(fitness);
        record.evaluation = Some(evaluation);
        record.status = if accepted {
            DevelopmentStageStatus::AcceptedForReview
        } else {
            DevelopmentStageStatus::Rejected
        };
        Ok(record.status)
    }

    /// Human/review authority is explicit: even a stage meeting all numeric gates
    /// remains a candidate until a separate approval reference is recorded.
    pub fn approve_stage(
        &mut self,
        stage_id: &str,
        approval_ref: &str,
    ) -> Result<(), DevelopmentProgramError> {
        validate_reference(approval_ref, "approval_ref")?;
        let record = self
            .stages
            .get_mut(stage_id)
            .ok_or_else(|| DevelopmentProgramError::StageNotFound(stage_id.to_owned()))?;
        if record.status != DevelopmentStageStatus::AcceptedForReview {
            return Err(DevelopmentProgramError::InvalidStageTransition {
                stage_id: stage_id.to_owned(),
                from: record.status,
                action: "approve",
            });
        }
        record.approval_ref = Some(approval_ref.to_owned());
        record.status = DevelopmentStageStatus::Approved;
        Ok(())
    }

    /// Discard a candidate stage while preserving active phenotype and lineage.
    pub fn rollback_stage(
        &mut self,
        stage_id: &str,
        rollback_ref: &str,
    ) -> Result<(), DevelopmentProgramError> {
        validate_reference(rollback_ref, "rollback_ref")?;
        let record = self
            .stages
            .get_mut(stage_id)
            .ok_or_else(|| DevelopmentProgramError::StageNotFound(stage_id.to_owned()))?;
        if !matches!(
            record.status,
            DevelopmentStageStatus::InProgress
                | DevelopmentStageStatus::AcceptedForReview
                | DevelopmentStageStatus::Rejected
                | DevelopmentStageStatus::Approved
        ) {
            return Err(DevelopmentProgramError::InvalidStageTransition {
                stage_id: stage_id.to_owned(),
                from: record.status,
                action: "rollback",
            });
        }
        record.rollback_ref = Some(rollback_ref.to_owned());
        record.status = DevelopmentStageStatus::RolledBack;
        Ok(())
    }
}

fn validate_stage_spec(stage: &DevelopmentStageSpec) -> Result<(), DevelopmentProgramError> {
    validate_reference(&stage.stage_id, "stage_id")?;
    if stage.minimum_validation_cases == 0
        || stage.required_evidence_refs.is_empty()
        || stage.required_evidence_refs.len() > MAX_STAGE_EVIDENCE_REFS
        || stage.prerequisites.len() > MAX_DEVELOPMENT_STAGES
        || !valid_unit_interval(stage.minimum_mean_region_fitness)
        || !valid_unit_interval(stage.minimum_worst_region_fitness)
        || !valid_unit_interval(stage.maximum_worst_region_regression)
        || !valid_unit_interval(stage.minimum_retention_score)
        || !valid_unit_interval(stage.minimum_resilience_score)
        || !valid_unit_interval(stage.minimum_diversity_score)
        || !stage.maximum_resource_cost.is_finite()
        || stage.maximum_resource_cost < 0.0
    {
        return Err(DevelopmentProgramError::InvalidStagePolicy(
            stage.stage_id.clone(),
        ));
    }
    let mut evidence_refs = BTreeSet::new();
    for reference in &stage.required_evidence_refs {
        validate_reference(reference, "required_evidence_ref")?;
        if !evidence_refs.insert(reference) {
            return Err(DevelopmentProgramError::InvalidStagePolicy(
                stage.stage_id.clone(),
            ));
        }
    }
    for prerequisite in &stage.prerequisites {
        validate_reference(prerequisite, "prerequisite")?;
    }
    Ok(())
}

fn validate_evaluation(
    evaluation: &DevelopmentStageEvaluation,
) -> Result<(), DevelopmentProgramError> {
    validate_reference(
        &evaluation.baseline_phenotype_snapshot_ref,
        "baseline_phenotype_snapshot_ref",
    )?;
    validate_reference(
        &evaluation.candidate_phenotype_snapshot_ref,
        "candidate_phenotype_snapshot_ref",
    )?;
    if evaluation.baseline_phenotype_snapshot_ref == evaluation.candidate_phenotype_snapshot_ref {
        return Err(DevelopmentProgramError::InvalidEvaluation(
            "candidate_must_differ_from_baseline",
        ));
    }
    if evaluation.validation_case_count == 0 || evaluation.regional_fitness.is_empty() {
        return Err(DevelopmentProgramError::InvalidEvaluation(
            "validation_cases_or_regions",
        ));
    }
    if evaluation.regional_fitness.len() > MAX_STAGE_REGION_COUNT {
        return Err(DevelopmentProgramError::TooManyRegions);
    }
    if !valid_unit_interval(evaluation.retention_score)
        || !valid_unit_interval(evaluation.resilience_score)
        || !valid_unit_interval(evaluation.diversity_score)
        || !evaluation.resource_cost.is_finite()
        || evaluation.resource_cost < 0.0
    {
        return Err(DevelopmentProgramError::InvalidEvaluation(
            "fitness_or_resource_domain",
        ));
    }
    let mut region_ids = BTreeSet::new();
    for region in &evaluation.regional_fitness {
        if !region_ids.insert(region.region_id)
            || !valid_unit_interval(region.baseline_fitness)
            || !valid_unit_interval(region.candidate_fitness)
        {
            return Err(DevelopmentProgramError::InvalidEvaluation(
                "regional_fitness",
            ));
        }
    }
    if evaluation.evidence_refs.is_empty()
        || evaluation.evidence_refs.len() > MAX_STAGE_EVIDENCE_REFS
    {
        return Err(DevelopmentProgramError::InvalidEvaluation("evidence_refs"));
    }
    let mut evidence_refs = BTreeSet::new();
    for reference in &evaluation.evidence_refs {
        validate_reference(reference, "evidence_ref")?;
        if !evidence_refs.insert(reference) {
            return Err(DevelopmentProgramError::InvalidEvaluation(
                "duplicate_evidence_ref",
            ));
        }
    }
    Ok(())
}

fn derive_fitness(evaluation: &DevelopmentStageEvaluation) -> DevelopmentFitnessVector {
    let region_count = evaluation.regional_fitness.len() as f64;
    let mean_region_fitness = evaluation
        .regional_fitness
        .iter()
        .map(|region| region.candidate_fitness)
        .sum::<f64>()
        / region_count;
    let worst_region_fitness = evaluation
        .regional_fitness
        .iter()
        .map(|region| region.candidate_fitness)
        .fold(1.0_f64, f64::min);
    let worst_region_regression = evaluation
        .regional_fitness
        .iter()
        .map(|region| (region.baseline_fitness - region.candidate_fitness).max(0.0))
        .fold(0.0_f64, f64::max);

    DevelopmentFitnessVector {
        mean_region_fitness,
        worst_region_fitness,
        worst_region_regression,
        retention_score: evaluation.retention_score,
        resilience_score: evaluation.resilience_score,
        diversity_score: evaluation.diversity_score,
        resource_cost: evaluation.resource_cost,
    }
}

fn validate_acyclic(
    specifications: &BTreeMap<String, DevelopmentStageSpec>,
) -> Result<(), DevelopmentProgramError> {
    let mut indegree = specifications
        .iter()
        .map(|(id, stage)| (id.clone(), stage.prerequisites.len()))
        .collect::<BTreeMap<_, _>>();
    let mut dependents = BTreeMap::<String, Vec<String>>::new();
    for (stage_id, stage) in specifications {
        for prerequisite in &stage.prerequisites {
            dependents
                .entry(prerequisite.clone())
                .or_default()
                .push(stage_id.clone());
        }
    }

    let mut ready = indegree
        .iter()
        .filter(|(_, degree)| **degree == 0)
        .map(|(id, _)| id.clone())
        .collect::<BTreeSet<_>>();
    let mut visited = 0usize;
    while let Some(current) = ready.pop_first() {
        visited += 1;
        if let Some(children) = dependents.get(&current) {
            for child in children {
                let degree = indegree.get_mut(child).expect("known dependent stage");
                *degree -= 1;
                if *degree == 0 {
                    ready.insert(child.clone());
                }
            }
        }
    }
    if visited != specifications.len() {
        return Err(DevelopmentProgramError::CyclicPrerequisites);
    }
    Ok(())
}

fn validate_reference(value: &str, field: &'static str) -> Result<(), DevelopmentProgramError> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
    {
        return Err(DevelopmentProgramError::InvalidReference(field));
    }
    Ok(())
}

fn valid_unit_interval(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(
        stage_id: &str,
        pillar: DevelopmentalPillar,
        prerequisites: Vec<&str>,
    ) -> DevelopmentStageSpec {
        DevelopmentStageSpec {
            stage_id: stage_id.to_owned(),
            pillar,
            prerequisites: prerequisites.into_iter().map(str::to_owned).collect(),
            required_evidence_refs: vec![format!("validation:{stage_id}")],
            minimum_validation_cases: 4,
            minimum_mean_region_fitness: 0.70,
            minimum_worst_region_fitness: 0.60,
            maximum_worst_region_regression: 0.10,
            minimum_retention_score: 0.70,
            minimum_resilience_score: 0.70,
            minimum_diversity_score: 0.50,
            maximum_resource_cost: 10.0,
        }
    }

    fn program(stages: Vec<DevelopmentStageSpec>) -> DevelopmentProgram {
        DevelopmentProgram::new(DevelopmentProgramSpec {
            schema_version: DEVELOPMENT_PROGRAM_SCHEMA_VERSION,
            program_id: "program-45-v1".to_owned(),
            identity_id: "ba-organism-001".to_owned(),
            lineage_reference: "lineage:root-v1".to_owned(),
            active_phenotype_snapshot_ref: "phenotype:active-v1".to_owned(),
            stages,
        })
        .unwrap()
    }

    fn evaluation(stage_id: &str, candidate_snapshot: &str) -> DevelopmentStageEvaluation {
        DevelopmentStageEvaluation {
            baseline_phenotype_snapshot_ref: "phenotype:active-v1".to_owned(),
            candidate_phenotype_snapshot_ref: candidate_snapshot.to_owned(),
            validation_case_count: 8,
            regional_fitness: vec![
                RegionalFitnessObservation {
                    region_id: 1,
                    baseline_fitness: 0.75,
                    candidate_fitness: 0.80,
                },
                RegionalFitnessObservation {
                    region_id: 2,
                    baseline_fitness: 0.70,
                    candidate_fitness: 0.74,
                },
            ],
            retention_score: 0.85,
            resilience_score: 0.80,
            diversity_score: 0.65,
            resource_cost: 4.0,
            evidence_refs: vec![format!("validation:{stage_id}")],
        }
    }

    #[test]
    fn staged_prerequisites_require_independent_approval() {
        let mut program = program(vec![
            stage("substrate", DevelopmentalPillar::Backbone, vec![]),
            stage(
                "differentiation",
                DevelopmentalPillar::NeuralStem,
                vec!["substrate"],
            ),
        ]);
        assert_eq!(program.ready_stage_ids(), vec!["substrate"]);
        assert_eq!(
            program.begin_stage("differentiation"),
            Err(DevelopmentProgramError::PrerequisitesNotApproved(
                "differentiation".to_owned()
            ))
        );
        program.begin_stage("substrate").unwrap();
        assert_eq!(
            program
                .evaluate_stage(
                    "substrate",
                    evaluation("substrate", "phenotype:candidate-v2")
                )
                .unwrap(),
            DevelopmentStageStatus::AcceptedForReview
        );
        assert!(program.ready_stage_ids().is_empty());
        program
            .approve_stage("substrate", "approval:substrate-review-1")
            .unwrap();
        assert_eq!(program.ready_stage_ids(), vec!["differentiation"]);
    }

    #[test]
    fn candidate_is_not_promoted_when_evaluation_passes_or_is_approved() {
        let mut program = program(vec![stage(
            "neural-stem",
            DevelopmentalPillar::NeuralStem,
            vec![],
        )]);
        program.begin_stage("neural-stem").unwrap();
        assert_eq!(
            program
                .evaluate_stage(
                    "neural-stem",
                    evaluation("neural-stem", "phenotype:candidate-v2")
                )
                .unwrap(),
            DevelopmentStageStatus::AcceptedForReview
        );
        assert_eq!(
            program.active_phenotype_snapshot_ref(),
            "phenotype:active-v1"
        );
        program
            .approve_stage("neural-stem", "approval:review-001")
            .unwrap();
        assert_eq!(
            program.active_phenotype_snapshot_ref(),
            "phenotype:active-v1"
        );
    }

    #[test]
    fn worst_region_regression_rejects_candidate_despite_high_mean() {
        let mut program = program(vec![stage(
            "connectome",
            DevelopmentalPillar::Backbone,
            vec![],
        )]);
        program.begin_stage("connectome").unwrap();
        let mut candidate = evaluation("connectome", "phenotype:candidate-v2");
        candidate.regional_fitness[1].candidate_fitness = 0.10;
        assert_eq!(
            program.evaluate_stage("connectome", candidate).unwrap(),
            DevelopmentStageStatus::Rejected
        );
        assert_eq!(
            program.active_phenotype_snapshot_ref(),
            "phenotype:active-v1"
        );
    }

    #[test]
    fn stale_baseline_cannot_be_used_for_a_candidate() {
        let mut program = program(vec![stage(
            "neural-dna",
            DevelopmentalPillar::NeuralDna,
            vec![],
        )]);
        program.begin_stage("neural-dna").unwrap();
        let mut candidate = evaluation("neural-dna", "phenotype:candidate-v2");
        candidate.baseline_phenotype_snapshot_ref = "phenotype:old-baseline".to_owned();
        assert_eq!(
            program.evaluate_stage("neural-dna", candidate),
            Err(DevelopmentProgramError::StaleBaseline)
        );
        assert_eq!(
            program.stage("neural-dna").unwrap().status,
            DevelopmentStageStatus::InProgress
        );
    }

    #[test]
    fn rollback_discards_candidate_without_changing_active_identity() {
        let mut program = program(vec![stage(
            "dna-experiment",
            DevelopmentalPillar::NeuralDna,
            vec![],
        )]);
        program.begin_stage("dna-experiment").unwrap();
        program
            .rollback_stage("dna-experiment", "rollback:test-rejected-candidate")
            .unwrap();
        assert_eq!(
            program.stage("dna-experiment").unwrap().status,
            DevelopmentStageStatus::RolledBack
        );
        assert_eq!(
            program.active_phenotype_snapshot_ref(),
            "phenotype:active-v1"
        );
        assert_eq!(program.identity_id(), "ba-organism-001");
        assert_eq!(program.lineage_reference(), "lineage:root-v1");
    }

    #[test]
    fn cyclic_programs_are_rejected_before_creation() {
        let mut first = stage("first", DevelopmentalPillar::NeuralDna, vec!["second"]);
        first.required_evidence_refs = vec!["validation:first".to_owned()];
        assert_eq!(
            DevelopmentProgram::new(DevelopmentProgramSpec {
                schema_version: DEVELOPMENT_PROGRAM_SCHEMA_VERSION,
                program_id: "program-cycle".to_owned(),
                identity_id: "ba-organism-001".to_owned(),
                lineage_reference: "lineage:root-v1".to_owned(),
                active_phenotype_snapshot_ref: "phenotype:active-v1".to_owned(),
                stages: vec![
                    first,
                    stage("second", DevelopmentalPillar::NeuralStem, vec!["first"]),
                ],
            }),
            Err(DevelopmentProgramError::CyclicPrerequisites)
        );
    }

    #[test]
    fn failed_numeric_gate_is_terminal_until_explicit_rollback() {
        let mut program = program(vec![stage(
            "backbone",
            DevelopmentalPillar::Backbone,
            vec![],
        )]);
        program.begin_stage("backbone").unwrap();
        let mut candidate = evaluation("backbone", "phenotype:candidate-v2");
        candidate.resilience_score = 0.1;
        assert_eq!(
            program.evaluate_stage("backbone", candidate).unwrap(),
            DevelopmentStageStatus::Rejected
        );
        assert_eq!(
            program.begin_stage("backbone"),
            Err(DevelopmentProgramError::InvalidStageTransition {
                stage_id: "backbone".to_owned(),
                from: DevelopmentStageStatus::Rejected,
                action: "begin",
            })
        );
    }
}
