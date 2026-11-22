# BA Core 1.4 — Body Topology Resolver Implementation

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

Third-party operating systems, drivers, hardware specifications, APIs and libraries remain under their respective rights and terms. This document covers only original project code and documentation.

## 1. Scope

This increment implements the first executable part of BA Core 1.4: evidence-preserving topology contracts and deterministic resolution of explicitly supplied facts.

It does **not** probe devices, discover Linux topology, infer undocumented connections, correlate workload performance, schedule tasks, allocate memory, or modify hardware. The Shadow Correlator remains a later increment.

## 2. New module

Source: `ba_core/src/topology.rs`  
Public module: `ba_core::topology`

### Contracts

- `StableIdentity`: namespace + stable value; whitespace and control characters are rejected. Enumeration order is not identity.
- `NodeKind`: host, CPU package/core/thread, NUMA and memory domains, GPU/accelerator/compute engine, storage, interconnect, OS, kernel, driver and runtime.
- `EdgeKind`: Contains, AttachedTo, AffinedTo, Accesses, ConnectedBy, UsesDriver and RunsOn.
- `EvidenceClass`: Observed, Declared, Derived and Unknown.
- `EvidenceRecord`: source, sample time, derived-from evidence identifiers and optional detail.
- `NodeFact` and `EdgeFact`: input assertions from independent inventory providers or explicit declarations.
- `BodyTopology`: canonical nodes and resolved edge groups.
- `TopologyResolution`: graph, unresolved edges and diagnostics.

### Conflict handling

Node facts sharing the same stable identity are grouped. Their provenance is retained. If providers assert different node kinds, all candidate kinds are preserved and a blocking diagnostic is emitted; the resolver does not select a winner.

Edge assertions sharing an edge ID are grouped. Distinct endpoints or relationship kinds remain separate claims and produce a conflict diagnostic. Parallel links with different stable IDs are preserved.

Edges with missing endpoints are not inserted into the resolved graph. The complete assertion is retained in `unresolved_edges`, with each absent endpoint reported.

### Determinism

BTree-based ordering canonicalizes nodes, evidence, claims and diagnostics. Reordering provider input does not change the resulting topology value.

Containment cycles are detected only for `EdgeKind::Contains`. Cycles in connectivity/access relationships are not rejected because interconnect graphs may legitimately be cyclic.

## 3. Evidence validation

- Observed facts require a non-empty source ID and a valid sample timestamp.
- Declared facts require a non-empty declaration source.
- Derived facts require a source ID and at least one non-empty parent evidence ID.
- Unknown facts cannot carry fabricated source IDs, timestamps or derivation parents.
- Invalid identity/evidence structure fails resolution; missing endpoints and conflicting assertions remain explicit diagnostics.

No global hardware capability score is produced.

## 4. Deterministic tests added

1. Provider input reordering produces identical output.
2. Repeated node identity merges independent provenance.
3. Conflicting node kinds remain ambiguous and blocking.
4. Missing endpoints are preserved as unresolved facts.
5. Containment cycles are reported.
6. Interconnect cycles are permitted.
7. Parallel links are not collapsed.
8. Unknown evidence remains unknown.
9. Derived evidence requires parent provenance.
10. Invalid identity and conflicting edge claims are not silently accepted.
11. Empty inventory is a valid empty/unknown body snapshot.

These are deterministic unit tests. They do not validate the accuracy of a physical provider or actual hardware topology.

## 5. Safety and integration boundary

This resolver is a pure transformation over caller-supplied records. It has no OS calls, filesystem access, subprocess execution, device-control API, scheduler or placement side effect.

Consumers must not use:
- nodes with ambiguous candidate kinds as a verified device class;
- unresolved edges as connectivity facts;
- conflicting edge claims as a selected route;
- Unknown evidence as measured capability.

A future provider adapter must use documented read-only OS/vendor interfaces, stable identity semantics, per-provider failure isolation and explicit permission declarations. It must not infer PCIe bandwidth, NUMA locality, cache coherence, VRAM sharing or peer-to-peer access from device enumeration alone.

## 6. Remaining work in BA Core 1.4

- Add a Linux read-only topology provider with explicit allowlists and source provenance.
- Connect provider facts to BodySurvey without creating a second independent sensor stack.
- Add a separate workload/prediction comparison contract that never subtracts timestamps across unrelated clock domains.
- Add per-metric coverage/error reporting and shadow replay.
- Validate provider overhead and topology correctness on target hardware.

## 7. Validation state

The code is committed to `feature/ba-core-topology-resolver-v1.4`. Completion is gated on formatting, Clippy, Rust tests and review of the CI results for the exact branch HEAD. Physical-provider validation is not yet performed.

No placement decisions or active hardware adaptation are authorized by this increment.
