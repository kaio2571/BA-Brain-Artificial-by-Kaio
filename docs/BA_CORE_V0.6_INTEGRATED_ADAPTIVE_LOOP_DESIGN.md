# BA Core 0.6 — Integrated Local Adaptive Loop (Design Gate)

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

Third-party publications, algorithms, software and technologies remain under their respective licenses. This document claims ownership only over the original project-specific architecture, contracts, experiments and documentation authored for AILocal Universal.

## Status and dependency gate

Research/design only. No runtime integration is implemented by this document.

This design is stacked on the BA Core 0.5 isolated allostatic prototype (PR #31), which itself depends on the corrected BA Core 0.4 homeostasis branch (PR #29). The current 0.5 implementation has passed BA Core formatting, Clippy and Rust tests, plus the repository Python and K.BA Rust workflows on its latest validated head. It remains Draft and is not a release.

The 0.6 objective is not to add more isolated biological metaphors. It is to connect already isolated mechanisms through one causally testable regional loop, while preventing duplicate state ownership, competing controllers, global homogenization and hidden resource transfers.

## Architectural boundary

The Brain Artificial (BA) is a distinct artificial adaptive/developmental substrate. It is not a conventional AI model, LLM, Transformer or agent.

- **BA substrate:** spatial regions, niches, environmental state, signal fields, receptors, phenotype, local regulation and future developmental mechanisms.
- **K.BA:** separate operational runtime for scheduling, resource coordination, persistence, execution and safety.
- **AILocal Universal:** platform for developing and integrating components.
- **External language/vision/action models:** optional providers or tools. They do not define BA identity or development.

The 0.6 loop belongs inside the BA substrate. K.BA may schedule it and enforce resource/safety limits, but must not become the biological controller or overwrite local regional state.

## Research question

Can a region combine environmental sensing, local signal exposure, phenotype plasticity, fast homeostatic regulation and slower allostatic target adaptation so that it remains viable while specializing to persistent local conditions—without collapsing neighboring niches into one global solution?

This is a hypothesis to test, not a claim of biological equivalence or superior performance.

## Proposed causal loop

```text
Local environment
      |
      v
Local observation + confidence / reliability
      |
      v
Signal production -> spatial transport -> uptake / degradation
      |                                  |
      +------------------------------> receptor exposure
                                         |
                                         v
                              local phenotype plasticity
                                         |
                                         v
                              local function / viability
                                         |
                          +--------------+--------------+
                          |                             |
                          v                             v
                 fast homeostatic response      persistence detector
                          |                             |
                          |                             v
                          |                    slow allostatic adaptation
                          |                             |
                          +---------- defended target <-+
                                         |
                                         v
                                  next local cycle
```

Every arrow is an explicit contract and an ablation point. A mechanism must not silently modify another subsystem's state.

## Canonical regional state and single ownership

The most important integration risk is duplicate ownership of the defended target.

- BA Core 0.4 currently stores a local target in `HomeostaticRegion`.
- BA Core 0.5 stores a slowly adaptive target in `AllostaticRegion`.
- A naive integration that copies one target into the other can create stale values, order-dependent behavior or two controllers fighting over the same state.

Before implementation, define one authoritative per-region regulation state, conceptually:

- `region_id`
- `regulated_state` (fast-changing controlled variable)
- `defended_target` (single source of truth; modified only by the allostatic layer)
- `reference_target` (diagnostic baseline, not a global optimum)
- `local_environment_estimate`
- `cue_confidence`
- `persistence_memory`
- `homeostatic_reserve`
- `adaptation_reserve`
- `allostatic_load`
- `phenotype_snapshot_id`

Homeostasis receives a read-only target value for each update. Allostasis may propose a bounded target change and commit it only after the region-level validation gate. Neither controller owns a second mutable copy of the defended target.

This may require a future API such as `step_with_target(..., defended_target)` or a shared `RegionalRegulationState`. Do not implement either API until a migration plan preserves the standalone 0.4 and 0.5 contracts.

## Mechanism contracts

### 1. Environment observation and mapping

Raw environment measurements must not be treated as a desired regulatory target automatically.

The mapper must declare:
- which environmental variables are observable;
- calibration and normalization;
- uncertainty / cue confidence;
- observation delay and missing-data behavior;
- local mapping from observed conditions to a desired target;
- whether the mapping is fixed, learned or externally supplied.

Low-confidence, missing or out-of-domain cues must fail closed: they may inform diagnostics, but must not silently move a defended target.

### 2. Signal ecology

Reuse the isolated 0.3 signal mechanisms:
- local production;
- transport across explicit region connections;
- permeability/barriers;
- uptake and degradation;
- receptor response and exposure duration.

The signal ledger must distinguish concentration from amount. Across unequal region volumes, transport conserves amount; production, uptake and degradation are explicit source/sink terms.

Signals communicate environmental information. They do not directly overwrite phenotype or target state. Receptor interpretation is a separate causal step.

### 3. Phenotypic plasticity

Reuse the 0.1 unit/phenotype abstraction only as an initial test substrate.

- Plasticity acts on local units and remains bounded.
- The target passed to phenotype adaptation must be derived from the local niche and validated signal/receptor state.
- Acquired phenotype is not genotype and is not automatically heritable.
- Plasticity cost and recovery must be measured separately from homeostatic and allostatic budgets.

### 4. Fast homeostasis

The 0.4 mechanism remains responsible for local compensation around the current defended target.

- It must not change the defended target.
- It must preserve physical bounds, actuator capacity, reserve accounting and state/boundary ledgers.
- It must not average targets across regions.
- Saturation must be visible; a depleted reserve must not be replenished implicitly.

### 5. Slow allostasis

The 0.5 mechanism may move the defended target only after persistent local mismatch.

- Activation uses filtered persistence.
- Release uses the current local residual deadband, avoiding premature deactivation at a signed-memory zero crossing.
- Target movement is bounded by the current local desired target, physical limits, maximum rate and a dedicated adaptation reserve.
- Allostatic load remains a separate burden ledger with explicit accrual and recovery.
- A residual within the deadband is permitted and must be reported; exact equality is not promised.
- Cue confidence must gate target movement in a future integrated version.

## Timescale and update ordering

Do not assume one universal biological timescale hierarchy. Each subsystem must expose its own time constant, update interval and substep budget.

Initial engineering hypothesis:
- signal transport / reaction: fine local substeps when required by the explicit stability bound;
- phenotype plasticity: intermediate updates;
- homeostatic regulation: fast local feedback;
- allostatic target adaptation: slower persistence-gated updates.

The final ordering must be tested for partition sensitivity. Each tick must state whether signal exposure is measured before or after phenotype change, whether homeostasis sees the old or new target, and whether allostasis changes the target for the current or next tick. The recommended default is a staged update: all subsystems read a consistent start-of-tick snapshot, produce candidate updates, validate independently, then commit in a declared order. No subsystem may observe partially committed peer state within the same tick.

## Resource and conservation ledgers

Keep independent ledgers; never convert between them implicitly.

| Ledger | Accounted mechanisms | Must not be used for |
|---|---|---|
| Signal amount | Production, transport, uptake, degradation | Energy or fitness |
| Phenotype cost | Local phenotype changes / plasticity | Homeostatic reserve |
| Homeostatic reserve | Fast correction cost | Allostatic target movement |
| Adaptation reserve | Defended-target movement cost | Fast correction |
| Allostatic load | Sustained displacement burden, recovery | Spendable energy or hidden reserve |
| Compute budget | CPU/GPU/RAM/VRAM and per-tick work | Biological energy ledger |

For each region, reports must close the applicable state, signal, energy and load ledgers within declared numerical tolerances. A failed regional candidate update must not partially commit other regions in an atomic batch.

## Multi-objective regional viability

Do not collapse system success into one scalar fitness value.

Each region should report a vector containing at least:
- viability margin / constraint violations;
- local functional performance;
- recovery after perturbation;
- phenotype adaptation cost;
- homeostatic reserve remaining;
- adaptation reserve remaining;
- allostatic load;
- target tracking error;
- robustness under cue noise and delay.

At system level report:
- mean and median;
- lower quantile (e.g. 10th percentile);
- worst-region value;
- number of regions below viability floor;
- between-region phenotype/target diversity;
- energy and compute cost;
- Pareto-dominance comparisons.

A high mean must never hide the collapse of a minority niche. Diversity is not automatically good: it is useful only when it corresponds to viable specialization or robust response diversity.

## Required baselines and ablations

Compare on matched initial states, environmental schedules and resource budgets:

1. no regulation / fixed phenotype;
2. phenotype plasticity only;
3. homeostasis only (0.4, fixed target);
4. allostasis only (0.5, no phenotype coupling);
5. signal + receptor only;
6. signal + phenotype plasticity;
7. signal + phenotype + homeostasis;
8. full candidate loop;
9. shared-global target controller;
10. oracle / perfect-observation reference (upper bound only).

Remove one mechanism at a time. If removing a mechanism does not change the predicted causal outcome, the mechanism is either unnecessary or not connected as intended.

## Environmental validation matrix

- identical neighboring niches: test whether limited sharing improves noise robustness without unnecessary communication cost;
- divergent adjacent niches: preserve local specialization and prevent global homogenization;
- short pulses and periodic noise: reject false target adaptation;
- persistent regime shifts: adapt gradually within energy and target bounds;
- reversal: recover toward the new local demand without stale-memory overshoot or permanent lock-in;
- gradual drift and abrupt shifts;
- alternating environments with different cycle periods;
- signal barriers, permeability gradients, unequal region volumes and transport delays;
- missing, noisy and low-confidence environmental cues;
- depleted homeostatic reserve, depleted adaptation reserve and high allostatic load;
- 1, 2, 4, 8, 16, 64 and 256 regions, with line, ring, grid, clustered and sparse topologies;
- heterogeneous local resource costs and different target maps.

Use paired deterministic schedules first, then fixed-seed stochastic schedules and confidence intervals.

## Acceptance gates before runtime integration

1. 0.3, 0.4 and 0.5 remain independently green on their own test matrices.
2. One authoritative defended target per region; no duplicate mutable target state.
3. All signal, phenotype, state, reserve and load ledgers close.
4. No partial commit after an invalid region or numeric overflow.
5. Short transients do not produce material target drift within the declared operating envelope.
6. Persistent changes improve local viability or recovery against fixed-target baselines without violating resource budgets.
7. Reversal and cue uncertainty do not cause unbounded drift, premature lockout or oscillatory controller conflict.
8. Divergent neighboring niches retain viable local differentiation; worst-region outcomes are not hidden by averages.
9. Full-loop benefit is reproduced across paired seeds and multiple environmental schedules.
10. Runtime cost and memory per region are measured before scale claims.

Failure of any gate returns the design to isolated component tests. It does not authorize automatic parameter tuning until the failed hypothesis and metric are understood.

## Implementation sequence after approval

1. Freeze and version the 0.3/0.4/0.5 contracts.
2. Define the canonical regional state and single target ownership.
3. Add read-only adapter interfaces; preserve existing standalone APIs.
4. Connect signal exposure to receptor response only.
5. Connect receptor response to bounded phenotype plasticity.
6. Connect local viability/performance to the homeostatic state variable.
7. Add allostatic target update as a later-tick candidate, gated by cue confidence and persistence.
8. Add the full multi-objective benchmark and ablation matrix.
9. Only after isolated success, evaluate integration with K.BA scheduling and resource controls.

NeuralDNA, NeuralStem, heritable variation, reproduction, structural rewiring, neuromorphic execution and NeuroBridge/BCI remain outside 0.6. They must not be coupled as shortcuts around these gates.

## Scientific and ownership boundaries

Biological mechanisms are inspiration for falsifiable computational abstractions, not proof of biological equivalence. The design does not claim ownership over natural processes, published facts, third-party products, model weights, datasets, trademarks, patents or device protocols.

Any future BCI adapter remains optional and independent, requires explicit consent and officially documented/authorized interfaces, and is subject to separate privacy, safety and regulatory review. No proprietary Neuralink SDK, firmware or confidential protocol is included.

---

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary
