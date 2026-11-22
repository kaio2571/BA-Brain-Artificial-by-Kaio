// Copyright © 2026 K410Sh4. All rights reserved.
// SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

//! Evidence-preserving topology contracts and deterministic resolution for BA.
//! This module resolves explicit facts only; it never probes or changes hardware.

use crate::hardware_telemetry::SampleTime;
use std::collections::{BTreeMap, BTreeSet};

/// Stable identity scoped by the namespace defining its identity semantics.
/// Enumeration indexes must not be used as stable identities.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StableIdentity {
    pub namespace: String,
    pub value: String,
}

impl StableIdentity {
    pub fn new(
        namespace: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<Self, TopologyError> {
        let identity = Self {
            namespace: namespace.into(),
            value: value.into(),
        };
        identity.validate()?;
        Ok(identity)
    }

    pub fn validate(&self) -> Result<(), TopologyError> {
        validate_identity_part(&self.namespace, "identity_namespace")?;
        validate_identity_part(&self.value, "identity_value")
    }

    fn sort_key(&self) -> (&str, &str) {
        (&self.namespace, &self.value)
    }
}

fn validate_identity_part(value: &str, field: &'static str) -> Result<(), TopologyError> {
    if value.trim().is_empty()
        || value
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(TopologyError::InvalidIdentity(field));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeKind {
    HostSystem,
    CpuPackage,
    CpuCore,
    CpuThread,
    NumaNode,
    MemoryDomain,
    Gpu,
    Accelerator,
    ComputeEngine,
    StorageDevice,
    Interconnect,
    OperatingSystem,
    Kernel,
    Driver,
    Runtime,
}

/// Direction follows the source/target semantics. Contains means parent -> child.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EdgeKind {
    Contains,
    AttachedTo,
    AffinedTo,
    Accesses,
    ConnectedBy,
    UsesDriver,
    RunsOn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EvidenceClass {
    Observed,
    Declared,
    Derived,
    Unknown,
}

/// Provenance remains attached to every fact; no unknown measurement is zero-filled.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EvidenceRecord {
    pub class: EvidenceClass,
    pub source_id: Option<String>,
    pub sampled_at: Option<SampleTime>,
    pub derived_from: Vec<String>,
    pub detail: Option<String>,
}

impl EvidenceRecord {
    pub fn observed(source_id: impl Into<String>, sampled_at: SampleTime) -> Self {
        Self {
            class: EvidenceClass::Observed,
            source_id: Some(source_id.into()),
            sampled_at: Some(sampled_at),
            derived_from: Vec::new(),
            detail: None,
        }
    }

    pub fn declared(source_id: impl Into<String>, detail: Option<String>) -> Self {
        Self {
            class: EvidenceClass::Declared,
            source_id: Some(source_id.into()),
            sampled_at: None,
            derived_from: Vec::new(),
            detail,
        }
    }

    pub fn derived(
        source_id: impl Into<String>,
        derived_from: Vec<String>,
        detail: Option<String>,
    ) -> Self {
        Self {
            class: EvidenceClass::Derived,
            source_id: Some(source_id.into()),
            sampled_at: None,
            derived_from,
            detail,
        }
    }

    pub fn unknown(detail: Option<String>) -> Self {
        Self {
            class: EvidenceClass::Unknown,
            source_id: None,
            sampled_at: None,
            derived_from: Vec::new(),
            detail,
        }
    }

    pub fn validate(&self) -> Result<(), TopologyError> {
        match self.class {
            EvidenceClass::Observed => {
                require_non_empty(self.source_id.as_deref(), "observed_source")?;
                self.sampled_at
                    .as_ref()
                    .ok_or(TopologyError::InvalidEvidence("observed_sample_time"))?
                    .validate()
                    .map_err(|_| TopologyError::InvalidEvidence("observed_sample_time"))?;
                if !self.derived_from.is_empty() {
                    return Err(TopologyError::InvalidEvidence(
                        "observed_must_not_have_derived_sources",
                    ));
                }
            }
            EvidenceClass::Declared => {
                require_non_empty(self.source_id.as_deref(), "declared_source")?;
                if self.sampled_at.is_some() || !self.derived_from.is_empty() {
                    return Err(TopologyError::InvalidEvidence("declared_provenance"));
                }
            }
            EvidenceClass::Derived => {
                require_non_empty(self.source_id.as_deref(), "derived_source")?;
                if self.sampled_at.is_some()
                    || self.derived_from.is_empty()
                    || self.derived_from.iter().any(|item| item.trim().is_empty())
                {
                    return Err(TopologyError::InvalidEvidence("derived_provenance"));
                }
            }
            EvidenceClass::Unknown => {
                if self.source_id.is_some()
                    || self.sampled_at.is_some()
                    || !self.derived_from.is_empty()
                {
                    return Err(TopologyError::InvalidEvidence("unknown_provenance"));
                }
            }
        }
        Ok(())
    }
}

fn require_non_empty(value: Option<&str>, field: &'static str) -> Result<(), TopologyError> {
    match value {
        Some(value) if !value.trim().is_empty() => Ok(()),
        _ => Err(TopologyError::InvalidEvidence(field)),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NodeClaim {
    pub kind: NodeKind,
    pub evidence: EvidenceRecord,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeFact {
    pub id: StableIdentity,
    pub kind: NodeKind,
    pub evidence: EvidenceRecord,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EdgeClaim {
    pub source: StableIdentity,
    pub target: StableIdentity,
    pub kind: EdgeKind,
    pub evidence: EvidenceRecord,
}

impl EdgeClaim {
    /// Unknown provenance is retained for audit but is not an actionable link.
    pub fn is_supported(&self) -> bool {
        self.evidence.class != EvidenceClass::Unknown
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeFact {
    pub id: StableIdentity,
    pub claim: EdgeClaim,
}

/// Candidate kinds and evidence are retained if providers disagree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedNode {
    pub id: StableIdentity,
    pub candidate_kinds: Vec<NodeKind>,
    /// Keeps each asserted kind bound to the provider/declaration that asserted it.
    pub claims: Vec<NodeClaim>,
}

impl ResolvedNode {
    pub fn unambiguous_kind(&self) -> Option<NodeKind> {
        (self.candidate_kinds.len() == 1).then(|| self.candidate_kinds[0])
    }
}

/// Claims sharing a stable edge ID are grouped but never silently reconciled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedEdge {
    pub id: StableIdentity,
    pub claims: Vec<EdgeClaim>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyTopology {
    pub nodes: Vec<ResolvedNode>,
    pub edges: Vec<ResolvedEdge>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnresolvedEdge {
    pub id: StableIdentity,
    pub claim: EdgeClaim,
    pub missing_endpoints: Vec<StableIdentity>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EdgeVariant {
    pub source: StableIdentity,
    pub target: StableIdentity,
    pub kind: EdgeKind,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TopologyDiagnostic {
    ConflictingNodeKinds {
        id: StableIdentity,
        candidate_kinds: Vec<NodeKind>,
    },
    ConflictingEdgeClaims {
        id: StableIdentity,
        variants: Vec<EdgeVariant>,
    },
    MissingEndpoint {
        edge_id: StableIdentity,
        endpoint: StableIdentity,
    },
    UnknownEvidence {
        fact_id: StableIdentity,
    },
    ContainmentCycle {
        nodes: Vec<StableIdentity>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TopologyResolution {
    pub graph: BodyTopology,
    pub unresolved_edges: Vec<UnresolvedEdge>,
    pub diagnostics: Vec<TopologyDiagnostic>,
}

impl TopologyResolution {
    pub fn has_blocking_diagnostics(&self) -> bool {
        self.diagnostics.iter().any(|diagnostic| {
            matches!(
                diagnostic,
                TopologyDiagnostic::ConflictingNodeKinds { .. }
                    | TopologyDiagnostic::ConflictingEdgeClaims { .. }
                    | TopologyDiagnostic::ContainmentCycle { .. }
            )
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TopologyError {
    InvalidIdentity(&'static str),
    InvalidEvidence(&'static str),
}

/// Resolve explicit facts without inventing links or choosing between conflicts.
///
/// Identical inputs produce identical output regardless of provider enumeration
/// order. Missing endpoints are retained as unresolved facts; conflicting node
/// kinds and edge claims remain visible in diagnostics.
pub fn resolve_topology(
    node_facts: &[NodeFact],
    edge_facts: &[EdgeFact],
) -> Result<TopologyResolution, TopologyError> {
    let mut node_accumulator: BTreeMap<StableIdentity, BTreeSet<NodeClaim>> = BTreeMap::new();

    let mut diagnostics = BTreeSet::new();

    for fact in node_facts {
        fact.id.validate()?;
        fact.evidence.validate()?;
        if fact.evidence.class == EvidenceClass::Unknown {
            diagnostics.insert(TopologyDiagnostic::UnknownEvidence {
                fact_id: fact.id.clone(),
            });
        }
        node_accumulator
            .entry(fact.id.clone())
            .or_default()
            .insert(NodeClaim {
                kind: fact.kind,
                evidence: fact.evidence.clone(),
            });
    }

    let mut graph = BodyTopology::default();

    for (id, claims) in node_accumulator {
        let candidate_kinds: Vec<_> = claims
            .iter()
            .filter(|claim| claim.evidence.class != EvidenceClass::Unknown)
            .map(|claim| claim.kind)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if candidate_kinds.len() > 1 {
            diagnostics.insert(TopologyDiagnostic::ConflictingNodeKinds {
                id: id.clone(),
                candidate_kinds: candidate_kinds.clone(),
            });
        }
        graph.nodes.push(ResolvedNode {
            id,
            candidate_kinds,
            claims: claims.into_iter().collect(),
        });
    }

    let known_nodes: BTreeSet<_> = graph.nodes.iter().map(|node| node.id.clone()).collect();
    let mut edge_accumulator: BTreeMap<StableIdentity, BTreeSet<EdgeClaim>> = BTreeMap::new();
    let mut unresolved_edges = BTreeSet::new();

    for fact in edge_facts {
        fact.id.validate()?;
        fact.claim.source.validate()?;
        fact.claim.target.validate()?;
        fact.claim.evidence.validate()?;
        if fact.claim.evidence.class == EvidenceClass::Unknown {
            diagnostics.insert(TopologyDiagnostic::UnknownEvidence {
                fact_id: fact.id.clone(),
            });
        }

        let mut missing_endpoints = Vec::new();
        if !known_nodes.contains(&fact.claim.source) {
            missing_endpoints.push(fact.claim.source.clone());
        }
        if !known_nodes.contains(&fact.claim.target) {
            missing_endpoints.push(fact.claim.target.clone());
        }
        missing_endpoints.sort();
        missing_endpoints.dedup();

        if missing_endpoints.is_empty() {
            edge_accumulator
                .entry(fact.id.clone())
                .or_default()
                .insert(fact.claim.clone());
        } else {
            for endpoint in &missing_endpoints {
                diagnostics.insert(TopologyDiagnostic::MissingEndpoint {
                    edge_id: fact.id.clone(),
                    endpoint: endpoint.clone(),
                });
            }
            unresolved_edges.insert(UnresolvedEdge {
                id: fact.id.clone(),
                claim: fact.claim.clone(),
                missing_endpoints,
            });
        }
    }

    for (id, claims) in edge_accumulator {
        let claims: Vec<_> = claims.into_iter().collect();
        let variants: BTreeSet<_> = claims
            .iter()
            .filter(|claim| claim.is_supported())
            .map(|claim| EdgeVariant {
                source: claim.source.clone(),
                target: claim.target.clone(),
                kind: claim.kind,
            })
            .collect();
        if variants.len() > 1 {
            diagnostics.insert(TopologyDiagnostic::ConflictingEdgeClaims {
                id: id.clone(),
                variants: variants.into_iter().collect(),
            });
        }
        graph.edges.push(ResolvedEdge { id, claims });
    }

    for cycle in find_containment_cycles(&graph) {
        diagnostics.insert(TopologyDiagnostic::ContainmentCycle { nodes: cycle });
    }

    Ok(TopologyResolution {
        graph,
        unresolved_edges: unresolved_edges.into_iter().collect(),
        diagnostics: diagnostics.into_iter().collect(),
    })
}

/// Detect directed cycles only in containment. Interconnect and access graphs
/// may legitimately contain cycles and are not constrained here.
fn find_containment_cycles(graph: &BodyTopology) -> Vec<Vec<StableIdentity>> {
    let mut adjacency: BTreeMap<StableIdentity, BTreeSet<StableIdentity>> = graph
        .nodes
        .iter()
        .map(|node| (node.id.clone(), BTreeSet::new()))
        .collect();

    for edge in &graph.edges {
        for claim in &edge.claims {
            if claim.kind == EdgeKind::Contains && claim.is_supported() {
                adjacency
                    .entry(claim.source.clone())
                    .or_default()
                    .insert(claim.target.clone());
            }
        }
    }

    let mut state: BTreeMap<StableIdentity, u8> = BTreeMap::new();
    let mut cycles = BTreeSet::new();

    for start in adjacency.keys() {
        if state.get(start).copied().unwrap_or(0) != 0 {
            continue;
        }

        state.insert(start.clone(), 1);
        let mut path = vec![start.clone()];
        let mut stack = vec![(
            start.clone(),
            adjacency
                .get(start)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .collect::<Vec<_>>(),
            0usize,
        )];

        while let Some(frame) = stack.last_mut() {
            let next_child = if frame.2 < frame.1.len() {
                let child = frame.1[frame.2].clone();
                frame.2 += 1;
                Some(child)
            } else {
                None
            };

            let Some(child) = next_child else {
                let (completed, _, _) = stack.pop().expect("non-empty DFS stack");
                path.pop();
                state.insert(completed, 2);
                continue;
            };

            match state.get(&child).copied().unwrap_or(0) {
                0 => {
                    state.insert(child.clone(), 1);
                    path.push(child.clone());
                    let child_nodes = adjacency
                        .get(&child)
                        .cloned()
                        .unwrap_or_default()
                        .into_iter()
                        .collect();
                    stack.push((child, child_nodes, 0));
                }
                1 => {
                    if let Some(position) = path.iter().position(|item| item == &child) {
                        let mut cycle = path[position..].to_vec();
                        canonicalize_cycle(&mut cycle);
                        cycles.insert(cycle);
                    }
                }
                _ => {}
            }
        }
    }

    cycles.into_iter().collect()
}

fn canonicalize_cycle(cycle: &mut [StableIdentity]) {
    if cycle.len() < 2 {
        return;
    }
    if let Some((minimum_index, _)) = cycle
        .iter()
        .enumerate()
        .min_by_key(|(_, identity)| identity.sort_key())
    {
        cycle.rotate_left(minimum_index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(value: &str) -> StableIdentity {
        StableIdentity::new("test", value).unwrap()
    }

    fn observed(source: &str, ticks: u128) -> EvidenceRecord {
        EvidenceRecord::observed(
            source,
            SampleTime {
                clock_domain: "test-clock".to_owned(),
                monotonic_ticks: ticks,
                resolution_ns: Some(1),
            },
        )
    }

    fn node(id: &str, kind: NodeKind) -> NodeFact {
        NodeFact {
            id: identity(id),
            kind,
            evidence: observed("fixture-provider", 10),
        }
    }

    fn edge(id: &str, source: &str, target: &str, kind: EdgeKind) -> EdgeFact {
        EdgeFact {
            id: identity(id),
            claim: EdgeClaim {
                source: identity(source),
                target: identity(target),
                kind,
                evidence: observed("fixture-topology", 20),
            },
        }
    }

    #[test]
    fn resolver_is_deterministic_under_provider_reordering() {
        let nodes = vec![
            node("gpu0", NodeKind::Gpu),
            node("host0", NodeKind::HostSystem),
            node("cpu0", NodeKind::CpuPackage),
        ];
        let edges = vec![
            edge("link1", "gpu0", "host0", EdgeKind::AttachedTo),
            edge("contains1", "host0", "cpu0", EdgeKind::Contains),
        ];
        let forward = resolve_topology(&nodes, &edges).unwrap();

        let mut reversed_nodes = nodes.clone();
        reversed_nodes.reverse();
        let mut reversed_edges = edges.clone();
        reversed_edges.reverse();
        assert_eq!(
            forward,
            resolve_topology(&reversed_nodes, &reversed_edges).unwrap()
        );
        assert!(forward.diagnostics.is_empty());
    }

    #[test]
    fn repeated_node_identity_merges_evidence_without_losing_provenance() {
        let first = node("gpu0", NodeKind::Gpu);
        let mut second = node("gpu0", NodeKind::Gpu);
        second.evidence = observed("second-provider", 50);
        let result = resolve_topology(&[first, second], &[]).unwrap();

        assert_eq!(result.graph.nodes.len(), 1);
        assert_eq!(result.graph.nodes[0].claims.len(), 2);
        assert_eq!(
            result.graph.nodes[0].unambiguous_kind(),
            Some(NodeKind::Gpu)
        );
    }

    #[test]
    fn conflicting_node_kinds_are_retained_and_reported() {
        let result = resolve_topology(
            &[
                node("device0", NodeKind::Gpu),
                node("device0", NodeKind::Accelerator),
            ],
            &[],
        )
        .unwrap();

        assert_eq!(result.graph.nodes[0].candidate_kinds.len(), 2);
        assert_eq!(result.graph.nodes[0].unambiguous_kind(), None);
        assert!(result.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            TopologyDiagnostic::ConflictingNodeKinds { .. }
        )));
        assert!(result.has_blocking_diagnostics());
    }

    #[test]
    fn missing_endpoints_are_preserved_as_unresolved_facts() {
        let result = resolve_topology(
            &[node("host0", NodeKind::HostSystem)],
            &[edge(
                "attached0",
                "host0",
                "missing-gpu",
                EdgeKind::AttachedTo,
            )],
        )
        .unwrap();

        assert!(result.graph.edges.is_empty());
        assert_eq!(result.unresolved_edges.len(), 1);
        assert_eq!(
            result.unresolved_edges[0].missing_endpoints,
            vec![identity("missing-gpu")]
        );
        assert!(result
            .diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, TopologyDiagnostic::MissingEndpoint { .. })));
    }

    #[test]
    fn containment_cycles_are_reported_but_interconnect_cycles_are_allowed() {
        let nodes = [
            node("host0", NodeKind::HostSystem),
            node("pkg0", NodeKind::CpuPackage),
            node("core0", NodeKind::CpuCore),
        ];
        let cycle = [
            edge("a", "host0", "pkg0", EdgeKind::Contains),
            edge("b", "pkg0", "core0", EdgeKind::Contains),
            edge("c", "core0", "host0", EdgeKind::Contains),
        ];
        let result = resolve_topology(&nodes, &cycle).unwrap();
        assert!(result.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            TopologyDiagnostic::ContainmentCycle { nodes } if nodes.len() == 3
        )));

        let connected_cycle = [
            edge("x", "host0", "pkg0", EdgeKind::ConnectedBy),
            edge("y", "pkg0", "core0", EdgeKind::ConnectedBy),
            edge("z", "core0", "host0", EdgeKind::ConnectedBy),
        ];
        let result = resolve_topology(&nodes, &connected_cycle).unwrap();
        assert!(result.diagnostics.is_empty());

        let mut unknown_cycle = cycle;
        for fact in &mut unknown_cycle {
            fact.claim.evidence =
                EvidenceRecord::unknown(Some("containment not verified".to_owned()));
        }
        let result = resolve_topology(&nodes, &unknown_cycle).unwrap();
        assert!(!result
            .diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, TopologyDiagnostic::ContainmentCycle { .. })));
    }

    #[test]
    fn parallel_interconnects_are_not_collapsed() {
        let nodes = [
            node("gpu0", NodeKind::Gpu),
            node("host0", NodeKind::HostSystem),
        ];
        let edges = [
            edge("pcie-link-a", "gpu0", "host0", EdgeKind::ConnectedBy),
            edge("pcie-link-b", "gpu0", "host0", EdgeKind::ConnectedBy),
        ];
        let result = resolve_topology(&nodes, &edges).unwrap();
        assert_eq!(result.graph.edges.len(), 2);
    }

    #[test]
    fn unknown_evidence_is_explicit_and_not_converted_to_measurement() {
        let mut fact = node("gpu0", NodeKind::Gpu);
        fact.evidence =
            EvidenceRecord::unknown(Some("provider does not expose identity".to_owned()));
        let result = resolve_topology(&[fact], &[]).unwrap();

        assert!(result.graph.nodes[0].candidate_kinds.is_empty());
        assert_eq!(result.graph.nodes[0].unambiguous_kind(), None);
        assert_eq!(
            result.graph.nodes[0].claims[0].evidence.class,
            EvidenceClass::Unknown
        );
        assert_eq!(result.graph.nodes[0].claims[0].evidence.source_id, None);
        assert!(result
            .diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, TopologyDiagnostic::UnknownEvidence { .. })));
    }

    #[test]
    fn unknown_edge_claim_is_retained_but_not_supported_for_routing() {
        let nodes = [
            node("host0", NodeKind::HostSystem),
            node("gpu0", NodeKind::Gpu),
        ];
        let mut claim = edge("link0", "host0", "gpu0", EdgeKind::ConnectedBy).claim;
        claim.evidence = EvidenceRecord::unknown(Some("link speed unavailable".to_owned()));
        assert!(!claim.is_supported());
        let result = resolve_topology(
            &nodes,
            &[EdgeFact {
                id: identity("link0"),
                claim,
            }],
        )
        .unwrap();

        assert_eq!(result.graph.edges.len(), 1);
        assert!(!result.graph.edges[0].claims[0].is_supported());
        assert!(result
            .diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, TopologyDiagnostic::UnknownEvidence { .. })));
    }

    #[test]
    fn derived_evidence_requires_parent_provenance() {
        let mut fact = node("gpu0", NodeKind::Gpu);
        fact.evidence = EvidenceRecord::derived(
            "topology-resolver",
            vec!["provider-a:sample-1".to_owned()],
            Some("derived from declared bus mapping".to_owned()),
        );
        assert!(resolve_topology(&[fact.clone()], &[]).is_ok());

        fact.evidence.derived_from.clear();
        assert_eq!(
            resolve_topology(&[fact], &[]),
            Err(TopologyError::InvalidEvidence("derived_provenance"))
        );
    }

    #[test]
    fn invalid_identity_and_conflicting_edge_claims_are_not_silently_accepted() {
        let invalid = NodeFact {
            id: StableIdentity {
                namespace: "pci".to_owned(),
                value: "gpu 0".to_owned(),
            },
            kind: NodeKind::Gpu,
            evidence: EvidenceRecord::unknown(None),
        };
        assert_eq!(
            resolve_topology(&[invalid], &[]),
            Err(TopologyError::InvalidIdentity("identity_value"))
        );

        let nodes = [
            node("host0", NodeKind::HostSystem),
            node("gpu0", NodeKind::Gpu),
            node("numa0", NodeKind::NumaNode),
        ];
        let edges = [
            edge("edge0", "host0", "gpu0", EdgeKind::AttachedTo),
            edge("edge0", "host0", "numa0", EdgeKind::AttachedTo),
        ];
        let result = resolve_topology(&nodes, &edges).unwrap();
        assert_eq!(result.graph.edges[0].claims.len(), 2);
        assert!(result.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            TopologyDiagnostic::ConflictingEdgeClaims { .. }
        )));
        assert!(result.has_blocking_diagnostics());
    }

    #[test]
    fn empty_inventory_is_a_valid_unknown_body_snapshot() {
        let result = resolve_topology(&[], &[]).unwrap();
        assert!(result.graph.nodes.is_empty());
        assert!(result.graph.edges.is_empty());
        assert!(result.diagnostics.is_empty());
    }
}
