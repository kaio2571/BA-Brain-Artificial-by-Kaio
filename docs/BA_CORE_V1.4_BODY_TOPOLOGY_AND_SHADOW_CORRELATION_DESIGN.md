# BA Core 1.4 — Body Topology and Shadow Correlation Design Gate

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

Third-party operating systems, drivers, hardware specifications, APIs, libraries and scientific sources remain under their respective rights and terms. This document covers only the original project-specific design and implementation proposal. It does not claim ownership over biological mechanisms, nature, abstract ideas or third-party technology.

## 1. Purpose and boundary

BA Core 1.4 is a design and validation gate between passive sensor aggregation (1.3) and any future resource-placement proposal.

It defines two cooperating but independently testable capabilities:

1. **Body Topology Resolver:** construct an evidence-backed graph of the computational body from stable device identities and explicit topology facts.
2. **Shadow Correlator:** compare simulator predictions with workload observations without scheduling, moving data, changing affinity, controlling power, writing to hardware or changing the operating system.

This document established the design gate before implementation. The follow-up implementation increment is deliberately limited to the pure topology contracts and resolver; no active adaptation or hardware mutation is introduced.


## 1.1. Implementation increment — topology resolver

The first implementation increment is isolated in `ba_core/src/topology.rs` and exported as `ba_core::topology`.

Implemented:
- namespaced stable identities;
- typed node and edge claims;
- Observed, Declared, Derived and Unknown evidence validation;
- per-claim provenance preservation;
- deterministic grouping independent of provider enumeration order;
- unresolved endpoint retention;
- explicit node-kind and edge-claim conflicts;
- parallel link preservation through distinct edge IDs;
- cycle detection restricted to Contains relationships;
- deterministic tests for reordering, ambiguity, missing endpoints, cycle semantics, unknown evidence and empty inventory.

This increment does not implement a hardware provider, topology discovery, the Shadow Correlator, workload traces or placement. See `docs/BA_CORE_V1.4_BODY_TOPOLOGY_RESOLVER_IMPLEMENTATION.md`.

## 2. Biological translation

The body is not a bag of interchangeable resources. A biological organ is situated in a tissue, connected through vessels and nerves, supplied by energy and constrained by local conditions. Likewise, a GPU is not simply a faster CPU: its usefulness depends on VRAM, transfer paths, host memory, queueing, thermal limits, synchronization and the workload.

Engineering rules derived from this analogy:

- **Anatomy before behavior:** establish what is connected to what before diagnosing a bottleneck.
- **Local context:** a device's capability is conditioned by its memory domain, interconnect and thermal environment.
- **Specialized sensors:** never treat CPU utilization, GPU utilization, memory pressure, NVMe latency and temperature as interchangeable.
- **Unknown is not disconnected:** missing topology evidence remains Unknown, not a fabricated edge or zero-cost path.
- **Plasticity before structural change:** observe, correlate, simulate and shadow-evaluate before proposing any placement change.
- **Fault containment:** one missing provider must not invalidate independent topology facts or valid observations from other providers.

## 3. Body topology model

The proposed graph is typed and provenance-preserving.

### 3.1 Node classes

- HostSystem
- CpuPackage, CpuCore, CpuThread
- NumaNode, MemoryDomain
- Gpu, Accelerator, ComputeEngine
- StorageDevice (HDD, SATA SSD, NVMe namespace/controller when independently identified)
- Interconnect (PCIe link, fabric or other explicitly reported path)
- OperatingSystem, Kernel, Driver, Runtime

A node identity must be stable within its declared identity domain. Enumeration indexes alone are not stable identities. Device paths, OS identifiers, vendor/device identifiers and topology coordinates may be used only when their semantics are documented by the source provider.

### 3.2 Edge classes

- Contains: physical/logical containment (host → package → core → thread)
- AttachedTo: device attachment to a bus/controller/host
- AffinedTo: an explicitly reported CPU or NUMA affinity relation
- Accesses: a documented access relation between a compute device and a memory domain
- ConnectedBy: endpoints connected through a named interconnect
- UsesDriver: device-to-driver relation
- RunsOn: runtime-to-operating-system relation

An edge must carry its source, scope, observation time, evidence class and validation state. Do not infer a PCIe path, NUMA locality, shared memory, cache relationship or peer-to-peer capability merely because two devices are visible on the same host.

### 3.3 Evidence classes

- **Observed:** directly returned by a trusted OS/provider interface.
- **Declared:** supplied by an explicit configuration or user-confirmed inventory.
- **Derived:** computed deterministically from observed/declared facts under a documented rule.
- **Unknown:** evidence is absent, conflicting, stale or unsupported.

Derived facts must retain their parent evidence. Conflicts are represented explicitly; last-write-wins is prohibited. Unknown or conflicting edges cannot be used to claim a transfer path or rank placement candidates.

## 4. Resolver algorithm

The resolver is a pure transformation:

`Topology = resolve(inventory, topology_facts, provider_reports)`

It must:

1. Validate schema versions, stable IDs, namespaces and duplicate identities.
2. Preserve all source records and provider failure states.
3. Canonicalize only identities whose equivalence is explicitly justified.
4. Build nodes before edges and reject edges with missing endpoints.
5. Detect cycles only for edge classes that are required to be acyclic (for example, containment); do not incorrectly impose a tree on interconnect graphs.
6. Preserve parallel links and distinguish physical connectivity from logical access.
7. Emit unresolved references and conflicts as diagnostics rather than silently repairing them.
8. Produce a deterministic graph for identical inputs, independent of provider enumeration order.

No global hardware capability score is produced.

## 5. Temporal correlation and clock domains

The existing telemetry contract correctly prevents arithmetic across unrelated monotonic clocks. BA Core 1.4 must preserve that rule.

- Counter deltas are computed only within the same provider/device identity and clock domain.
- A BodySurvey collection timestamp is not a replacement for each provider's sample timestamp.
- Cross-provider correlation is allowed only when there is a documented clock mapping or a workload trace that supplies a common event clock.
- If no valid mapping exists, the correlator uses overlapping declared sampling intervals only when their uncertainty bounds are known; otherwise the pair is marked NotComparable.
- Stale, faulted, permission-denied, estimated and missing observations remain distinguishable.
- Sampling cadence and collection overhead are recorded; sampling itself must not create the bottleneck it claims to detect.

The correlator must never manufacture synchronized timestamps.

## 6. Shadow correlation model

The simulator remains a hypothesis generator. The shadow correlator evaluates that hypothesis against actual workload traces.

For each workload window, retain:

- workload identity and version;
- task demand and hard quality/reliability constraints;
- simulator candidate and predicted latency components;
- observed end-to-end latency and available component timings;
- resource observations with provider, device, unit, scope, clock and freshness;
- topology snapshot hash;
- missing/conflicting evidence and comparison eligibility.

For comparable observations, report component-wise error:

[
e_i = rac{|p_i-o_i|}{max(|o_i|,epsilon)}
]

where (p_i) is a prediction, (o_i) is the corresponding observation, and (epsilon) is a documented floor for the metric's unit. Do not aggregate unlike units into one score.

Report at least:
- sample count and eligible coverage;
- median absolute error and 90th-percentile absolute error per metric;
- signed bias per metric;
- prediction-vs-observation rank agreement when at least two candidates have comparable observations;
- confidence intervals or explicit insufficient-sample status;
- quality and reliability constraint violations separately.

No prediction is considered validated merely because the predicted winning device matches one observed run.

## 7. Pre-implementation scenario matrix

Before coding, the design must be exercised against deterministic fixtures covering:

| Scenario | Input condition | Required result |
|---|---|---|
| Asymmetric CPU/GPU | GPU kernel faster, transfer path slow | Preserve end-to-end components; no kernel-only winner |
| NUMA locality | Same compute device, different memory locality | Represent locality only when OS evidence supports it |
| NVMe queue pressure | High storage wait, low CPU load | Do not mislabel as CPU bottleneck |
| Thermal pressure | Temperature rises while sustained throughput falls | Correlate only within valid time windows |
| Missing GPU provider | CPU/RAM/storage valid, GPU denied | Partial body remains valid; GPU remains unknown |
| Conflicting inventory | Two providers disagree on device identity | Preserve conflict; no silent merge |
| Reordered enumeration | Same devices, different provider order | Identical canonical topology |
| Clock mismatch | Independent monotonic domains, no mapping | NotComparable; no cross-clock subtraction |
| Stale sample | One sensor exceeds freshness limit | Exclude it from current correlation and report why |
| Counter reset | Device/provider counter resets | Reset baseline; do not emit negative throughput |
| Unknown interconnect | GPU and host visible, link details absent | No invented bandwidth or connectivity edge |
| Sampling overhead | High-frequency sampling affects workload | Detect/report overhead; reduce cadence or mark experiment invalid |

These are acceptance scenarios, not claims that code or physical hardware has passed them.

## 8. Shadow-mode safety

The correlator is strictly observational. It may emit a diagnostic or a proposed placement record, but that record is inert data.

Forbidden in 1.4:
- setting CPU affinity or GPU device selection;
- moving allocations or model weights;
- changing NUMA policy;
- changing clocks, power limits, fan curves or thermal controls;
- issuing shell commands or writing to sysfs/procfs;
- loading kernel modules or firmware;
- automatically applying recommendations.

Any later active-placement phase requires a separate design, explicit user authorization, hard resource/quality/reliability limits, rollback, audit traces and a successful shadow-accuracy gate.

## 9. Validation gates before implementation

Implementation may begin only after these questions are resolved with fixtures and deterministic reasoning:

1. Are node and edge identities stable and namespaced?
2. Can each edge be traced to evidence and its limitations?
3. Are unknown, stale and conflicting states represented without numeric substitution?
4. Does resolver output remain deterministic under provider reordering?
5. Are clock-domain comparisons mathematically valid?
6. Can the correlator distinguish end-to-end latency from kernel/runtime time?
7. Are missing measurements excluded without hiding coverage loss?
8. Can quality/reliability constraints never be traded for speed?
9. Is observer overhead bounded and measured?
10. Can every shadow proposal be reproduced from its topology hash, workload trace and simulator version?

Required tests: unit tests, property tests for deterministic ordering and identity conflicts, replay fixtures, malformed-input tests, clock-domain tests, and benchmark tests for resolver/correlator overhead.

Suggested initial acceptance thresholds are deliberately conservative and must be calibrated on real workloads before being treated as universal: at least 100 eligible workload windows across at least 3 distinct runs for a metric-level accuracy claim; report median and p90 error rather than only a mean; no active placement until coverage, quality, reliability and rollback gates are independently approved. Insufficient data must result in Inconclusive, never Pass.

## 10. Implementation sequence after this gate

1. Add topology contracts and pure resolver with deterministic fixtures.
2. Add Linux read-only topology provider using documented interfaces and explicit allowlists.
3. Add workload trace contract with a common event clock or explicit clock mapping.
4. Add shadow correlator with per-metric error/coverage reports.
5. Replay synthetic and recorded traces; measure overhead.
6. Integrate with the asymmetric simulator in shadow mode only.
7. Review real-hardware results before designing any reversible placement experiment.

Windows, NVIDIA NVML, AMD SMI, Intel Level Zero and other vendor providers remain optional adapters. Each must have a separate license/version matrix and must fail independently. The BA core must not depend on proprietary vendor SDKs.

## 11. BCI and external biological interfaces

NeuroBridge remains a separate, optional interoperability boundary. This phase does not integrate Neuralink proprietary technology, firmware, SDKs, clinical procedures, patents or private protocols. Future BCI work requires documented and authorized interfaces, informed consent, privacy/security review, independent safety assessment and applicable regulatory compliance. No human neural data is needed for hardware-topology development.

## 12. Acceptance decision

BA Core 1.4 is complete only when the design gate, deterministic scenario matrix, data contracts, safety boundaries and implementation plan have been reviewed. A merged design document does not mean the resolver, correlator, physical providers or hardware adaptation are implemented.

**Next implementation target:** topology contracts + deterministic resolver, still read-only and without placement decisions.

