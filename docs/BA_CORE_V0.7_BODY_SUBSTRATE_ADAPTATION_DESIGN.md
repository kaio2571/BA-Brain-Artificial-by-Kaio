# BA Core 0.7 — Body–Substrate Adaptation (Research and Design Gate)

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

Third-party publications, software, hardware, models, drivers, SDKs and device technologies remain under their respective licenses and terms. This document claims ownership only over the original project-specific formulation and documentation authored for AILocal Universal.

## Status and relationship to prior work

Research/design gate only. No runtime implementation, automatic hardware tuning, operating-system modification, firmware modification, BCI connection or change to `main`.

This proposal extends the BA Core 0.6 integrated adaptive-loop design. It adds the computational body (hardware, operating system, drivers, runtimes and interconnects) as an explicitly observed environment that can shape the BA's organization.

The Brain Artificial (BA) is a distinct artificial adaptive and developmental substrate, not a conventional Artificial Intelligence model. K.BA remains a separate operational runtime/coordinator. AILocal Universal remains the development and integration platform. External language models and specialist engines are optional providers, not the identity or developmental substrate of the BA.

## 1. Central principle: Body–Substrate Adaptation (PACS)

**Project principle:** the BA's functional organization must be conditioned by the capabilities, constraints, costs and changing state of the computational body that sustains it.

The hardware is not merely a pool of interchangeable resources. It is part of the BA's environment and imposes selective pressures on viable arrangements of regions, functions, data, signals and execution paths.

The BA must not assume that CPU, GPU, RAM, VRAM, SSD, network, operating system or a particular vendor technology is inherently preferable. It must assess which combination is advantageous for each function under current conditions and measured end-to-end cost.

A machine with a powerful GPU and a comparatively weak CPU may benefit from GPU-resident parallel work, batching and reduced host-device synchronization. But that arrangement is not automatically optimal: serial control, branching, small workloads, data preparation, memory transfers, kernel launch overhead, VRAM limits, driver behavior and contention can reverse the advantage.

The target is not maximum utilization of every component. The target is sustainable regional viability and useful work under explicit quality, latency, energy, memory and reliability constraints.

PACS is an original project-specific architectural principle. It is not a claim that a computer is biologically equivalent to an organism.

## 2. Biological foundations translated into engineering hypotheses

The following biological mechanisms motivate testable computational abstractions:

### 2.1 Environmental assessment before plastic change

Phenotypic plasticity is commonly preceded by acquisition and assessment of environmental information. A response can be adaptive, neutral or maladaptive; therefore, a detected environmental change must not automatically trigger structural reorganization.

Computational hypothesis: measure the current body, workload and regional state; estimate confidence and persistence; compare the current phenotype/placement with alternatives; then permit bounded change only when expected benefit exceeds cost and risk.

References:
- Hill, Pfennig & Pfennig (2024), *Assessment and the regulation of adaptive phenotypic plasticity*, Development 151, dev203101. DOI: 10.1242/dev.203101.
- Seebacher & Little (2025; published 2026), *Mechanisms underlying phenotypic plasticity in response to environmental change*. DOI: 10.1111/brv.70100.

### 2.2 Robustness and plasticity are complementary

Living systems preserve critical functions while allowing other traits to change. Stability is actively maintained and does not require a frozen structure.

Computational hypothesis: protect critical invariants and viability floors while allowing local routing, resource allocation, cache placement, region specialization and execution strategy to change.

Reference:
- *On the Reciprocally Causal and Constructive Nature of Developmental Plasticity and Robustness* (2019). PMCID: PMC6335315.

### 2.3 Niche construction and feedback

Organisms can modify the environments that subsequently influence them.

Computational hypothesis: BA reorganizations can alter queue pressure, communication patterns, cache locality, memory residency and contention. The resulting body state must be re-observed; an action's predicted benefit cannot be assumed to persist after it changes the environment.

Reference:
- *Developmental plasticity: re-conceiving the genotype* (2017). PMCID: PMC5566816.

### 2.4 Individual plasticity is not intergenerational evolution

Within-lifetime adjustment, developmental change, inherited variation and population-level selection are different processes.

Computational boundary:
- runtime routing and placement = operational adaptation;
- reversible changes to region roles and resource affinities = phenotypic plasticity;
- development of new persistent structures = developmental plasticity, requiring separate gates;
- inherited blueprints and lineage-level selection = future evolutionary research, not part of this design gate.

Reference:
- *Developing the genotype-to-phenotype relationship in evolutionary theory: A primer of developmental features*. DOI: 10.1111/ede.12434.

## 3. The computational body: what must be observed

The body profile must be discovered at runtime, versioned and treated as uncertain, not hard-coded from product names or peak specifications.

### 3.1 Hardware and interconnect

Observe where supported:
- CPU topology, cores, threads, cache hierarchy, instruction sets, NUMA nodes and sustained frequency;
- GPU devices, compute capabilities, execution units, VRAM, memory bandwidth, supported kernels and concurrent execution;
- RAM capacity, bandwidth, pressure and NUMA locality;
- storage type, throughput, latency, queue depth and free capacity;
- PCIe or other host-device link generation, width, negotiated state and measured transfer throughput;
- network bandwidth, latency, loss and peer availability;
- temperature, power, throttling and reliability counters when exposed by authorized interfaces.

Nominal specifications are priors, not measured performance. Sustained throughput and end-to-end task cost are the relevant observations.

### 3.2 Operating system and software environment

Observe:
- OS and kernel version;
- scheduler and process affinity behavior;
- cgroups, quotas, container limits and memory pressure;
- NUMA policy and memory placement;
- GPU driver version and reported device capabilities;
- runtime, compiler, kernel library and backend versions;
- filesystem and I/O behavior;
- permissions, sandbox boundaries and available telemetry.

The OS, drivers and runtime can favor or constrain particular organizations. The BA must characterize these effects empirically and must not assume that a nominally supported feature is enabled, performant or available to its process.

No automatic driver replacement, kernel tuning, overclocking, firmware modification, privilege escalation or OS policy mutation is authorized by this design.

### 3.3 Workload and BA internal state

Observe:
- task shape, parallelism, dependency depth and data locality;
- input/output sizes, batchability and precision requirements;
- queue wait, launch overhead, synchronization and transfer time;
- per-region progress, starvation, retries, errors and deadline misses;
- signal transport, receptor exposure, plasticity and regulation costs;
- resource budgets, reserve levels, allostatic load and regional viability.

Resource telemetry must be connected to actual work and outcomes. A utilization percentage without task context is insufficient.

## 4. Detecting desynchronization

Desynchronization means a persistent mismatch between the current BA organization and the actual body/workload environment, not simply a component being busy.

Candidate indicators:
- growing queue age or queue length with poor throughput;
- GPU idle while CPU queues grow, or CPU stalled while waiting for GPU work;
- high GPU occupancy with low useful throughput;
- host-device transfer or synchronization time dominating compute time;
- VRAM pressure while usable system RAM remains;
- page faults, swapping, allocator stalls or memory fragmentation;
- NUMA-remote access penalties;
- thermal/power throttling and declining sustained throughput;
- repeated kernel fallback, compilation, driver errors or backend changes;
- one region monopolizing resources while others fail to make progress;
- rising tail latency, variance, retry rate or failure rate;
- prediction residuals that remain high across multiple observation windows.

No single indicator is sufficient. The detector must combine independent evidence and distinguish:
1. transient noise;
2. normal workload phase changes;
3. persistent environmental regime changes;
4. hardware/software faults;
5. model or telemetry uncertainty.

Use filtered observations, confidence estimates, persistence gates and hysteresis. A short GPU utilization spike must not trigger a reorganization of the BA.

## 5. Candidate adaptive responses

Responses should be ordered by reversibility and cost.

### Level A — operational adaptation (fast)

- Select CPU, GPU or mixed execution per operation.
- Change task batching and concurrency within safe limits.
- Reduce avoidable synchronization and host-device transfers.
- Pin data or tasks to a locality domain when measurements justify it.
- Change queue priority or scheduling policy within configured permissions.
- Select an available backend/kernel implementation.
- Pause or throttle noncritical work when critical regions approach viability limits.

### Level B — phenotypic/resource organization (medium)

- Reassign region-to-device affinities.
- Move caches, working sets and data closer to the execution site.
- Split or combine work units when profiling demonstrates a benefit.
- Change communication topology or frequency between regions.
- Replicate read-mostly state when the consistency and memory costs are justified.
- Create specialist regional roles for distinct device capabilities.
- Retire or deactivate persistently unproductive execution paths, preserving reversible snapshots.

### Level C — developmental reorganization (slow, separately gated)

- Develop new persistent region specializations.
- Create new execution structures or region subdivisions.
- Change structural connectivity or long-lived data organization.
- Retain successful adaptations as candidate developmental patterns.

Level C is not authorized for implementation by this design document. It requires a separate developmental model, resource accounting, rollback, and evidence that the change is not merely overfitting one benchmark.

### Level D — lineage evolution (future research only)

- Preserve selected developmental blueprints as versioned heritable candidates.
- Test variation across isolated lineages and changing hardware environments.
- Compare survival, task performance, resource cost, robustness and diversity across generations.

No reproduction, genetic inheritance or evolutionary claims are implemented here.

## 6. Adaptation decision model

For candidate organization (a), region (r), workload (w) and body state (b), estimate:

`U(a|r,w,b) = Q - \lambda_L L - \lambda_E E - \lambda_M M - \lambda_X X - \lambda_R R`

Where:
- `Q`: validated useful output/quality;
- `L`: end-to-end latency, including queueing, loading, transfer, synchronization and execution;
- `E`: energy or power cost when measurable;
- `M`: memory pressure/cost;
- `X`: communication and coordination overhead;
- `R`: reliability, deadline and recovery risk;
- `lambda`: declared, workload-specific trade-off weights.

This is a candidate ranking function, not a universal biological fitness scalar. Hard constraints and regional viability floors must be evaluated separately. A high average score cannot conceal a failing region.

Use measured distributions, not only averages: median, p90/p95/p99, worst region, lower quantiles, variance and confidence intervals. Compare candidates under matched initial states, input data, quality thresholds and resource budgets.

A candidate change is eligible only if:
1. the mismatch is persistent and confidence is sufficient;
2. predicted benefit exceeds switching, migration and coordination costs;
3. all hard resource and safety constraints remain satisfied;
4. critical regions remain above viability floors;
5. the candidate can be evaluated in shadow/canary mode;
6. rollback is available and its cost is known.

## 7. Timescales and ownership boundaries

- Fast: task routing, queue selection, batch size and bounded concurrency.
- Medium: device affinity, cache/data placement, regional workload distribution and communication patterns.
- Slow: persistent region specialization and structural development, after independent validation.
- Generational: inherited developmental variation and selection, future research only.

The BA substrate owns its regional phenotype and local adaptation state. K.BA owns operational scheduling, process lifecycle, permissions, execution coordination and resource enforcement. A body-observation adapter provides measured hardware/OS/runtime facts. The adapter reports; it does not decide the BA's developmental phenotype.

There must be no duplicate mutable ownership of the same state. The 0.6 rule of one canonical defended target per region remains applicable. Resource observations are inputs with timestamps, provenance, confidence and validity windows.

## 8. Proposed contracts (design only)

- `BodyProfile`: discovered hardware/OS/runtime inventory and version identifiers.
- `BodyTelemetry`: time-stamped dynamic measurements and provenance.
- `WorkloadProfile`: operation shape, data movement, parallelism and quality constraints.
- `RegionalDemand`: per-region resource demand, urgency and viability constraints.
- `MismatchState`: observed-versus-predicted residuals, persistence and confidence.
- `PlacementCandidate`: proposed region/device/data/queue arrangement.
- `AdaptationCost`: migration, warm-up, compilation, energy, memory and disruption costs.
- `CandidateEvaluation`: shadow/canary results, confidence intervals and constraint checks.
- `AdaptationCommit`: atomic, versioned change with provenance and rollback reference.
- `BodyChangeEvent`: hardware, OS, driver, runtime, topology or thermal regime change.

These are conceptual contracts; names and field layouts must be reconciled with existing Rust and Python APIs before implementation.

## 9. Validation matrix before runtime implementation

Build a deterministic simulation harness first. Then validate against real machines using read-only telemetry and reproducible benchmarks.

### 9.1 Synthetic body configurations

- CPU-dominant / weak GPU;
- GPU-dominant / comparatively weak CPU;
- balanced CPU/GPU;
- GPU with high compute but constrained VRAM;
- high RAM / slow storage;
- NUMA system with asymmetric memory locality;
- fast device with constrained PCIe/interconnect;
- thermal/power-limited system;
- CPU-only system;
- multiple heterogeneous GPUs.

### 9.2 Environmental changes

- Driver/runtime upgrade or backend loss;
- sudden VRAM pressure;
- RAM pressure and swapping;
- PCIe bandwidth reduction;
- GPU thermal throttling;
- CPU frequency reduction;
- NUMA placement change;
- network delay/loss for authorized remote nodes;
- mixed short bursts and persistent workload shifts;
- simultaneous regions with conflicting resource needs.

### 9.3 Baselines and ablations

Compare:
1. static CPU-only placement;
2. static GPU-only placement;
3. fixed heuristic placement;
4. profile-guided but nonadaptive placement;
5. adaptive placement without persistence/confidence gates;
6. adaptive placement with persistence, confidence and hysteresis;
7. adaptive placement with shadow evaluation and rollback;
8. oracle placement (upper-bound reference only).

Remove one mechanism at a time. If an ablation does not change the expected outcome, revisit whether the mechanism is necessary or actually connected.

### 9.4 Required metrics

- task quality and correctness;
- throughput and end-to-end latency;
- queue delay and tail latency;
- CPU/GPU utilization interpreted alongside useful throughput;
- host-device transfer and synchronization time;
- RAM/VRAM peak and memory pressure;
- energy/power and thermal throttling where measurable;
- migration, warm-up and compilation cost;
- failures, retries, deadline misses and recovery time;
- per-region progress and worst-region viability;
- adaptation frequency, false-adaptation rate and rollback rate;
- stability under repeated environment changes;
- diversity of viable regional specializations;
- overhead of observation and adaptation itself.

### 9.5 Acceptance gates

1. No adaptation based solely on one utilization metric.
2. Short transients do not trigger expensive structural changes.
3. Persistent body/workload changes are detected within a declared delay.
4. Candidate placement improves end-to-end outcome over matched baselines, not merely device utilization.
5. Data movement, synchronization and migration costs are included.
6. Quality and reliability do not regress beyond predeclared limits.
7. No critical region is starved to improve average throughput.
8. All resource budgets and state transitions remain bounded and auditable.
9. Failed candidate evaluation leaves the active organization unchanged.
10. Rollback restores a valid prior state.
11. Observation and control overhead is measured and bounded.
12. Results reproduce across seeds, workload schedules and multiple body configurations.

Failure of a gate returns the proposal to simulation or isolated component testing. It does not authorize silent parameter tuning.

## 10. Implementation sequence after design approval

1. Audit existing Adaptive Resource Manager, K.BA resource graph, engine adapters, NeuralMap, Neural Elastic Simulator and telemetry contracts.
2. Map existing APIs to the proposed conceptual contracts; remove duplication rather than create parallel managers.
3. Implement read-only body discovery and telemetry first.
4. Build a deterministic body/workload simulation harness with synthetic asymmetric devices.
5. Validate mismatch detection independently from adaptation.
6. Validate placement candidates in shadow mode against fixed baselines.
7. Add reversible operational adaptation only after acceptance gates pass.
8. Add medium-timescale regional affinity and data-placement experiments.
9. Integrate with BA Core's local signal/plasticity/homeostasis/allostasis loop only through explicit, versioned contracts.
10. Consider developmental reorganization only after the integrated loop demonstrates stable benefits across multiple body profiles.

Do not implement all levels at once. The first proof should be a single measurable case: a GPU-dominant machine where the BA discovers which operations benefit from GPU placement and which remain better on CPU after transfer and synchronization costs are included.

## 11. Relationship to existing AILocal Universal architecture

- **BA Core 0.1–0.5:** supplies spatial adaptation, signal ecology, homeostasis and isolated allostatic adaptation.
- **BA Core 0.6:** defines how those mechanisms form one causal local adaptive loop.
- **PACS / 0.7:** adds the computational body as an observed environment and introduces hardware-conditioned organization.
- **K.BA:** schedules and enforces execution; it must not become the BA's biological/developmental controller.
- **Adaptive Resource Manager:** likely provides or shares operational telemetry and resource enforcement; its current implementation must be audited before assigning ownership.
- **NeuralMap:** candidate representation of spatial/functional regions and affinities; exact reuse must be established by code audit.
- **Neural Elastic Simulator:** candidate environment for synthetic body/workload experiments; reuse must be established by code audit.
- **NeuralInjector / NeuralPlugin:** may eventually distribute portable, hardware-specific specializations. The official package extension remains `.neuralinjector`; NeuralPlugin remains its manager. Such packages must declare compatibility, requirements, provenance, measurements and rollback metadata.
- **NeuralDNA / NeuralStem:** remain future developmental/hereditary research; not prerequisites for runtime hardware adaptation.
- **External engines/models:** optional specialist resources, not the BA's identity.

No component should be described as implemented merely because it appears in this architecture.

## 12. Neuralink and future BCI boundary

A future NeuroBridge may be considered only as an optional, independently permissioned adapter using officially documented and authorized interfaces. It must remain outside the BA Core and must not be required for the BA to function.

This project license cannot grant rights to Neuralink hardware, software, SDKs, firmware, protocols, clinical data or trademarks. No proprietary or confidential Neuralink material is included or assumed available.

A BCI connection is not authorization to train, modify or control a human brain. Any future research involving human neural data or stimulation requires informed consent, device/vendor authorization, clinical and regulatory oversight, independent safety review, data minimization, security controls and clear separation between assistive device control and any experimental learning objective. The current design implements none of these capabilities.

## 13. Consolidated project direction

The BA should progress through distinct layers:

1. **Environmental adaptation:** viability, local plasticity, homeostasis and allostasis.
2. **Spatial organization:** regions, niches, signals, receptors and differentiated local functions.
3. **Body-conditioned adaptation:** discover the actual hardware/software body, detect desynchronization and reorganize resource/function placement.
4. **Development:** persistent specialization and structural growth under explicit developmental controls.
5. **Evolution:** heritable variation and selection across isolated lineages, only after earlier layers are demonstrated.

The immediate objective is not to create more modules. It is to demonstrate that a small BA substrate can perceive a changing environment, adapt locally, preserve viability and show measurable benefit when the computational body is asymmetric or changes over time.

---

## References

1. Hill, K. A. P., Pfennig, K. S. & Pfennig, D. W. (2024). *Assessment and the regulation of adaptive phenotypic plasticity*. Development 151, dev203101. DOI: 10.1242/dev.203101.
2. Seebacher, F. & Little, A. G. (2025/2026). *Mechanisms underlying phenotypic plasticity in response to environmental change*. Biological Reviews. DOI: 10.1111/brv.70100.
3. *On the Reciprocally Causal and Constructive Nature of Developmental Plasticity and Robustness* (2019). PMCID: PMC6335315.
4. *Developmental plasticity: re-conceiving the genotype* (2017). PMCID: PMC5566816.
5. *Developing the genotype-to-phenotype relationship in evolutionary theory: A primer of developmental features*. DOI: 10.1111/ede.12434.
6. Carvalho, M. N. L., Simitsis, A., Queralt, A. & Romero, O. (2024). *Workload Placement on Heterogeneous CPU-GPU Systems*. PVLDB 17(12), 4241–4244. DOI: 10.14778/3685800.3685845.

Natural biological processes, scientific facts and third-party technologies are not claimed as project intellectual property. Original project-specific formulations, software and documentation remain reserved to K410Sh4 under the stated proprietary project terms.
