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

## Benchmark output provenance — CSV schema v2

The `energy_benchmark` example emits one CSV header and one result row. Schema v2 adds the compiled source revision and the exact workload shape needed to distinguish the five benchmark paths.

Run a release build from a clean BA Core source tree:

```sh
cargo run --release --manifest-path ba_core/Cargo.toml --example energy_benchmark -- \
  --mechanism signal_ecology.step --regions 4096 --iterations 4000
```

The output columns are:

| Field | Meaning |
|---|---|
| `record_schema_version` | Output schema version; currently `2` |
| `mechanism` | Exact mechanism identifier accepted by the benchmark |
| `allostasis_profile` | `subthreshold`, `adaptive-cycle`, or `n/a` |
| `topology` | `sparse_line` for transport/ecology; `independent_regions` for homeostasis/allostasis |
| `regions` / `edges` | Fixture size; sparse-line paths use `edges = regions - 1`, independent paths use zero |
| `iterations` | Number of state-update iterations |
| `stateful_iterations` | Always `true`; each step advances persistent state |
| `resets_fixture_each_iteration` | Always `false`; the fixture is not rebuilt per step |
| `elapsed_ns` / `mean_ns_per_step` | Internal timed-loop duration and normalized mean |
| `source_revision` | Full compiled Git SHA from `compiled_source_revision()`, or `unknown` when build provenance is unavailable |

A result with `source_revision=unknown` must not be entered into a revision-exact profile. Rebuild from a clean source tree with Git metadata available and confirm the emitted SHA before collecting external measurements.

The CSV row is benchmark metadata and an internal timing result; it is **not** an RAPL sample and does not contain the host fingerprint, raw counter deltas, idle/active pair data, temperature, load or memory high-water mark. Those remain separate observations and must be recorded with the same run identity. The existing five historical profiles are unchanged and continue to refer to their original measured source revision.

## Paired RAPL collection tool

The read-only collector is `scripts/ba_core_rapl_capture.py`. It runs the five `energy_benchmark` workloads at 4,096 regions and 4,000 stateful iterations, with five matched idle/active pairs per workload by default. Workload order rotates across rounds to reduce fixed-order bias.

For each idle and active bracket it records:

- monotonic elapsed nanoseconds covering the counter reads and idle wait or benchmark process;
- package and nested-core counter values before and after the bracket;
- wrap-corrected integer microjoule deltas and each domain's maximum counter range;
- exact benchmark CSV identity, including compiled source SHA and workload shape;
- paired baseline-adjusted package and nested-core energy, kept separate;
- an explicit eligibility flag rather than silently dropping invalid pairs.

The collector creates a raw CSV and a companion JSON metadata/summary file. It captures host identity, memory availability, CPU governor/EPP, RAPL domain names/ranges and optional `sensors` snapshots before and after the series. It refuses to run on a dirty Git tree, refuses to overwrite existing output, and aborts when the compiled benchmark revision or workload identity does not match the requested experiment.

The counter reader uses elevated privileges only for read-only access to RAPL sysfs files. The benchmark executable runs as the normal user. No sysfs writes, clock/governor changes, CPU affinity changes, driver/firmware changes or GPU actuation are performed.

The current collector intentionally requires one Intel RAPL package domain and one nested `core` domain with the same counter range, matching the v1 profile representation. It fails closed on other layouts; it does not infer missing sensors or encode unavailable readings as zero.

## Follow-up paired RAPL series — collector v1 — 2026-11-21

A second, independent 25-pair series was collected with `scripts/ba_core_rapl_capture.py` on the same physical i5-12400F host. Its exact measured repository revision is `037ebee2219810bfab555890d3dfa615fbfdfd53`; this is distinct from the original 27-pair reference matrix above, which remains unchanged and retains its own source revision.

### Run contract and host

- Five workloads, five paired idle/active samples per workload (25 pairs total).
- 4,096 regions, 4,000 stateful iterations, fixture not reset between iterations.
- Release benchmark; 5-second target idle bracket.
- Intel RAPL `package-0` and nested `core` domains; both report `max_energy_range_uj = 262143328850`.
- Host: Intel Core i5-12400F, 6 physical cores / 12 logical threads, Arch Linux, kernel `7.3.4-arch1-2`, x86_64, Rust/Cargo 1.100.0, `intel_pstate` active, `powersave` governor and `balance_performance` EPP.
- Captured `MemTotal`: 16,580,853,760 bytes. RAM layout was not captured.

### Audited package results

The table reports the mean of five pair-specific baseline-adjusted whole-package estimates. SD is sample standard deviation (`n - 1`); CV is descriptive, not a confidence interval. The normalized mJ/step value is the mean run estimate divided by 4,000 iterations. Benchmark time is the mean internal `energy_benchmark` timing, not the full RAPL bracket.

| Workload | Pairs | Mean package energy (J/run) | SD (J) | CV | Mean package energy (mJ/step) | Mean benchmark time (µs/step) |
|---|---:|---:|---:|---:|---:|---:|
| `world.transport_signals` | 5 | 60.075984 | 1.339609 | 2.230% | 15.018996 | 1,246.343 |
| `signal_ecology.step` | 5 | 49.594928 | 0.612474 | 1.235% | 12.398732 | 1,054.211 |
| `homeostasis.step` | 5 | 46.483990 | 0.650099 | 1.399% | 11.620997 | 908.983 |
| `allostasis.step/subthreshold` | 5 | 39.527119 | 0.964433 | 2.440% | 9.881780 | 764.692 |
| `allostasis.step/adaptive-cycle` | 5 | 41.545107 | 0.724352 | 1.744% | 10.386277 | 798.105 |

The mean pair-specific incremental package power was 11.936 W, 11.628 W, 12.618 W, 12.718 W and 12.818 W respectively. Each active bracket exceeded the internal benchmark timer by approximately 47–52 ms on average; process start/exit, counter reads and wrapper/orchestration costs remain inside the RAPL measurement boundary.

The nested-core estimates are recorded separately:

| Workload | Mean nested-core estimate (J/run) | SD (J) | CV |
|---|---:|---:|---:|
| `world.transport_signals` | 60.105424 | 1.332042 | 2.216% |
| `signal_ecology.step` | 49.633548 | 0.611394 | 1.232% |
| `homeostasis.step` | 46.523223 | 0.651789 | 1.401% |
| `allostasis.step/subthreshold` | 39.566380 | 0.941992 | 2.381% |
| `allostasis.step/adaptive-cycle` | 41.578374 | 0.727273 | 1.749% |

### Integrity audit and interpretation

All 25 CSV rows were independently checked against the companion JSON and the raw counter readings:

- Exactly 25 rows, with pair indices 1–5 present once for each of the five workloads.
- Every row carries the exact measured source revision and workload contract (4,096 regions, 4,000 stateful iterations, no fixture reset).
- Every start/end counter value is inside the declared range, and every stored delta equals the corresponding wrap-corrected `(end - start) mod max_range` calculation.
- In all 50 idle/active domain comparisons, raw nested-core energy delta is less than or equal to the package delta.
- All 25 baseline-adjusted package and nested-core estimates are positive; all 25 collector eligibility flags are `true`.
- Independently recomputed means, sample deviations and CVs match the companion JSON.

In 24 of 25 pairs, the *baseline-adjusted incremental* nested-core estimate is slightly higher than the corresponding package estimate. This is not a raw-counter hierarchy violation: the raw package/core deltas satisfy the containment invariant in every idle and active bracket. The two incremental estimates subtract separate idle-power baselines for their respective domains; that operation does not mathematically preserve the raw subset ordering. The mean nested-core-minus-package difference is 0.035964 J per bracket (range -0.001912 to 0.083221 J). Do not interpret this small residual as evidence that absolute core energy exceeds package energy, and never add the two values. Sequential sysfs reads and host-state variation also remain measurement limitations.

### Catalogue and provenance boundary

This series is recorded as follow-up evidence; it does not replace or silently append to the original `target_host_reference_matrix()`. The existing Rust profiles use source revision `1c5d0a7e341182674413c0e55e5273fb4ef04f95` and a legacy host fingerprint. The new capture reports 16,580,853,760 RAM bytes and a differently formatted CPU model string, while the existing Rust host constant uses 15 GiB and an abbreviated CPU model. A canonical host-fingerprint contract was subsequently introduced in the Rust catalogue. This collector-v1 series predates the RAPL-aware canonical host fingerprint v2: the old CSV/JSON artifacts are not committed here, so their canonical fingerprint cannot be independently upgraded or checked against the v2 fields. Treat this series as historical raw experimental evidence only; do not import it into the current exact-match catalogue.

The measured SHA above remains the provenance of this experiment. `ba_core/build.rs` currently embeds the full repository `HEAD` while checking cleanliness of the BA Core source paths. Consequently, later repository commits (including documentation-only commits) receive a different compiled revision. These measurements must not be treated as an exact match for a later HEAD. A future provenance improvement should distinguish the full repository commit from a stable hash of the benchmark-relevant BA Core source/artifact, without weakening exact workload or host matching.

The collector PR does not yet add a CSV/JSON importer or insert these samples into the static Rust catalogue. That integration remains a separate, reviewed step. The original raw CSV and companion JSON remain external run artifacts and are not committed to this public repository; their audited summary is reproduced above.
## Compatibility with the current exact-match catalogue

Collector v1 emits canonical host fingerprint schema 1. The Rust catalogue now requires the RAPL-aware host fingerprint schema 2, including provider, package/core domain names, both counter ranges and the nested-domain relationship. Collector v1 does preserve raw RAPL domain metadata separately, but its canonical fingerprint does not contain those fields. Consequently, a v1 capture is not an exact-match host identity under the current catalogue, even when its pair-level `profile_eligible` flag is true. That flag describes the local measurement checks only; it is not authorization to import the record. No CSV/JSON importer exists. PR #51 upgrades the collector to schema 2 and fails closed when the fingerprint is incomplete.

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
