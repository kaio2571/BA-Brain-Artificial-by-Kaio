# BA Core 0.5 — Local Allostatic Adaptation (Design Gate)

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

Third-party publications and technologies remain under their respective licenses. This document claims ownership only over the original project-specific formulation and implementation authored for AILocal Universal.

## Status

Research/design gate only. No runtime implementation, no K.BA integration, no NeuralDNA/NeuralStem coupling, and no BCI interface. This branch is based on `feature/ba-core-homeostasis-v0.4`; BA Core 0.4 must pass its corrected CI gate before 0.5 implementation is promoted.

## Objective

Allow each BA region to adjust its own regulated target when local environmental demands persist, while rejecting short disturbances, retaining regional diversity, respecting physical bounds, and accounting for adaptation and maintenance costs.

The Brain Artificial (BA) is an artificial adaptive/developmental substrate, distinct from conventional Artificial Intelligence. K.BA remains a separate operational runtime.

## Biological inspiration translated into testable hypotheses

1. **Allostasis / predictive regulation:** biological regulation can change defended levels and prepare for anticipated demand rather than merely restore invariant values. This motivates a slowly adjustable local target, not a global controller. Sterling (2012), DOI: 10.1016/j.physbeh.2011.06.004; Schulkin (2019), DOI: 10.1016/j.tins.2019.07.010.
2. **Energetic trade-offs:** sustained adaptive responses have costs and can compete with maintenance, growth and repair. Target movement and sustained displacement therefore require explicit budgets. Energetic model of allostatic load, PMID: 36302295.
3. **Ecological resilience and regime shifts:** persistence, response diversity, thresholds and alternative regimes matter; resilience is not identical to returning to one previous state. Folke et al. (2004), DOI: 10.1146/annurev.ecolsys.35.021103.105711; Angeler & Allen (2018), adaptive capacity framework.
4. **Hysteresis / history dependence:** transitions into and out of regimes may occur at different thresholds. A two-threshold gate is proposed to prevent noisy switching; it is an engineering abstraction inspired by ecological hysteresis, not a claim that all organisms use this exact mechanism.

These sources motivate hypotheses; they do not prove that this computational model is biologically equivalent or superior.

## Proposed local state

Each region owns independent values:

- `target`: current defended operating target (inherited from 0.4).
- `environmental_desired_target`: output of an explicit, local environment-to-target mapping. It must not be assumed equal to raw environmental measurements.
- `persistence_memory`: low-pass filtered mismatch between desired and current target.
- `adaptation_active`: local hysteresis state.
- `adaptation_reserve`: finite budget dedicated to changing the target.
- `allostatic_load`: cumulative maintenance burden from sustained displacement, with an explicit recovery/decay rule to be tested.
- local target bounds, maximum target-change rate, activation/deactivation thresholds and cost coefficients.

Do not pool targets across regions. A global coordinator may report aggregate metrics, but must not overwrite local target state.

## Candidate dynamics

For local desired target (d_i(t)), current target (r_i(t)), persistence memory (p_i), and time step `dt`:

`p_i(t+dt) = p_i(t) + (1 - exp(-dt/tau_i)) * ((d_i(t) - r_i(t)) - p_i(t))`

Hysteresis gate:

- enter adaptation when the absolute filtered persistence memory `abs(p_i) >= theta_on_i`;
- while active, remain engaged through a sign reversal in the delayed memory and release only when the current local residual `abs(d_i - r_i) <= theta_off_i`;
- require `0 <= theta_off_i < theta_on_i`.

The release condition deliberately uses the current local residual rather than the signed low-pass memory. A signed memory necessarily crosses zero during a regime reversal; releasing at that instant can switch regulation off before the target has returned toward the new local demand. The lower threshold is therefore a residual deadband, not a second threshold on the delayed signal. This intentionally permits a small residual offset up to the release threshold; exact equality is not promised, and the deadband must be evaluated against the scale and tolerance of each regulated variable.

When active, proposed target movement is bounded:

`delta_r = clamp(k_a_i * p_i * dt, -v_max_i * dt, +v_max_i * dt)`

Then clip to the region's permitted target interval **and to the remaining signed distance to the current desired target**. The latter is essential: persistence memory is delayed, so without a current-cue gap cap stale memory can continue moving the defended target past the environmental target after the regime has changed or the target has caught up. Charge adaptation reserve only for the applied movement, not the requested movement. Reject non-finite values and invalid parameter order before mutating any region.

This candidate is intentionally not final: implementation must compare exact/closed-form and discrete-time variants, verify timestep refinement, and establish whether the chosen persistence memory should track environmental cues, target error, or both.

## Resource accounting

Keep three ledgers separate:

1. **Homeostatic reserve:** the 0.4 budget for immediate correction.
2. **Adaptation reserve:** energy spent moving the defended target.
3. **Allostatic maintenance load:** recurring cost of sustaining a displaced target or altered regulatory mode.

No reserve may become negative or be created by rounding. Costs must be charged to actual applied state changes. A replenishment mechanism is excluded until a separate source/turnover model is validated.

Candidate cost:
`adaptation_cost = c_move * abs(applied_delta_target)`

Candidate maintenance:
`maintenance_cost = c_load * abs(target - local_reference_target) * dt`

The local reference target is a diagnostic baseline, not a universal target. Load recovery/decay must be bounded and explicitly accounted for; it must not silently erase energy debt.

## Validation matrix required before implementation

Compare at least:

- fixed target (0.4 baseline);
- adaptive target with persistence gate;
- adaptive target without persistence gate;
- no homeostatic correction;
- oracle target (upper-bound reference only, never a deployable controller).

Environmental scenarios:

- isolated positive and negative pulses;
- short, medium and long regime shifts;
- noisy stationary environment;
- gradual drift;
- abrupt shift followed by reversal;
- alternating regimes;
- different simultaneous regimes in neighboring regions;
- heterogeneous local target maps and physical bounds;
- depleted adaptation reserve and depleted homeostatic reserve.

Parameter sweeps:

- `dt/tau`, persistence time constant, activation/deactivation thresholds;
- target adaptation gain and maximum rate;
- movement and maintenance costs;
- available reserves;
- noise amplitude, pulse duration and shift magnitude;
- region count and spatial connectivity (while keeping target control local).

Required metrics:

- false adaptation rate under transient/noisy conditions;
- detection delay for persistent change;
- target tracking error and recovery time after reversal;
- overshoot and boundary contact;
- energy spent by each ledger and cumulative load;
- local viability/fitness, mean and worst-region outcomes;
- retained between-region target diversity;
- deterministic replay and timestep-refinement error.

Acceptance gates:

1. Short transients must not trigger material target drift under the declared operating envelope.
2. Persistent shifts must produce bounded, monotone target movement without overshoot outside limits.
3. Reversal must permit return toward the newly appropriate local target; no permanent lock-in.
4. Neighboring regions with different environments must not homogenize.
5. Energy, state and boundary ledgers must close within declared numerical tolerances.
6. A cost-aware adaptive policy must outperform fixed-target and no-regulation baselines on predeclared scenarios without hiding worst-region collapse behind a mean.
7. All failure paths must be atomic and deterministic.

## Preliminary numerical probe (not a validation certificate)

A standalone exploratory discrete-time simulation used a low-pass persistence memory, a threshold gate, a bounded target-change rate, and independent regions. Across four sinusoidal-noise amplitudes (0, 0.05, 0.15, 0.30) and six environmental pulse durations (1, 3, 5, 10, 20, 40 time units), short pulses of 1 and 3 units produced no target movement at the tested settings; longer exposures produced progressively greater target movement. This confirms the candidate mechanism is worth a more complete sweep, but does not validate energetic accounting, all parameter combinations, coupled dynamics, or biological equivalence. The exact parameter matrix and implementation-level tests remain required before coding.

## Prototype-level deterministic regression matrix

The executable prototype uses a conservative test configuration with activation threshold 0.5, current-residual release threshold 0.05, and a 5-unit persistence time constant. Additional parameterized tests vary the time constant over 5, 8 and 10 units.

- **Transient rejection:** positive pulses of 1 and 3 time units must not move the defended target for the tested slow-persistence settings.
- **Stationary periodic noise:** a local desired-target oscillation of amplitude 0.3 and period 20 time units must not activate adaptation or create target drift.
- **Persistent demand:** a sustained shift must activate adaptation and move the target monotonically, bounded by the current local desired target, actuator rate, reserve and physical interval.
- **Reversal:** a reversed local demand must allow the target to move back; stale persistence memory must not push the target past the current cue.
- **Numerical refinement:** 20 time units simulated with steps 0.1 and 0.05 must produce target values within 1e-3 in the selected deterministic case.
- **Atomicity:** a numeric overflow in a later region must leave all original regions unchanged.

These are deterministic regression tests for the current parameter envelope, not a broad statistical validation or proof of superiority.

A separate deterministic equation-level sweep covered 81 combinations: adaptation gain {0.25, 0.5, 1.0}, maximum target-change rate {0.05, 0.1, 0.2}, movement cost {0.1, 0.25, 0.5}, and adaptation reserve {0.05, 0.25, 1.0}. All combinations respected target bounds, per-step rate limits, nonnegative reserve and the reserve-spend ledger. 45/81 reached at least 0.9 target units within 40 time units; the remaining cases were budget-limited, not numerical failures. This is a synthetic parameter probe, not a quality or biological-performance claim.

A time-step refinement probe over 20 time units produced final targets 0.9600, 0.9500, 0.9500, 0.9525 and 0.95125 for dt = 0.2, 0.1, 0.05, 0.025 and 0.0125 respectively; the coarse-to-fine spread is approximately 0.01. The executable Rust regression checks the finer interval dt = 0.1, 0.05, 0.025 and 0.0125 and requires a spread below 0.003 in this selected case. Periodic-noise tests cover amplitudes 0.05, 0.15 and 0.30 with periods 2, 5, 20 and 50; a deterministic bounded-noise test covers four fixed seeds and the same three amplitudes over 5000 steps per case. Neither matrix activated adaptation or produced target drift for the chosen tau=5 / theta_on=0.5 configuration. The Rust regression suite also checks timestep refinement at dt = 0.2, 0.1, 0.05, 0.025 and 0.0125.
 Wider sweeps must vary noise spectra, thresholds, tau/dt ratios, costs, reserve, adaptation gain, region count and environmental regime schedules, and report false-adaptation rate, delay, overshoot, recovery, worst-region viability, diversity and energy/load ledgers.

## Architecture boundary

- 0.5 remains an independent BA Core layer.
- No coupling to signal ecology, phenotype, NeuralDNA, NeuralStem, K.BA or NeuralMap in this stage.
- Later integration must occur through explicit contracts after isolated validation.
- No Neuralink SDK, firmware, proprietary protocol or third-party confidential technology is included. Any future BCI bridge must be optional, independently permissioned, use officially documented and authorized interfaces, and undergo separate safety, privacy and regulatory review. A project license cannot grant rights to Neuralink or another vendor's technology.

## Ownership

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

Original project-specific designs, equations, software and documentation are reserved to K410Sh4. Third-party research is cited for attribution and remains governed by its own terms. No rights over natural biological processes, published scientific facts, or third-party products are claimed.
