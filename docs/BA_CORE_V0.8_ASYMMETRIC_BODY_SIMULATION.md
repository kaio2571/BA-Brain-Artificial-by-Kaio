# BA Core 0.8 — Asymmetric Body Simulation and Placement Evaluation

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

Third-party hardware, silicon architectures, operating systems, drivers, firmware, runtimes, libraries and biological/scientific sources remain subject to their respective rights and terms. This document and the original implementation describe project-specific computational experiments; they do not claim ownership over nature, biological mechanisms, abstract ideas, or third-party technologies.

## Purpose

Extend passive body awareness with a deterministic synthetic laboratory. Before the BA can propose changing where work runs, it must be able to compare asymmetric computational bodies and explain why a resource is or is not advantageous for a particular task.

The simulator evaluates candidates; it does not schedule real work, probe hardware, allocate memory, change affinity, migrate data, or modify the operating system.

## Biological design principles translated into engineering constraints

- **Embodiment:** capability is contextual. A fast computational unit can be constrained by transport, memory, energy, synchronization or its surrounding environment.
- **Homeostasis:** preserve safe operating boundaries; do not pursue utilization at the expense of viability.
- **Allostasis:** anticipate persistent changes only after they are distinguished from transient noise.
- **Niche specialization:** different regions/tasks may favor different devices; do not force one global winner.
- **Plasticity before structural change:** measure and simulate before proposing placement; shadow proposals precede any active reallocation.
- **Resilience:** quality, reliability and resource feasibility are hard constraints, not values that can be silently traded for speed.

## Mathematical model

For a task (T) and candidate device (d):

[
L_d = Q_d + rac{B_{in}}{W_{in,d}} +
rac{C_T}{R_d cdot 	heta_d} +
rac{B_{out}}{W_{out,d}} + S_d
]

Where:
- (Q_d): queue wait;
- (B_{in}, B_{out}): input and output bytes;
- (W_{in,d}, W_{out,d}): effective transfer bandwidth in bytes/ms;
- (C_T): abstract work units;
- (R_d): effective throughput in work units/ms;
- (	heta_d): sustained throughput factor in (0, 1], representing thermal/power throttling;
- (S_d): synchronization cost.

Energy is reported separately:

[
E_d = C_T cdot e_d
]

A placement is feasible only if all hard constraints hold:

[
M_T le M_d,quad q_d ge q_{min},quad r_d ge r_{min}
]

where (M_T) is working memory, (M_d) is device capacity, (q_d) is quality, and (r_d) is reliability.

The simulator does **not** collapse latency, energy, quality and reliability into a single weighted score. It returns the Pareto frontier of feasible candidates. This avoids hiding a poor quality or reliability tradeoff inside an arbitrary weight.

## Pre-implementation scenario checks

A hand-calculated deterministic scenario matrix was used to test the governing equations before implementation. Example task:
- 1,000 abstract work units;
- 100 MiB input and 10 MiB output;
- 512 MiB working-memory requirement;
- minimum quality 0.95 and reliability 0.99.

Illustrative profiles (not measurements of real hardware):

| Scenario | CPU end-to-end (100 GB/s local-memory bandwidth) | GPU end-to-end | Expected outcome |
|---|---:|---:|---|
| Transfer-limited GPU (1,000 MiB/s (1,048,576 bytes/ms) each direction) | ~103.15 ms | ~128.00 ms | CPU wins despite slower kernel |
| Fast interconnect (10,000 MiB/s (10,485,760 bytes/ms) each direction) | ~103.15 ms | ~29.00 ms | GPU wins end-to-end |
| GPU VRAM 256 MiB | ~103.15 ms | Infeasible | CPU is the only feasible candidate |
| GPU sustained throughput factor 0.02 | ~103.15 ms | ~50,019.00 ms | CPU wins after severe throttling |

The same synthetic task also checks energy and quality independently. A faster candidate is not automatically accepted if its quality or reliability falls below the task's declared floor.

These checks validate internal consistency and demonstrate that the preferred device can change when the environment changes. They do not prove real-world performance, physical transfer rates, thermal behavior, or hardware compatibility.

## Implemented API

- `TaskDemand`: work, transfer sizes, working-memory requirement and minimum quality/reliability.
- `SyntheticDevice`: CPU/GPU compute candidate with throughput, memory capacity, transfer bandwidth, queue/synchronization costs, energy, quality, reliability and sustained thermal factor.
- `Memory`, `Storage` and `Interconnect` are not execution targets in this version; they are modeled as environmental constraints that shape a compute candidate. A later resource-graph model must represent their own capacity, bandwidth, latency, IOPS and topology explicitly.
- `simulate_placements`: validates inputs and evaluates every candidate independently.
- `PlacementAssessment`: exposes all latency components, energy, quality, reliability, feasibility and the blocking reason.
- `dominates` and `pareto_frontier`: preserve genuine multi-objective tradeoffs without a hidden scalar score.

The first version is single-task and contention-free. It does not model concurrent queue interactions, shared memory contention, PCIe topology, NUMA, cache hierarchy, storage IOPS, OS scheduling, driver behavior, power-state transitions or workload-dependent accuracy. Those are explicit later extensions, not implied capabilities.

## Deterministic tests added

1. A GPU can have a faster execution kernel yet lose end-to-end because transfer and synchronization dominate.
2. Increasing effective interconnect bandwidth can reverse the preferred candidate.
3. Insufficient VRAM is a hard feasibility failure, not an invitation to assume SSD paging is equivalent.
4. Sustained thermal throttling can reverse a GPU advantage.
5. Quality and reliability floors cannot be traded away for speed.
6. Pareto filtering preserves non-dominated latency/energy/quality tradeoffs.
7. Invalid profiles and duplicate device identities are rejected.
8. Storage and memory devices are rejected as compute targets rather than being mistaken for processors.

## Staged development path

1. **0.7.1 — Passive Body Awareness:** read-only baseline and persistent mismatch detection.
2. **0.8 — Synthetic Body Simulation:** compare hypothetical asymmetric bodies; no real placement changes.
3. **0.9 — Shadow Placement Proposals:** consume measured telemetry and workload traces, produce proposals only, and compare predicted vs observed outcomes.
4. **1.0 — Reversible, bounded placement experiments:** only after shadow accuracy, quality preservation, rollback, observability and user authorization are demonstrated.
5. **Later — Body adaptation:** consider memory locality, NUMA, CPU/GPU partitioning, storage tiers and topology-aware specialization using supported OS/runtime interfaces.
6. **Research frontier — silicon/firmware co-design:** only where documented vendor interfaces, programmable hardware or authorized development platforms expose safe control. Ordinary applications cannot rewrite arbitrary CPU/GPU silicon or microcode.

## Hardware and Neuralink boundary

The architecture may later support official, documented and authorized interfaces to external systems, including BCI interoperability research. This repository does not include Neuralink proprietary technology, SDKs, firmware, clinical protocols, or rights to them. A future NeuroBridge can only be an original adapter around interfaces whose provider explicitly permits that use. Human connection, data collection or training would require independent legal, medical, ethical, privacy and regulatory approvals. The BA's license cannot grant rights over Neuralink or any third party's technology.

## Acceptance gates before shadow placement

- [ ] Rust formatting, Clippy and all BA Core tests pass on the branch.
- [ ] Add multi-task and contention-aware scenarios.
- [ ] Add CPU-dominant, GPU-dominant, VRAM-limited, RAM-limited, transfer-limited, storage-limited, interconnect-limited and throttled profiles.
- [ ] Calibrate synthetic parameters against measured hardware traces from authorized read-only adapters.
- [ ] Validate prediction error across multiple workloads and repeated runs.
- [ ] Ensure quality, reliability, worst-region viability and rollback constraints remain intact.
- [ ] Keep all placement decisions shadow-only until a separate gate is reviewed.

**Success criterion:** the BA does not simply choose the most powerful component. It learns which body configuration is advantageous for a given task, under current constraints, and can explain when a nominally powerful component is being limited by its environment.

---
