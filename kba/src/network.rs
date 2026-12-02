// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    CapabilityId, CognitiveConnection, CognitiveFeedback, ComponentId, ConnectionKind,
    FeedbackOutcome, NetworkNode, NeuralComponent,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter};

const MAX_VALIDATION_REF_BYTES: usize = 256;
const MAX_FEEDBACK_NOTES_BYTES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AdaptiveCognitiveNetwork {
    capabilities: BTreeMap<CapabilityId, crate::CognitiveCapability>,
    components: BTreeMap<ComponentId, NeuralComponent>,
    connections: Vec<CognitiveConnection>,
    feedback_history: Vec<CognitiveFeedback>,
    version: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NetworkError {
    DuplicateCapability(CapabilityId),
    DuplicateComponent(ComponentId),
    UnknownCapability(CapabilityId),
    UnknownComponent(ComponentId),
    InvalidCapability(String),
    InvalidComponent(String),
    InvalidConnection(String),
    InvalidFeedback(String),
    FeedbackReferenceConflict,
    InvalidLearningRate,
    InvalidNetwork(String),
    VersionOverflow,
    CounterOverflow,
}

impl Display for NetworkError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for NetworkError {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlasticityUpdate {
    pub previous_weight: f32,
    pub updated_weight: f32,
    pub observations: u64,
    /// true when this exact validation reference was already applied and was not reapplied.
    pub already_applied: bool,
}

impl AdaptiveCognitiveNetwork {
    fn next_version(&self) -> Result<u64, NetworkError> {
        self.version
            .checked_add(1)
            .ok_or(NetworkError::VersionOverflow)
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn capabilities(&self) -> &BTreeMap<CapabilityId, crate::CognitiveCapability> {
        &self.capabilities
    }

    pub fn components(&self) -> &BTreeMap<ComponentId, NeuralComponent> {
        &self.components
    }

    pub fn connections(&self) -> &[CognitiveConnection] {
        &self.connections
    }

    pub fn feedback_history(&self) -> &[CognitiveFeedback] {
        &self.feedback_history
    }

    pub fn add_capability(
        &mut self,
        capability: crate::CognitiveCapability,
    ) -> Result<(), NetworkError> {
        if !capability.id.is_valid()
            || capability.name.trim().is_empty()
            || capability.domain.trim().is_empty()
        {
            return Err(NetworkError::InvalidCapability(
                "ID, nome e domínio da capacidade precisam ser válidos.".to_owned(),
            ));
        }
        let id = capability.id.clone();
        if self.capabilities.contains_key(&id) {
            return Err(NetworkError::DuplicateCapability(id));
        }
        let next_version = self.next_version()?;
        self.capabilities.insert(id, capability);
        self.version = next_version;
        Ok(())
    }

    pub fn add_component(&mut self, component: NeuralComponent) -> Result<(), NetworkError> {
        if !component.id.is_valid()
            || component.name.trim().is_empty()
            || !component.baseline_quality.is_finite()
            || !(0.0..=1.0).contains(&component.baseline_quality)
            || component.supported_capabilities.is_empty()
        {
            return Err(NetworkError::InvalidComponent(
                "ID, nome, score e capacidades do componente são inválidos.".to_owned(),
            ));
        }
        for capability_id in &component.supported_capabilities {
            if !self.capabilities.contains_key(capability_id) {
                return Err(NetworkError::UnknownCapability(capability_id.clone()));
            }
        }
        let id = component.id.clone();
        if self.components.contains_key(&id) {
            return Err(NetworkError::DuplicateComponent(id));
        }
        let next_version = self.next_version()?;
        self.components.insert(id, component);
        self.version = next_version;
        Ok(())
    }

    pub fn add_connection(&mut self, connection: CognitiveConnection) -> Result<(), NetworkError> {
        self.validate_node(&connection.from)?;
        self.validate_node(&connection.to)?;
        if !connection.weight.is_finite()
            || !(0.0..=1.0).contains(&connection.weight)
            || connection.successes > connection.observations
        {
            return Err(NetworkError::InvalidConnection(
                "Peso ou contadores da conexão são inválidos.".to_owned(),
            ));
        }
        if connection.from == connection.to {
            return Err(NetworkError::InvalidConnection(
                "Uma conexão não pode apontar para o próprio nó.".to_owned(),
            ));
        }
        if connection.kind == ConnectionKind::Supports {
            match (&connection.from, &connection.to) {
                (NetworkNode::Capability(capability), NetworkNode::Component(component)) => {
                    let node = self
                        .components
                        .get(component)
                        .ok_or_else(|| NetworkError::UnknownComponent(component.clone()))?;
                    if !node.supported_capabilities.contains(capability) {
                        return Err(NetworkError::InvalidConnection(
                            "O componente não declara suporte à capacidade de origem.".to_owned(),
                        ));
                    }
                }
                _ => {
                    return Err(NetworkError::InvalidConnection(
                        "Supports deve conectar Capability -> Component.".to_owned(),
                    ));
                }
            }
        }
        if self.connections.iter().any(|existing| {
            existing.from == connection.from
                && existing.to == connection.to
                && existing.kind == connection.kind
        }) {
            return Err(NetworkError::InvalidConnection(
                "A conexão tipada já existe.".to_owned(),
            ));
        }
        let next_version = self.next_version()?;
        self.connections.push(connection);
        self.version = next_version;
        Ok(())
    }

    fn validate_node(&self, node: &NetworkNode) -> Result<(), NetworkError> {
        match node {
            NetworkNode::Capability(id) if !self.capabilities.contains_key(id) => {
                Err(NetworkError::UnknownCapability(id.clone()))
            }
            NetworkNode::Component(id) if !self.components.contains_key(id) => {
                Err(NetworkError::UnknownComponent(id.clone()))
            }
            _ => Ok(()),
        }
    }

    /// Valida também redes desserializadas de fontes externas.
    pub fn validate(&self) -> Result<(), NetworkError> {
        for (id, capability) in &self.capabilities {
            if !id.is_valid()
                || id != &capability.id
                || capability.name.trim().is_empty()
                || capability.domain.trim().is_empty()
            {
                return Err(NetworkError::InvalidNetwork(
                    "Registro de capacidade inconsistente.".to_owned(),
                ));
            }
        }
        for (id, component) in &self.components {
            if !id.is_valid()
                || id != &component.id
                || component.name.trim().is_empty()
                || !component.baseline_quality.is_finite()
                || !(0.0..=1.0).contains(&component.baseline_quality)
                || component.supported_capabilities.is_empty()
                || component
                    .supported_capabilities
                    .iter()
                    .any(|capability| !self.capabilities.contains_key(capability))
            {
                return Err(NetworkError::InvalidNetwork(
                    "Registro de componente inconsistente ou com capacidade ausente.".to_owned(),
                ));
            }
        }
        for (index, connection) in self.connections.iter().enumerate() {
            self.validate_node(&connection.from)?;
            self.validate_node(&connection.to)?;
            if !connection.weight.is_finite()
                || !(0.0..=1.0).contains(&connection.weight)
                || connection.successes > connection.observations
                || connection.from == connection.to
            {
                return Err(NetworkError::InvalidNetwork(
                    "Conexão com peso, contador ou extremidade inválida.".to_owned(),
                ));
            }
            if connection.kind == ConnectionKind::Supports {
                match (&connection.from, &connection.to) {
                    (NetworkNode::Capability(capability), NetworkNode::Component(component)) => {
                        if !self.components[component]
                            .supported_capabilities
                            .contains(capability)
                        {
                            return Err(NetworkError::InvalidNetwork(
                                "Conexão Supports contradiz as capacidades do componente."
                                    .to_owned(),
                            ));
                        }
                    }
                    _ => {
                        return Err(NetworkError::InvalidNetwork(
                            "Conexão Supports precisa ser Capability -> Component.".to_owned(),
                        ));
                    }
                }
            }
            if self.connections[..index].iter().any(|previous| {
                previous.from == connection.from
                    && previous.to == connection.to
                    && previous.kind == connection.kind
            }) {
                return Err(NetworkError::InvalidNetwork(
                    "Conexão tipada duplicada.".to_owned(),
                ));
            }
        }
        for feedback in &self.feedback_history {
            let component = self.components.get(&feedback.component_id);
            let component_supports_capability = component.is_some_and(|item| {
                item.supported_capabilities
                    .contains(&feedback.capability_id)
            });
            if !self.capabilities.contains_key(&feedback.capability_id)
                || !component_supports_capability
                || feedback.validation_ref.trim().is_empty()
            {
                return Err(NetworkError::InvalidNetwork(
                    "Histórico de feedback contém referência inválida.".to_owned(),
                ));
            }
        }
        Ok(())
    }

    /// Preserva pesos operacionais e contadores ao sincronizar um novo snapshot.
    ///
    /// Somente conexões com a mesma identidade tipada e ainda válidas no novo grafo
    /// são transportadas. Assim, replace_state não zera a plasticidade a cada turno.
    pub fn carry_learning_from(&mut self, previous: &Self) -> Result<(), NetworkError> {
        self.validate()?;
        previous.validate()?;
        let structure_changed = self.capabilities != previous.capabilities
            || self.components != previous.components
            || self.connections.len() != previous.connections.len()
            || self.connections.iter().any(|connection| {
                !previous.connections.iter().any(|old| {
                    old.from == connection.from
                        && old.to == connection.to
                        && old.kind == connection.kind
                })
            });

        // A typed ID is not enough to transfer learned evidence: its definition
        // must remain identical. This invalidates only routes touching changed
        // capability/component definitions, while preserving unrelated learning.
        let stable_capabilities = self
            .capabilities
            .iter()
            .filter_map(|(id, current)| {
                (previous.capabilities.get(id) == Some(current)).then_some(id.clone())
            })
            .collect::<BTreeSet<_>>();
        let stable_components = self
            .components
            .iter()
            .filter_map(|(id, current)| {
                (previous.components.get(id) == Some(current)).then_some(id.clone())
            })
            .collect::<BTreeSet<_>>();

        let next_version = self
            .version
            .max(previous.version)
            .checked_add(u64::from(structure_changed))
            .ok_or(NetworkError::VersionOverflow)?;

        for connection in &mut self.connections {
            let endpoints_unchanged =
                [&connection.from, &connection.to]
                    .into_iter()
                    .all(|node| match node {
                        crate::NetworkNode::Capability(id) => stable_capabilities.contains(id),
                        crate::NetworkNode::Component(id) => stable_components.contains(id),
                    });
            if !endpoints_unchanged {
                continue;
            }
            if let Some(old) = previous.connections.iter().find(|old| {
                old.from == connection.from
                    && old.to == connection.to
                    && old.kind == connection.kind
            }) {
                connection.weight = old.weight;
                connection.observations = old.observations;
                connection.successes = old.successes;
            }
        }

        self.feedback_history = previous
            .feedback_history
            .iter()
            .filter(|feedback| {
                stable_capabilities.contains(&feedback.capability_id)
                    && stable_components.contains(&feedback.component_id)
                    && self
                        .components
                        .get(&feedback.component_id)
                        .is_some_and(|component| {
                            component
                                .supported_capabilities
                                .contains(&feedback.capability_id)
                        })
            })
            .cloned()
            .rev()
            .take(4096)
            .collect::<Vec<_>>();
        self.feedback_history.reverse();

        self.version = next_version;
        self.validate()
    }

    pub fn support_weight(&self, capability_id: &CapabilityId, component_id: &ComponentId) -> f32 {
        self.connections
            .iter()
            .find(|connection| {
                connection.kind == ConnectionKind::Supports
                    && connection.from == NetworkNode::Capability(capability_id.clone())
                    && connection.to == NetworkNode::Component(component_id.clone())
            })
            .map(|connection| connection.weight)
            .unwrap_or(0.5)
    }

    pub fn record_evaluated_feedback(
        &mut self,
        feedback: CognitiveFeedback,
        learning_rate: f32,
    ) -> Result<PlasticityUpdate, NetworkError> {
        if !learning_rate.is_finite() || learning_rate <= 0.0 || learning_rate > 1.0 {
            return Err(NetworkError::InvalidLearningRate);
        }
        if feedback.validation_ref.trim().is_empty() {
            return Err(NetworkError::InvalidFeedback(
                "O feedback precisa referenciar uma avaliação independente.".to_owned(),
            ));
        }

        // The independent validation reference is the stable idempotency key
        // for one capability/component evaluation. Retries never apply plasticity
        // twice; a conflicting outcome under the same key is rejected.
        let matching_feedback = self.feedback_history.iter().filter(|previous| {
            previous.validation_ref == feedback.validation_ref
                && previous.capability_id == feedback.capability_id
                && previous.component_id == feedback.component_id
        });
        let mut already_recorded = false;
        for previous in matching_feedback {
            if previous.outcome != feedback.outcome {
                return Err(NetworkError::FeedbackReferenceConflict);
            }
            already_recorded = true;
        }
        if already_recorded {
            let from = NetworkNode::Capability(feedback.capability_id.clone());
            let to = NetworkNode::Component(feedback.component_id.clone());
            let current = self.connections.iter().find(|connection| {
                connection.kind == ConnectionKind::Supports
                    && connection.from == from
                    && connection.to == to
            });
            let current_weight = current.map_or(0.5, |connection| connection.weight);
            let observations = current.map_or(0, |connection| connection.observations);
            return Ok(PlasticityUpdate {
                previous_weight: current_weight,
                updated_weight: current_weight,
                observations,
                already_applied: true,
            });
        }
        if feedback.validation_ref.len() > MAX_VALIDATION_REF_BYTES {
            return Err(NetworkError::InvalidFeedback(format!(
                "validation_ref excede o limite de {MAX_VALIDATION_REF_BYTES} bytes."
            )));
        }
        if feedback
            .notes
            .as_ref()
            .is_some_and(|notes| notes.len() > MAX_FEEDBACK_NOTES_BYTES)
        {
            return Err(NetworkError::InvalidFeedback(format!(
                "notes excede o limite de {MAX_FEEDBACK_NOTES_BYTES} bytes."
            )));
        }

        let capability = self
            .capabilities
            .get(&feedback.capability_id)
            .ok_or_else(|| NetworkError::UnknownCapability(feedback.capability_id.clone()))?;
        let component = self
            .components
            .get(&feedback.component_id)
            .ok_or_else(|| NetworkError::UnknownComponent(feedback.component_id.clone()))?;
        if !component
            .supported_capabilities
            .contains(&feedback.capability_id)
        {
            return Err(NetworkError::InvalidFeedback(
                "O componente não está associado à capacidade avaliada.".to_owned(),
            ));
        }
        if !capability.enabled || !component.enabled {
            return Err(NetworkError::InvalidFeedback(
                "Não é permitido atualizar uma rota desativada.".to_owned(),
            ));
        }

        let capability_id = feedback.capability_id.clone();
        let component_id = feedback.component_id.clone();
        let from = NetworkNode::Capability(capability_id.clone());
        let to = NetworkNode::Component(component_id.clone());
        let position = self.connections.iter().position(|connection| {
            connection.kind == ConnectionKind::Supports
                && connection.from == from
                && connection.to == to
        });
        let next_version = self.next_version()?;
        let next_counters = position
            .map(|index| {
                let connection = &self.connections[index];
                let observations = connection
                    .observations
                    .checked_add(1)
                    .ok_or(NetworkError::CounterOverflow)?;
                let successes = if feedback.outcome == FeedbackOutcome::Success {
                    connection
                        .successes
                        .checked_add(1)
                        .ok_or(NetworkError::CounterOverflow)?
                } else {
                    connection.successes
                };
                Ok::<_, NetworkError>((observations, successes))
            })
            .transpose()?;
        let previous_weight = position
            .map(|index| self.connections[index].weight)
            .unwrap_or(0.5);
        let updated_weight = (previous_weight
            + learning_rate * (feedback.outcome.target() - previous_weight))
            .clamp(0.0, 1.0);

        if let Some(index) = position {
            let connection = &mut self.connections[index];
            connection.weight = updated_weight;
            let (observations, successes) =
                next_counters.expect("existing connection counters were validated");
            connection.observations = observations;
            connection.successes = successes;
        } else {
            self.connections.push(CognitiveConnection {
                from,
                to,
                kind: ConnectionKind::Supports,
                weight: updated_weight,
                observations: 1,
                successes: if feedback.outcome == FeedbackOutcome::Success {
                    1
                } else {
                    0
                },
            });
        }
        self.feedback_history.push(feedback);
        if self.feedback_history.len() > 4096 {
            let overflow = self.feedback_history.len() - 4096;
            self.feedback_history.drain(0..overflow);
        }
        self.version = next_version;
        let observations = self
            .connections
            .iter()
            .find(|connection| {
                connection.kind == ConnectionKind::Supports
                    && connection.from == NetworkNode::Capability(capability_id.clone())
                    && connection.to == NetworkNode::Component(component_id.clone())
            })
            .map(|connection| connection.observations)
            .unwrap_or(0);
        Ok(PlasticityUpdate {
            previous_weight,
            updated_weight,
            observations,
            already_applied: false,
        })
    }
}
