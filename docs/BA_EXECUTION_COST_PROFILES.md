# BA Core — Execution Cost Profiles

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Purpose

The execution-cost profile catalogue stores measured evidence about the cost of specific BA Core workload paths on a specific host and source revision.

It is deliberately separate from `hardware_telemetry`:

- hardware telemetry represents observations of the current environment (for example current utilization, temperature or memory occupancy);
- execution-cost profiles represent historical experiments that measured a known workload under recorded conditions.

A live CPU utilization reading must not be treated as a workload throughput result. Likewise, a historical benchmark result must not be treated as the current CPU state.

The initial implementation is read-only. It does not schedule work, choose CPU/GPU placement, predict unknown workloads, change hardware, or actuate operating-system controls.

## Schema v2

The Rust implementation is `ba_core/src/execution_cost.rs`, exported as `ba_core::execution_cost`.

Host-fingerprint validation also requires complete RAPL domain identity. The current v2 contract accepts one package domain and one nested core domain with the same non-zero counter range; the nested-core relationship must be explicitly verified. The profile's recorded counter range must equal both host-fingerprint ranges.

An `ExecutionCostProfile` contains:

1. **Workload identity:** mechanism and profile, topology shape, region/edge counts, iteration count and state-retention contract.
2. **Host fingerprint:** CPU model and core/thread counts, detected RAM capacity, OS/kernel/architecture, Rust/Cargo versions, target triple and CPU power-policy observations, plus RAPL provider, package/core domain names, each domain's counter range and the verified nested-domain relationship.
3. **Code provenance:** full 40-character source commit, benchmark example path, release build profile and recording date.
4. **Measurement contract:** paired idle/active RAPL brackets, package/core counter domains, maximum counter range and baseline-subtraction method.
5. **Raw evidence:** every pair's idle and active elapsed nanoseconds plus package and nested-core energy deltas in microjoules.

Energy counter deltas are stored as integer microjoules rather than rounded joule values. The source shell script already handled RAPL counter wrap before producing these deltas.

Profile validation enforces two raw-counter invariants for every idle and active bracket:

- Each package and nested-core energy delta must be strictly smaller than the recorded `rapl_max_energy_range_uj` counter range.
- The nested-core delta must not exceed the package delta from the same bracket.

These checks reject impossible or wrap-ambiguous records before aggregation. They validate the stored numeric relationships; they do not independently authenticate the physical sensor or prove that an external collector handled multiple counter wraps correctly.

## Baseline-adjusted energy calculation

For every pair independently:

`idle_power_W = idle_package_energy_J / idle_bracket_seconds`

`incremental_package_energy_J = active_package_energy_J - (idle_power_W × active_bracket_seconds)`

The same calculation is maintained separately for the nested core domain. It is never added to package energy.

The summary is derived from raw pairs at query time:

- arithmetic mean of pair-specific incremental energy;
- sample standard deviation (`n - 1`);
- descriptive coefficient of variation;
- minimum and maximum pair estimate;
- mean pair-specific incremental power;
- normalized incremental millijoules per benchmark iteration;
- raw active-energy mean and idle-power mean for context.

A negative or zero baseline-adjusted pair is rejected as a usable execution-cost profile rather than silently converted into zero or omitted. Raw experimental logs remain the source of truth for a later review.

## Exact-match policy

`CostProfileCatalog::find_exact` requires equality for:

- complete host fingerprint, including RAPL provider/domain names, counter ranges and nested-domain relationship;
- complete workload specification;
- measured source revision.

It performs no nearest-neighbour lookup, size interpolation, cross-host extrapolation or implicit transfer of an estimate from one mechanism to another. An unknown workload returns `None`.

The catalogue is evidence, not a scheduler policy. A future decision layer must explicitly account for profile freshness, variance, task size, memory demand, transfer/synchronization time, quality, reliability, queueing and thermal state before it can recommend placement.

## Initial target-host reference matrix

`target_host_reference_matrix()` embeds the five recorded profiles for the Intel Core i5-12400F test host. It retains 27 matched pairs:

| Workload profile | Pairs | Regions | Iterations |
|---|---:|---:|---:|
| `world.transport_signals` | 5 | 4,096 | 4,000 |
| `signal_ecology.step` | 5 | 4,096 | 4,000 |
| `homeostasis.step` | 5 | 4,096 | 4,000 |
| `allostasis.step/subthreshold` | 5 | 4,096 | 4,000 |
| `allostasis.step/adaptive-cycle` | 7 | 4,096 | 4,000 |

The embedded values are the original integer RAPL deltas and measured interval durations. The summary in `BA_CORE_COMPUTATIONAL_COST_AUDIT.md` is independently reproduced by tests against these raw pairs.

This first version embeds a reviewed reference catalogue in Rust. It does not yet implement a disk serializer, CSV/JSON importer, automatic recalibration or long-term profile database. Those should be added only after the schema and provenance requirements have stabilized.

## Evidence limitations

The values are target-host, whole-CPU-package estimates. Each RAPL active bracket includes process start/exit, counter reads and shell orchestration. Dividing by 4,000 gives a useful normalization, not a hardware energy counter for an individual Rust function call.

The nested core energy domain overlaps the package domain and must never be summed with it.

The two allostasis profiles are distinct stimuli/state trajectories. Their measured difference does not isolate the causal energy cost of adaptation.

No GPU workload, PCIe transfer, DRAM-only energy, wall-socket energy, per-mechanism peak RSS, full BA runtime energy or cross-host calibration is included. The catalogue must not be used to claim any of those quantities.

The next evidence increments are:
1. measure per-mechanism RSS/peak allocation with the same explicit workload identity;
2. benchmark a real GPU workload with synchronized host-device transfer and synchronization measurements;
3. add storage and memory-bandwidth workload profiles when those operations exist;
4. compare predictions with subsequent observed runs in shadow mode before any adaptive placement is enabled.

## Ownership and third-party boundaries

Copyright applies to the original project-specific schema, code, measurement organization and documentation authored for this repository. Hardware counters, Rust, Linux, drivers, toolchains and third-party components remain under their respective licenses and terms.

**Copyright (C) 2026 K410Sh4**
