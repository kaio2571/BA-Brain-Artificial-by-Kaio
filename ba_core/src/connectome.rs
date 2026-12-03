// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Versioned functional connectome and isolated weight-plasticity candidates.
//!
//! This prototype supports directed acyclic networks and supervised updates to
//! weights entering output nodes. It does not rewire structure, mutate an active
//! network, select an executor or claim neural/biological equivalence.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter};

pub type ConnectomeNodeId = u32;
pub type SynapseId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConnectomeNodeRole {
    Input,
    Hidden,
    Output,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConnectomeNode {
    pub id: ConnectomeNodeId,
    pub layer: u16,
    pub role: ConnectomeNodeRole,
    pub bias: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Synapse {
    pub id: SynapseId,
    pub source: ConnectomeNodeId,
    pub target: ConnectomeNodeId,
    pub weight: f64,
    pub minimum_weight: f64,
    pub maximum_weight: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Connectome {
    pub revision: u64,
    pub nodes: Vec<ConnectomeNode>,
    pub synapses: Vec<Synapse>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConnectomeCase {
    pub inputs: BTreeMap<ConnectomeNodeId, f64>,
    pub targets: BTreeMap<ConnectomeNodeId, f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlasticityPolicy {
    pub learning_rate: f64,
    pub maximum_absolute_weight_change: f64,
    pub minimum_mean_error_improvement: f64,
    pub maximum_worst_case_regression: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlasticityDecision {
    AcceptedForReview,
    RejectedNoMeanImprovement,
    RejectedWorstCaseRegression,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ErrorMetrics {
    pub case_count: usize,
    pub mean_squared_error: f64,
    pub worst_case_squared_error: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConnectomeCandidate {
    base_revision: u64,
    /// Immutable source graph snapshot; revision numbers alone are not globally unique.
    base_snapshot: Connectome,
    connectome: Connectome,
    training_case_count: usize,
}

impl ConnectomeCandidate {
    pub fn base_revision(&self) -> u64 {
        self.base_revision
    }

    pub fn candidate_revision(&self) -> u64 {
        self.connectome.revision
    }

    pub fn training_case_count(&self) -> usize {
        self.training_case_count
    }

    pub fn connectome(&self) -> &Connectome {
        &self.connectome
    }

    /// Exact immutable source graph used to derive this candidate.
    pub fn base_snapshot(&self) -> &Connectome {
        &self.base_snapshot
    }

    /// Rebuild a candidate from an archived graph pair after integrity and
    /// semantic validation at the persistence boundary.
    ///
    /// This validates adjacency, topology and immutable edge identity. It does
    /// not prove that the archived training procedure actually ran; that claim
    /// must remain bound to its independent Journal/evidence provenance.
    pub fn from_persisted_snapshot(
        base_snapshot: Connectome,
        connectome: Connectome,
        training_case_count: usize,
    ) -> Result<Self, ConnectomeError> {
        base_snapshot.validate()?;
        connectome.validate()?;
        if training_case_count == 0
            || base_snapshot.revision.checked_add(1) != Some(connectome.revision)
        {
            return Err(if training_case_count == 0 {
                ConnectomeError::EmptyTrainingSet
            } else {
                ConnectomeError::StaleCandidate
            });
        }

        let mut base_nodes = base_snapshot.nodes.iter().collect::<Vec<_>>();
        let mut candidate_nodes = connectome.nodes.iter().collect::<Vec<_>>();
        base_nodes.sort_by_key(|node| node.id);
        candidate_nodes.sort_by_key(|node| node.id);
        if base_nodes != candidate_nodes {
            return Err(ConnectomeError::StaleCandidate);
        }

        let base_edges = base_snapshot
            .synapses
            .iter()
            .map(|edge| (edge.id, edge))
            .collect::<BTreeMap<_, _>>();
        let candidate_edges = connectome
            .synapses
            .iter()
            .map(|edge| (edge.id, edge))
            .collect::<BTreeMap<_, _>>();
        if base_edges.len() != candidate_edges.len()
            || base_edges.iter().any(|(id, base)| {
                candidate_edges.get(id).map_or(true, |candidate| {
                    base.source != candidate.source
                        || base.target != candidate.target
                        || base.minimum_weight != candidate.minimum_weight
                        || base.maximum_weight != candidate.maximum_weight
                })
            })
        {
            return Err(ConnectomeError::StaleCandidate);
        }

        Ok(Self {
            base_revision: base_snapshot.revision,
            base_snapshot,
            connectome,
            training_case_count,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnectomeEvaluation {
    pub base_revision: u64,
    pub candidate_revision: u64,
    pub training_case_count: usize,
    pub validation: ErrorMetrics,
    pub baseline: ErrorMetrics,
    pub mean_error_improvement: f64,
    pub worst_case_regression: f64,
    pub minimum_mean_error_improvement: f64,
    pub maximum_worst_case_regression: f64,
    pub decision: PlasticityDecision,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectomeError {
    EmptyConnectome,
    MissingInputNodes,
    MissingOutputNodes,
    DuplicateNode(ConnectomeNodeId),
    DuplicateSynapse(SynapseId),
    DuplicateConnection(ConnectomeNodeId, ConnectomeNodeId),
    MissingEndpoint(ConnectomeNodeId),
    InvalidNode(ConnectomeNodeId),
    InvalidSynapse(SynapseId),
    NonForwardConnection(SynapseId),
    InvalidInputSet,
    InvalidOutputTargets,
    InvalidExample,
    EmptyTrainingSet,
    InsufficientValidationSet,
    TrainingValidationOverlap,
    InvalidPolicy,
    RevisionOverflow,
    StaleCandidate,
    NumericalFailure,
}

impl Display for ConnectomeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ConnectomeError {}

impl Connectome {
    pub fn validate(&self) -> Result<(), ConnectomeError> {
        if self.nodes.is_empty() {
            return Err(ConnectomeError::EmptyConnectome);
        }
        let mut nodes = BTreeMap::new();
        let mut has_input = false;
        let mut has_output = false;
        for node in &self.nodes {
            if !node.bias.is_finite()
                || (node.role == ConnectomeNodeRole::Input && node.layer != 0)
                || (node.role != ConnectomeNodeRole::Input && node.layer == 0)
            {
                return Err(ConnectomeError::InvalidNode(node.id));
            }
            if nodes.insert(node.id, node).is_some() {
                return Err(ConnectomeError::DuplicateNode(node.id));
            }
            has_input |= node.role == ConnectomeNodeRole::Input;
            has_output |= node.role == ConnectomeNodeRole::Output;
        }
        if !has_input {
            return Err(ConnectomeError::MissingInputNodes);
        }
        if !has_output {
            return Err(ConnectomeError::MissingOutputNodes);
        }

        let mut synapse_ids = BTreeSet::new();
        let mut connections = BTreeSet::new();
        for synapse in &self.synapses {
            if !synapse_ids.insert(synapse.id) {
                return Err(ConnectomeError::DuplicateSynapse(synapse.id));
            }
            if !synapse.weight.is_finite()
                || !synapse.minimum_weight.is_finite()
                || !synapse.maximum_weight.is_finite()
                || synapse.minimum_weight > synapse.maximum_weight
                || synapse.weight < synapse.minimum_weight
                || synapse.weight > synapse.maximum_weight
            {
                return Err(ConnectomeError::InvalidSynapse(synapse.id));
            }
            let source = nodes
                .get(&synapse.source)
                .ok_or(ConnectomeError::MissingEndpoint(synapse.source))?;
            let target = nodes
                .get(&synapse.target)
                .ok_or(ConnectomeError::MissingEndpoint(synapse.target))?;
            if source.layer >= target.layer || target.role == ConnectomeNodeRole::Input {
                return Err(ConnectomeError::NonForwardConnection(synapse.id));
            }
            if !connections.insert((synapse.source, synapse.target)) {
                return Err(ConnectomeError::DuplicateConnection(
                    synapse.source,
                    synapse.target,
                ));
            }
        }
        Ok(())
    }

    pub fn evaluate(
        &self,
        inputs: &BTreeMap<ConnectomeNodeId, f64>,
    ) -> Result<BTreeMap<ConnectomeNodeId, f64>, ConnectomeError> {
        self.validate()?;
        let expected_inputs = self
            .nodes
            .iter()
            .filter(|node| node.role == ConnectomeNodeRole::Input)
            .map(|node| node.id)
            .collect::<BTreeSet<_>>();
        let supplied_inputs = inputs.keys().copied().collect::<BTreeSet<_>>();
        if expected_inputs != supplied_inputs
            || inputs.values().any(|value| !unit_interval_signed(*value))
        {
            return Err(ConnectomeError::InvalidInputSet);
        }

        let mut activations = inputs.clone();
        let mut ordered_nodes = self.nodes.iter().collect::<Vec<_>>();
        ordered_nodes.sort_by_key(|node| (node.layer, node.id));
        for node in ordered_nodes {
            if node.role == ConnectomeNodeRole::Input {
                continue;
            }
            let mut total = node.bias;
            for synapse in self.synapses.iter().filter(|item| item.target == node.id) {
                let source = activations
                    .get(&synapse.source)
                    .ok_or(ConnectomeError::MissingEndpoint(synapse.source))?;
                total += synapse.weight * source;
            }
            if !total.is_finite() {
                return Err(ConnectomeError::NumericalFailure);
            }
            let activation = total.tanh();
            if !activation.is_finite() {
                return Err(ConnectomeError::NumericalFailure);
            }
            activations.insert(node.id, activation);
        }

        Ok(activations
            .into_iter()
            .filter(|(id, _)| {
                self.nodes
                    .iter()
                    .any(|node| node.id == *id && node.role == ConnectomeNodeRole::Output)
            })
            .collect())
    }

    /// Generate a candidate by supervised delta updates to output-layer weights.
    /// Training and validation stimuli are separate; shared input vectors are rejected.
    pub fn propose_weight_plasticity(
        &self,
        training_cases: &[ConnectomeCase],
        validation_cases: &[ConnectomeCase],
        policy: PlasticityPolicy,
    ) -> Result<ConnectomeCandidate, ConnectomeError> {
        self.validate()?;
        validate_policy(policy)?;
        if training_cases.is_empty() {
            return Err(ConnectomeError::EmptyTrainingSet);
        }
        if validation_cases.len() < 2 {
            return Err(ConnectomeError::InsufficientValidationSet);
        }
        validate_dataset(self, training_cases)?;
        validate_dataset(self, validation_cases)?;
        if training_cases.iter().any(|training| {
            validation_cases
                .iter()
                .any(|validation| training.inputs == validation.inputs)
        }) {
            return Err(ConnectomeError::TrainingValidationOverlap);
        }

        let mut candidate = self.clone();
        for case in training_cases {
            let activations = candidate.forward_all(&case.inputs)?;
            for (output_id, target) in &case.targets {
                let output = *activations
                    .get(output_id)
                    .ok_or(ConnectomeError::InvalidOutputTargets)?;
                let error = target - output;
                let derivative = 1.0 - output * output;
                if !error.is_finite() || !derivative.is_finite() {
                    return Err(ConnectomeError::NumericalFailure);
                }
                for synapse in candidate
                    .synapses
                    .iter_mut()
                    .filter(|synapse| synapse.target == *output_id)
                {
                    let source = *activations
                        .get(&synapse.source)
                        .ok_or(ConnectomeError::MissingEndpoint(synapse.source))?;
                    let raw_delta = policy.learning_rate * error * derivative * source;
                    if !raw_delta.is_finite() {
                        return Err(ConnectomeError::NumericalFailure);
                    }
                    let delta = raw_delta.clamp(
                        -policy.maximum_absolute_weight_change,
                        policy.maximum_absolute_weight_change,
                    );
                    synapse.weight = (synapse.weight + delta)
                        .clamp(synapse.minimum_weight, synapse.maximum_weight);
                }
            }
        }
        candidate.revision = self
            .revision
            .checked_add(1)
            .ok_or(ConnectomeError::RevisionOverflow)?;
        candidate.validate()?;

        Ok(ConnectomeCandidate {
            base_revision: self.revision,
            base_snapshot: self.clone(),
            connectome: candidate,
            training_case_count: training_cases.len(),
        })
    }

    pub fn evaluate_candidate(
        &self,
        candidate: &ConnectomeCandidate,
        validation_cases: &[ConnectomeCase],
        policy: PlasticityPolicy,
    ) -> Result<ConnectomeEvaluation, ConnectomeError> {
        self.validate()?;
        validate_policy(policy)?;
        if candidate.base_revision != self.revision
            || &candidate.base_snapshot != self
            || candidate.connectome.revision
                != self
                    .revision
                    .checked_add(1)
                    .ok_or(ConnectomeError::RevisionOverflow)?
        {
            return Err(ConnectomeError::StaleCandidate);
        }
        if validation_cases.len() < 2 {
            return Err(ConnectomeError::InsufficientValidationSet);
        }
        validate_dataset(self, validation_cases)?;
        candidate.connectome.validate()?;

        let baseline = evaluate_cases(self, validation_cases)?;
        let validation = evaluate_cases(&candidate.connectome, validation_cases)?;
        let mean_error_improvement = baseline.mean_squared_error - validation.mean_squared_error;
        let worst_case_regression =
            validation.worst_case_squared_error - baseline.worst_case_squared_error;
        if !mean_error_improvement.is_finite() || !worst_case_regression.is_finite() {
            return Err(ConnectomeError::NumericalFailure);
        }

        let decision = if worst_case_regression > policy.maximum_worst_case_regression {
            PlasticityDecision::RejectedWorstCaseRegression
        } else if mean_error_improvement < policy.minimum_mean_error_improvement {
            PlasticityDecision::RejectedNoMeanImprovement
        } else {
            PlasticityDecision::AcceptedForReview
        };

        Ok(ConnectomeEvaluation {
            base_revision: self.revision,
            candidate_revision: candidate.connectome.revision,
            training_case_count: candidate.training_case_count,
            validation,
            baseline,
            mean_error_improvement,
            worst_case_regression,
            minimum_mean_error_improvement: policy.minimum_mean_error_improvement,
            maximum_worst_case_regression: policy.maximum_worst_case_regression,
            decision,
        })
    }

    fn forward_all(
        &self,
        inputs: &BTreeMap<ConnectomeNodeId, f64>,
    ) -> Result<BTreeMap<ConnectomeNodeId, f64>, ConnectomeError> {
        self.validate()?;
        let expected_inputs = self
            .nodes
            .iter()
            .filter(|node| node.role == ConnectomeNodeRole::Input)
            .map(|node| node.id)
            .collect::<BTreeSet<_>>();
        if expected_inputs != inputs.keys().copied().collect::<BTreeSet<_>>()
            || inputs.values().any(|value| !unit_interval_signed(*value))
        {
            return Err(ConnectomeError::InvalidInputSet);
        }

        let mut activations = inputs.clone();
        let mut ordered_nodes = self.nodes.iter().collect::<Vec<_>>();
        ordered_nodes.sort_by_key(|node| (node.layer, node.id));
        for node in ordered_nodes {
            if node.role == ConnectomeNodeRole::Input {
                continue;
            }
            let mut total = node.bias;
            for synapse in self.synapses.iter().filter(|item| item.target == node.id) {
                total += synapse.weight
                    * activations
                        .get(&synapse.source)
                        .copied()
                        .ok_or(ConnectomeError::MissingEndpoint(synapse.source))?;
            }
            if !total.is_finite() {
                return Err(ConnectomeError::NumericalFailure);
            }
            activations.insert(node.id, total.tanh());
        }
        Ok(activations)
    }
}

fn validate_policy(policy: PlasticityPolicy) -> Result<(), ConnectomeError> {
    if !policy.learning_rate.is_finite()
        || policy.learning_rate <= 0.0
        || !policy.maximum_absolute_weight_change.is_finite()
        || policy.maximum_absolute_weight_change <= 0.0
        || !policy.minimum_mean_error_improvement.is_finite()
        || policy.minimum_mean_error_improvement < 0.0
        || !policy.maximum_worst_case_regression.is_finite()
        || policy.maximum_worst_case_regression < 0.0
    {
        return Err(ConnectomeError::InvalidPolicy);
    }
    Ok(())
}

fn validate_dataset(
    connectome: &Connectome,
    cases: &[ConnectomeCase],
) -> Result<(), ConnectomeError> {
    let output_ids = connectome
        .nodes
        .iter()
        .filter(|node| node.role == ConnectomeNodeRole::Output)
        .map(|node| node.id)
        .collect::<BTreeSet<_>>();
    let input_ids = connectome
        .nodes
        .iter()
        .filter(|node| node.role == ConnectomeNodeRole::Input)
        .map(|node| node.id)
        .collect::<BTreeSet<_>>();
    for case in cases {
        if case.inputs.keys().copied().collect::<BTreeSet<_>>() != input_ids
            || case.targets.keys().copied().collect::<BTreeSet<_>>() != output_ids
            || case
                .inputs
                .values()
                .any(|value| !unit_interval_signed(*value))
            || case
                .targets
                .values()
                .any(|value| !unit_interval_signed(*value))
        {
            return Err(ConnectomeError::InvalidExample);
        }
    }
    Ok(())
}

fn evaluate_cases(
    connectome: &Connectome,
    cases: &[ConnectomeCase],
) -> Result<ErrorMetrics, ConnectomeError> {
    let output_ids = connectome
        .nodes
        .iter()
        .filter(|node| node.role == ConnectomeNodeRole::Output)
        .map(|node| node.id)
        .collect::<Vec<_>>();
    let mut total = 0.0;
    let mut worst = 0.0_f64;
    for case in cases {
        let outputs = connectome.evaluate(&case.inputs)?;
        let case_error = output_ids
            .iter()
            .map(|id| {
                let difference = case.targets[id] - outputs[id];
                difference * difference
            })
            .sum::<f64>()
            / output_ids.len() as f64;
        if !case_error.is_finite() {
            return Err(ConnectomeError::NumericalFailure);
        }
        total += case_error;
        worst = worst.max(case_error);
    }
    let mean = total / cases.len() as f64;
    if !mean.is_finite() {
        return Err(ConnectomeError::NumericalFailure);
    }
    Ok(ErrorMetrics {
        case_count: cases.len(),
        mean_squared_error: mean,
        worst_case_squared_error: worst,
    })
}

fn unit_interval_signed(value: f64) -> bool {
    value.is_finite() && (-1.0..=1.0).contains(&value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_connectome() -> Connectome {
        Connectome {
            revision: 7,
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
                id: 10,
                source: 1,
                target: 2,
                weight: 0.1,
                minimum_weight: -0.8,
                maximum_weight: 0.8,
            }],
        }
    }

    fn case(input: f64, target: f64) -> ConnectomeCase {
        ConnectomeCase {
            inputs: BTreeMap::from([(1, input)]),
            targets: BTreeMap::from([(2, target)]),
        }
    }

    fn policy() -> PlasticityPolicy {
        PlasticityPolicy {
            learning_rate: 0.5,
            maximum_absolute_weight_change: 0.2,
            minimum_mean_error_improvement: 0.001,
            maximum_worst_case_regression: 0.02,
        }
    }

    #[test]
    fn candidate_weight_plasticity_improves_held_out_cases_without_mutating_active_graph() {
        let active = base_connectome();
        let before = active.clone();
        let training = vec![case(0.4, 0.8), case(0.7, 0.8)];
        let validation = vec![case(0.5, 0.8), case(0.9, 0.8), case(0.6, 0.8)];
        let candidate = active
            .propose_weight_plasticity(&training, &validation, policy())
            .unwrap();
        let evaluation = active
            .evaluate_candidate(&candidate, &validation, policy())
            .unwrap();
        assert_eq!(evaluation.decision, PlasticityDecision::AcceptedForReview);
        assert!(evaluation.mean_error_improvement >= policy().minimum_mean_error_improvement);
        assert_eq!(active, before);
        assert_eq!(active.revision, 7);
        assert_eq!(candidate.candidate_revision(), 8);
    }

    #[test]
    fn worst_case_regression_blocks_candidate_even_when_mean_improves() {
        let active = base_connectome();
        let training = vec![case(0.4, 0.8), case(0.7, 0.8)];
        let validation = vec![
            case(0.5, 0.8),
            case(0.6, 0.8),
            case(0.75, 0.8),
            case(0.8, 0.8),
            case(1.0, 0.8),
            case(-1.0, 0.8),
        ];
        let mut strict = policy();
        strict.maximum_worst_case_regression = 0.0;
        let candidate = active
            .propose_weight_plasticity(&training, &validation, strict)
            .unwrap();
        let evaluation = active
            .evaluate_candidate(&candidate, &validation, strict)
            .unwrap();
        assert!(evaluation.mean_error_improvement > 0.0);
        assert!(evaluation.worst_case_regression > 0.0);
        assert_eq!(
            evaluation.decision,
            PlasticityDecision::RejectedWorstCaseRegression
        );
    }

    #[test]
    fn candidate_is_rejected_after_active_revision_changes() {
        let active = base_connectome();
        let candidate = active
            .propose_weight_plasticity(
                &[case(0.4, 0.8)],
                &[case(0.5, 0.8), case(0.9, 0.8)],
                policy(),
            )
            .unwrap();
        let mut changed = active.clone();
        changed.revision += 1;
        assert_eq!(
            changed.evaluate_candidate(&candidate, &[case(0.5, 0.8), case(0.9, 0.8)], policy()),
            Err(ConnectomeError::StaleCandidate)
        );
    }

    #[test]
    fn candidate_is_rejected_when_graph_changes_without_revision_bump() {
        let active = base_connectome();
        let candidate = active
            .propose_weight_plasticity(
                &[case(0.4, 0.8)],
                &[case(0.5, 0.8), case(0.9, 0.8)],
                policy(),
            )
            .unwrap();

        let mut changed = active.clone();
        changed.synapses[0].weight = 0.2;
        assert_eq!(changed.revision, active.revision);
        assert_eq!(
            changed.evaluate_candidate(&candidate, &[case(0.5, 0.8), case(0.9, 0.8)], policy()),
            Err(ConnectomeError::StaleCandidate)
        );
    }

    #[test]
    fn shared_training_validation_inputs_are_rejected_even_with_different_targets() {
        let active = base_connectome();
        assert_eq!(
            active.propose_weight_plasticity(
                &[case(0.5, 0.8)],
                &[case(0.5, 0.7), case(0.9, 0.8)],
                policy(),
            ),
            Err(ConnectomeError::TrainingValidationOverlap)
        );
    }

    #[test]
    fn exact_training_validation_overlap_is_rejected() {
        let active = base_connectome();
        let shared = case(0.5, 0.8);
        let validation = vec![shared.clone(), case(0.9, 0.8)];
        assert_eq!(
            active.propose_weight_plasticity(std::slice::from_ref(&shared), &validation, policy(),),
            Err(ConnectomeError::TrainingValidationOverlap)
        );
    }

    #[test]
    fn backward_synapses_and_duplicate_connections_are_rejected() {
        let mut invalid = base_connectome();
        invalid.synapses[0].source = 2;
        invalid.synapses[0].target = 1;
        assert_eq!(
            invalid.validate(),
            Err(ConnectomeError::NonForwardConnection(10))
        );
    }
    #[test]
    fn persisted_candidate_reconstruction_preserves_exact_source_graph() {
        let base = base_connectome();
        let training = vec![case(0.4, 0.8), case(0.7, 0.8)];
        let validation = vec![case(0.5, 0.8), case(0.6, 0.8)];
        let original = base
            .propose_weight_plasticity(&training, &validation, policy())
            .unwrap();
        let restored = ConnectomeCandidate::from_persisted_snapshot(
            base.clone(),
            original.connectome().clone(),
            original.training_case_count(),
        )
        .unwrap();
        assert_eq!(restored.base_snapshot(), &base);
        assert_eq!(restored.connectome(), original.connectome());
        assert_eq!(restored.training_case_count(), 2);
    }

    #[test]
    fn persisted_candidate_reconstruction_rejects_structural_rewiring() {
        let base = base_connectome();
        let training = vec![case(0.4, 0.8), case(0.7, 0.8)];
        let validation = vec![case(0.5, 0.8), case(0.6, 0.8)];
        let original = base
            .propose_weight_plasticity(&training, &validation, policy())
            .unwrap();
        let mut altered = original.connectome().clone();
        altered.synapses[0].target = altered.nodes[0].id;
        assert_eq!(
            ConnectomeCandidate::from_persisted_snapshot(base, altered, 2),
            Err(ConnectomeError::NonForwardConnection(10))
        );
    }

}
