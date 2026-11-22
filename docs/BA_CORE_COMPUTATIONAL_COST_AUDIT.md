# BA Core — Computational Cost Audit and Scaling Benchmarks

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

## Status and scope

This document records a source-level complexity audit and a dependency-free benchmark harness for the BA Core modules present in the performance-audit branch. Complexity statements are derived from the inspected implementation. Nanosecond measurements are intentionally not published until the harness is run on identified target machines.

The benchmark is not a claim of biological equivalence, general adaptive superiority, or physical-hardware control. It measures the cost of the current software implementation.

## Findings: repeated identity searches

Earlier implementations resolved region identifiers by scanning a vector from the beginning. Those lookups were called from loops that already traversed connections or regions.

| Path | Previous source-level cost | Revised source-level cost |
|---|---:|---:|
| `World::validate` / `World::transport_signals` | `O(N log N + U log U + E*N + E log E)` | `O(N log N + U log U + E log N + E log E)` |
| `SignalEcology::validate` / `step` | `O(N log N + E*N + E log E)` | `O(N log N + E log N + E log E)` |
| `HomeostasisSystem::step` | `O(R*D + R log R + D log D)` | `O((R+D) log(R+D))` |
| `AllostasisSystem::step` | `O(R*D + R log R + D log D)` | `O((R+D) log(R+D))` |
| `simulate_placements` duplicate-device validation | `O(D^2)` | `O(D log D)` |

Where:

- `N`: number of spatial regions;
- `E`: number of spatial connections;
- `U`: number of computational units validated inside regions;
- `R`: number of regulated regions;
- `D`: number of supplied disturbance/target updates or candidate devices.

The revised paths build deterministic `BTreeMap`/`BTreeSet` indexes once per operation. This avoids depending on vector ordering and retains deterministic key ordering. The graph update remains edge-based; the implementation does not materialize a dense `N x N` matrix.

These are asymptotic bounds, not latency guarantees. `O((N+E) log N)` can be preferable to `O(N*E)` on sparse graphs, but constant factors, allocation, cache locality and validation policy must still be measured. The revised implementation deliberately uses ordered maps/sets rather than introducing a hash-table dependency or relying on iteration order.

## Other operation costs

| Mechanism | Expected algorithmic cost | Notes |
|---|---:|---|
| One local phenotype update | `O(U)` after validation | Work is proportional to the number of units |
| Signal receptor Hill response | `O(1)` per receptor evaluation | Uses scalar logarithm/exponential operations |
| Local homeostatic controller | `O(1)` per region | System-level validation and keyed update lookup add aggregate cost |
| Local allostatic controller | `O(1)` per region | System-level update indexing adds aggregate cost |
| Body topology fact aggregation | `O((V+F) log(V+F))` for ordered maps/sets | `V` nodes and `F` fact/edge claims; cycle reporting can add work proportional to back-edge count and active path length |
| ACCA scoring | `O(K*d)` for `K` candidates and `d` score features | Execution of the selected candidate is separate and can dominate |
| RRF ranking | `O(L + U_r log U_r)` | `L` ranking entries and `U_r` unique documents |

The ACCA/RRF expressions are architectural estimates, not measured by this BA Core harness. ACCA, RRF and model inference live outside the four benchmarked BA Core state-update functions and must not be combined into a single claimed BA Core benchmark.

## Benchmark protocol

Run from the repository root:

```sh
cargo run --release --manifest-path ba_core/Cargo.toml --example scaling_benchmark
```

The example emits CSV rows for 64, 256, 1,024 and 4,096 regions. It times:

1. `World::transport_signals` — validation plus conservative spatial transport;
2. `SignalEcology::step` — validation, transport, local source/sink kinetics and mass accounting;
3. `HomeostasisSystem::step` — validation, preflight on cloned state, and committed local regulation;
4. `AllostasisSystem::step` — validation, preflight on cloned candidate state, and committed target adaptation.

Fixture creation and cloning happen outside each timed interval. The line topology is sparse (`E=N-1`); region IDs are deliberately non-contiguous; homeostatic/allostatic updates are supplied in reverse ID order to catch accidental dependence on vector order. The output reports median and p95 over repeated samples.

### Reporting requirements

Any published benchmark result must record:

- exact commit SHA and whether the working tree was clean;
- CPU model, core/thread count, RAM configuration and OS/kernel;
- Rust compiler version, target triple, build profile and command;
- power profile, background load and thermal condition;
- region count, edge count, unit count, and number of update records;
- median, p95 and sample count; repeat the run at least three times.

Do not compare measurements from different machines as though they were equivalent. Do not turn a noisy timing measurement into a CI pass/fail threshold without a stable target runner and a statistically justified tolerance.

## Adaptive hardware implications

The current changes only optimize in-memory data access. They do not change CPU affinity, GPU selection, memory placement, clocks, power states, kernel settings, drivers, firmware or hardware. They do not write to sysfs/procfs or perform active device control.

The intended progression remains:

1. observe hardware and workload state through read-only, provenance-preserving interfaces;
2. benchmark candidate execution paths under explicit budgets;
3. compare queueing, transfer, execution, synchronization, energy and reliability;
4. recommend or simulate placement before any actuator exists;
5. only later consider tightly permissioned actions with rollback and independent verification.

A stronger GPU does not automatically imply GPU placement. Transfer time, synchronization, memory capacity, precision/quality, queue delay, thermal throttling and CPU-side preparation can reverse the apparent advantage. The existing asymmetric body simulation keeps these costs separate for that reason.

## Ownership and third-party boundaries

Copyright applies only to original project-specific code, benchmark design, reports and documentation authored for this repository. Rust, operating systems, hardware interfaces, scientific publications, device drivers, vendor SDKs, external models and third-party tools remain under their respective licenses and terms. No ownership claim is made over those works.

**Copyright © 2026 K410Sh4. All rights reserved.**


## Measurement boundaries

The current scaling example measures native Rust BA Core calculations executed by the host CPU. It does **not** dispatch kernels to a GPU, measure model inference, measure RAM high-water usage or energy, or benchmark PCIe/interconnect transfer. Running it on a machine that happens to contain a GPU does not turn it into a GPU benchmark.

Likewise, `SyntheticDevice` in `body_simulation.rs` represents supplied synthetic device characteristics; it is a placement simulation, not a live throughput measurement or a hardware scheduler. The read-only telemetry contracts provide observations, but those observations do not yet establish per-workload CPU/GPU execution rates.

For the first target-hardware pass, capture the benchmark output together with host CPU model, memory configuration, OS/kernel, Rust toolchain, temperature/power state and system load. RAM peak and energy must be collected by a separate, documented instrument/provider with units, sampling rate and provenance. A genuine GPU-placement benchmark additionally needs an explicit GPU workload, memory-transfer and synchronization measurements; it must not infer acceleration from nominal GPU specifications.


## First target-host measurement — 2026-11-21

This section records the first three repeated runs supplied from the target host. The code under test was the exact benchmark revision `23b0bc4b8c8785341b15d7bb03def1a7fcfbbfa7`; this is the measured code revision, not the documentation commit that adds this record.

### Host and execution metadata

| Field | Observed value |
|---|---|
| CPU | 12th Gen Intel Core i5-12400F |
| Physical cores / logical threads | 6 / 12 |
| RAM | 15 GiB detected; 11 GiB available at the system snapshot |
| Memory module layout / speed | Not captured |
| OS / kernel | Arch Linux, `7.3.4-arch1-2`, x86_64 |
| Rust | `rustc 1.100.0 (0ef1bc386 2026-11-09)` |
| Cargo | `cargo 1.100.0 (3acc79c0c 2026-11-05)` |
| Target | `x86_64-unknown-linux-gnu` |
| Build | `--release` |
| CPU frequency governor | `powersave` |
| Runs | 3 independent invocations |
| Samples per mechanism, per invocation | 100 at 64/256 regions; 50 at 1,024; 20 at 4,096 |
| Benchmark command | `cargo run --release --manifest-path ba_core/Cargo.toml --example scaling_benchmark` |

The tracked source tree was at the recorded commit. The local `git status --short` showed only untracked `ba_core/Cargo.lock` and `ba_core/target/` generated during the local build; neither was part of the measured source revision. The CPU governor was observed as `powersave`. Temperature, sustained clock frequency, thermal state, background load, memory module configuration, peak RAM per mechanism and energy were not captured. The governor value is a recorded operating condition; it does not by itself prove that the CPU was thermally throttled or held at a fixed low frequency.

### Aggregated results

The median column is the arithmetic mean of the three per-run medians. The p95 column is the arithmetic mean of the three per-run p95 values; it is not a percentile recomputed over a pooled sample. All values are nanoseconds.

| Mechanism | Regions | Mean of run medians (ns) | Range of run medians (ns) | Mean of run p95 values (ns) |
|---|---:|---:|---:|---:|
| `world.transport_signals` | 64 | 5,312 | 5,281–5,361 | 10,697 |
| `signal_ecology.step` | 64 | 5,163 | 5,124–5,194 | 5,259 |
| `homeostasis.step` | 64 | 7,163 | 5,079–11,299 | 11,818 |
| `allostasis.step` | 64 | 8,749 | 5,619–14,987 | 13,667 |
| `world.transport_signals` | 256 | 46,672 | 39,334–60,894 | 58,156 |
| `signal_ecology.step` | 256 | 30,654 | 30,365–31,015 | 38,229 |
| `homeostasis.step` | 256 | 27,505 | 27,355–27,686 | 32,035 |
| `allostasis.step` | 256 | 26,849 | 26,642–27,131 | 29,461 |
| `world.transport_signals` | 1,024 | 285,642 | 284,366–287,301 | 292,539 |
| `signal_ecology.step` | 1,024 | 246,066 | 245,060–246,622 | 253,930 |
| `homeostasis.step` | 1,024 | 214,213 | 213,800–214,982 | 250,135 |
| `allostasis.step` | 1,024 | 216,457 | 216,056–216,695 | 224,646 |
| `world.transport_signals` | 4,096 | 1,300,915 | 1,296,936–1,308,402 | 1,333,009 |
| `signal_ecology.step` | 4,096 | 1,125,640 | 1,119,991–1,130,365 | 1,154,693 |
| `homeostasis.step` | 4,096 | 941,461 | 938,539–946,324 | 963,887 |
| `allostasis.step` | 4,096 | 947,150 | 942,386–949,950 | 968,844 |

### Interpretation and limitations

- At 4,096 regions, the mean run medians were approximately 0.941–1.301 ms per operation. These are host-specific measurements of the four isolated operations, not full BA runtime latency.
- Increasing the input from 1,024 to 4,096 regions (4x) increased the mean run medians by approximately 4.55x for world transport, 4.57x for signal ecology, 4.39x for homeostasis and 4.38x for allostasis. This is consistent with the indexed, ordered-container implementation's expected near-linearithmic scaling over this tested interval; four points and a single topology do not establish asymptotic behavior.
- The 4,096-region median ranges were narrow across the three invocations (about 0.8–0.9% of the corresponding mean). The 1,024-region medians were similarly stable.
- Some smaller cases show substantial first-run dispersion: homeostasis and allostasis at 64 regions, and world transport at 256 regions. The 1,024-region homeostasis p95 also has one notably higher run. The available data do not identify the cause; scheduler activity, frequency policy, thermal state or other host effects remain hypotheses, not findings.
- Do not use the arithmetic mean of per-run p95 values as a pooled p95, and do not treat 20 samples at 4,096 regions as a high-confidence tail-latency estimate.

The three raw median/p95 triplets (run 1 / run 2 / run 3), in nanoseconds, are preserved below for auditability:

```csv
mechanism,regions,median_ns_r1_r2_r3,p95_ns_r1_r2_r3
world.transport_signals,64,"5281;5293;5361","21284;5393;5415"
signal_ecology.step,64,"5171;5194;5124","5274;5300;5202"
homeostasis.step,64,"11299;5112;5079","25085;5211;5157"
allostasis.step,64,"14987;5640;5619","29554;5737;5711"
world.transport_signals,256,"60894;39334;39787","81328;47808;45333"
signal_ecology.step,256,"30365;31015;30582","39205;37954;37528"
homeostasis.step,256,"27686;27475;27355","32322;31738;32045"
allostasis.step,256,"26642;26774;27131","29911;28689;29782"
world.transport_signals,1024,"285258;284366;287301","290554;292239;294823"
signal_ecology.step,1024,"245060;246515;246622","253254;252720;255816"
homeostasis.step,1024,"214982;213800;213856","308400;218577;223427"
allostasis.step,1024,"216695;216056;216619","227730;221443;224765"
world.transport_signals,4096,"1297406;1308402;1296936","1326713;1343999;1328316"
signal_ecology.step,4096,"1119991;1130365;1126564","1147609;1169784;1146687"
homeostasis.step,4096,"938539;939521;946324","950121;971441;970099"
allostasis.step,4096,"942386;949115;949950","961196;962178;983159"
```

This record is a first target-host baseline, not a general performance guarantee. A stronger follow-up should capture thermal state, sustained frequency and background load, repeat with a controlled power profile, then profile memory and energy independently. GPU evaluation still requires a distinct real GPU workload with transfer and synchronization costs.



### Host power-policy, thermal and GPU inventory snapshot — 2026-11-21

A read-only diagnostic inspection followed the three CPU benchmark invocations. Values in this section are point-in-time observations, not synchronized samples collected during each timed operation. No CPU or GPU control setting was changed.

### CPU policy

| Field | Observed value |
|---|---|
| CPU | Intel Core i5-12400F, 6 cores / 12 logical threads |
| Scaling driver / mode | `intel_pstate` / `active` |
| Governor | `powersave` on all 12 logical-CPU policies |
| EPP | `balance_performance` on all 12 policies |
| Available EPP choices | `default`, `performance`, `balance_performance`, `balance_power`, `power` |
| Available scaling algorithms | `performance`, `powersave` |
| Minimum / maximum policy frequency | 800 MHz / 4,400 MHz |
| Reported base frequency | 2,500 MHz |
| `intel_pstate/min_perf_pct` / `max_perf_pct` | 19 / 100 |
| `intel_pstate/no_turbo` | 0 (turbo is not disabled by this control) |
| `intel_pstate/hwp_dynamic_boost` | 0 |
| Point-in-time `scaling_cur_freq` snapshots | Approximately 798 MHz to 1,546 MHz across the 12 policies; a separate read showed 800 MHz |

The frequency readings were collected after the benchmark, not sampled during it. They must not be presented as the operating frequency during the measured operations. In active mode, `intel_pstate`'s `powersave` algorithm is not equivalent to the generic cpufreq `powersave` governor; with HWP, the EPP hint also influences hardware-managed performance selection. The recorded values therefore describe a policy and point-in-time state, not a fixed-frequency cap. See the Linux kernel's [intel_pstate documentation](https://docs.kernel.org/admin-guide/pm/intel_pstate.html) and [CPUFreq documentation](https://docs.kernel.org/admin-guide/pm/cpufreq.html).

### Load, temperature and GPU inventory

| Field | Observed value |
|---|---|
| Load average (1 / 5 / 15 min) | 1.21 / 1.31 / 1.05 |
| CPU package temperature | 51 °C |
| CPU core temperatures | 45–49 °C |
| RAM detected / available at earlier system snapshot | 15 GiB / 11 GiB |
| GPU | AMD Radeon RX 5700 XT reference subsystem, Navi 10 |
| GPU kernel driver | `amdgpu` |
| GPU edge / junction / memory temperature | 54 °C / 55 °C / 62 °C |
| GPU sensor PPT reading | 46 W (reported cap: 180 W) |
| GPU fan | 2,086 RPM (reported range: 0–3,500 RPM) |
| GPU graphics / memory clock snapshot | 14 MHz / 875 MHz |

Temperatures were below the reported high/critical sensor thresholds at the snapshot, but a single observation after the run does not establish peak temperature, thermal headroom during sustained load or absence of transient throttling. The GPU PPT value is retained as a driver sensor reading; it is not an energy total. None of these GPU observations demonstrates participation in the CPU-only BA Core benchmark.

### Measurement consequences

- The scaling benchmark remains a CPU-only workload. The Radeon RX 5700 XT was identified but was not exercised by this benchmark.
- No CPU governor, EPP, turbo limit, frequency range, GPU clock, fan curve or power cap was changed during this inspection.
- A controlled policy comparison must preserve and restore existing settings and apply one variable consistently across all 12 CPU policies.
- CPU package energy should be read from an available Intel RAPL energy counter, if exposed by this kernel/platform. GPU telemetry must be discovered separately through AMDGPU hwmon; a power reading alone is not an energy total.
- RAM high-water usage remains unmeasured. A separate process-level peak-RSS measurement is required, and its scope must be distinguished from per-mechanism memory attribution.

This inventory adds context to the first target-host timing baseline. It does not change the benchmark results or establish GPU acceleration, CPU energy per operation, system energy per operation or full-runtime resource requirements.


## RAPL and GPU power-sensor access discovery — 2026-11-21

A read-only inspection of power telemetry paths established that CPU energy counters exist but require privileged reads, while the AMDGPU driver exposes average power. The GNU `time` utility is not currently installed.

### Intel RAPL counter access

| Domain | Name | `energy_uj` | `max_energy_range_uj` | Access observed |
|---|---|---|---:|---|
| `/sys/class/powercap/intel-rapl:0` | `package-0` | Present | 262,143,328,850 µJ | Root-only (`0400`) |
| `/sys/class/powercap/intel-rapl:0:0` | `core` | Present | 262,143,328,850 µJ | Root-only (`0400`) |

The attributes were confirmed to exist; the unprivileged shell could not read them. This is a permissions boundary, not evidence that RAPL energy measurement is unsupported. The next measurement may use `sudo cat` for read-only snapshots. Do not change sysfs permissions or write to the counter.

`energy_uj` is a cumulative energy counter in microjoules, and `max_energy_range_uj` describes its counter range. A measurement must capture start/end values and account for one counter wrap if the end value is lower than the start. The package domain represents the package total; its `core` subdomain is nested and must not be added to the package value as if it were an independent component, or energy would be double-counted. Intel RAPL reports energy counters rather than instantaneous power through this interface.

### AMDGPU average-power samples

The RX 5700 XT `amdgpu` hwmon exposed `power1_average`. Ten samples, approximately one second apart, were observed:

`46, 46, 46, 46, 46, 46, 47, 47, 47, 46 W`

The observed range was 46–47 W during this short diagnostic interval. The kernel interface reports `power1_average` in microwatts. This is a sensor-reported average power value, not a cumulative energy counter. These samples were not taken during the BA Core benchmark and therefore do not represent BA-attributable GPU power or energy.

### Process peak-RSS tooling

The GNU `time` executable at `/usr/bin/time` was not found, and the Arch package query reported the `time` package as not installed. Peak resident-memory measurement remains pending. After installing that package, `/usr/bin/time -v` can report the maximum resident set size of the complete benchmark process; this process-level value is not a per-mechanism allocation profile.

### Next measurement protocol and limits

- Read RAPL start/end counters with privilege only for the reads; keep benchmark execution unprivileged.
- Measure package energy and the core subdomain separately. Never sum a parent package counter and its nested core counter.
- Run repeated benchmark invocations long enough to obtain a measurable energy delta, and capture elapsed wall time and system load. The RAPL package delta includes all package activity during the interval, not only BA instructions.
- Handle the energy counter range and report units explicitly. Do not infer joules directly from the current counter value.
- Record AMDGPU average-power samples with timestamps during a GPU workload before attempting a GPU energy estimate. The current CPU-only benchmark does not exercise the Radeon.
- Measure process peak RSS separately with GNU time; do not equate peak RSS with aggregate heap allocations or per-component memory use.

No governor, EPP, frequency, fan, GPU clock, power cap, sysfs permission or hardware setting was modified during this discovery.


## Privileged RAPL read and AMDGPU memory inventory — 2026-11-21

A follow-up host inspection confirmed that the RAPL energy attributes are readable through `sudo`; the files are root-readable only, not absent. GNU Time 1.10 was installed from the Arch package repository. No hardware policy or sysfs value was modified.

### Initial cumulative RAPL counter snapshot

| Domain | `energy_uj` | Joule equivalent | `max_energy_range_uj` |
|---|---:|---:|---:|
| `package-0` | 17,890,929,724 µJ | 17,890.929724 J | 262,143,328,850 µJ |
| `core` | 14,468,858,711 µJ | 14,468.858711 J | 262,143,328,850 µJ |

These are cumulative counter snapshots, not energy attributed to the BA benchmark and not a measurement of energy since process start. The `package-0` and nested `core` readings are separate RAPL domains. Do not add them; report package and core deltas separately. A future interval measurement must capture start/end values, account for counter wrap using the exposed maximum range, and divide the energy delta by elapsed time only when calculating average power. The unprivileged access failure was due to `0400` permissions; the counters remain root-readable via `sudo`. No permissions were changed.

### AMDGPU activity and memory snapshot

The following values were returned by the `amdgpu` sysfs device attributes at PCI address `0000:03:00.0`:

| Attribute | Observed value |
|---|---:|
| `gpu_busy_percent` | 3% |
| `mem_busy_percent` | 0% |
| `mem_info_vram_used` | 963,461,120 bytes (about 918.83 MiB) |
| `mem_info_vram_total` | 8,573,157,376 bytes (about 7.984 GiB) |
| `mem_info_gtt_used` | 67,928,064 bytes (about 64.77 MiB) |
| `mem_info_gtt_total` | 8,290,426,880 bytes (about 7.72 GiB) |
| `pcie_bw` | Not exposed at the inspected device path |

The utilization values are point-in-time, device-wide telemetry, not per-process attribution. VRAM/GTT usage also reflects all activity and allocations on the device. The values do not demonstrate that BA used the GPU.

### GNU Time availability

Arch package `time` version 1.10 was installed successfully. `/usr/bin/time --version` reports `time (GNU Time) 1.10`. Its verbose report can capture the maximum resident set size of one benchmark process. That metric is process-level peak RSS, not per-mechanism heap usage or total system memory pressure.

### Measurement status

- RAPL counters are available for privileged start/end snapshots.
- AMDGPU device activity, VRAM and GTT telemetry are available as system-wide snapshots.
- GNU Time 1.10 is installed and a ten-process benchmark batch has produced process-level peak-RSS samples; see the first energy/RSS measurement record below.
- No per-process GPU accounting, PCIe bandwidth measurement, GPU energy counter, or BA GPU workload has been established.
- The next CPU energy experiment must use an unprivileged benchmark process bracketed by privileged RAPL reads, report package and core domains separately, capture elapsed wall time, and state that package energy includes unrelated system activity during the interval.


## First RAPL energy and process RSS measurement — 2026-11-21

The target host completed ten independent invocations of the release scaling benchmark. Each process ran the full four-size/four-mechanism harness and was measured using GNU Time 1.10. Privileged RAPL reads bracketed the entire batch; the benchmark processes themselves ran unprivileged.

### Execution context

| Field | Observed value |
|---|---|
| Host | Intel Core i5-12400F, Arch Linux, x86_64 |
| Benchmark source revision | `23b0bc4b8c8785341b15d7bb03def1a7fcfbbfa7` |
| Executable | `ba_core/target/release/examples/scaling_benchmark` |
| Independent benchmark processes | 10 |
| Process exit status | 0 for all 10 |
| Total RAPL bracket interval | 1.820 s |
| Per-process rounded wall time | 0.17–0.18 s |
| Load average before / after (1, 5, 15 min) | 1.16 / 1.05 / 1.05; 1.16 / 1.05 / 1.05 |
| Output directory on target host | `/home/kaio/ba-measurements/ba-core-20261121-150910` |

The RAPL interval includes process startup/teardown, shell and measurement overhead, benchmark execution, and all other system activity in that period. The 1.820 s interval is not the sum of only the benchmark's internal timed sections.

### RAPL interval deltas

| Domain | Energy delta | Average power over 1.820 s |
|---|---:|---:|
| Package (`package-0`) | 32.170510 J | 17.680 W |
| Core (`core`, nested domain) | 29.585252 J | 16.259 W |

The package domain is the primary whole-package counter. The nested core counter is reported separately and must not be added to package energy. These readings are host/package totals during the bracket, not BA-attributable energy. Other processes and background work contribute. No idle-baseline subtraction was performed, so these values cannot be interpreted as incremental benchmark energy or benchmark-only power.

The counters use microjoules and have a reported maximum range of 262,143,328,850 µJ. The measured deltas are well below that range; the wrap-aware delta calculation used in the collection script is retained for future repeated experiments.

### Per-process maximum resident set size

GNU Time returned the following `Maximum resident set size` values, in the Linux-reported kB unit, for the ten benchmark processes:

`6592, 6640, 6640, 6464, 6636, 6484, 6612, 6552, 6636, 6624 kB`

| Statistic | Peak RSS |
|---|---:|
| Minimum | 6,464 kB (6.31 MiB) |
| Mean | 6,588 kB (6.43 MiB) |
| Median | 6,618 kB (6.46 MiB) |
| Maximum | 6,640 kB (6.48 MiB) |
| Range | 176 kB |

All ten processes exited successfully. This is the peak resident set of each complete process, including executable/runtime overhead, benchmark fixtures and all four mechanisms. It is not per-mechanism memory attribution, total allocated bytes, peak heap size, GPU VRAM use or full BA runtime memory consumption.

### Interpretation and limitations

- This is the first measured process-level RSS baseline for the isolated scaling harness on the target host.
- The benchmark process peak RSS stayed within a 176 kB range across these ten runs, with a mean of 6.43 MiB.
- The RAPL package average was 17.680 W across the 1.820 s bracket. It is explicitly a system-package observation, not a claim that BA Core alone consumed 17.680 W.
- RAPL's `core` energy is nested under the package hierarchy. Do not sum it with package energy or relabel the arithmetic difference as a specific uncore domain.
- The test exercised CPU-only BA Core. No GPU workload was dispatched; the AMDGPU activity/VRAM readings recorded elsewhere were separate device-wide snapshots.
- The ten `run-N.csv` files were subsequently aggregated across all 16 mechanism/region combinations; the complete summary is recorded in the next section. The raw files and generated `aggregate.csv` remain on the target host in the output directory above.
- A matched idle baseline and a longer active interval are required before estimating incremental package energy attributable to this workload. Even then, the result remains an estimate sensitive to background activity and platform noise.

No CPU/GPU policy, clock, fan, power limit, sysfs permission or hardware control setting was changed for this experiment.


## Ten-process timing aggregation — 2026-11-21

The ten `run-N.csv` files from the energy/RSS batch were aggregated into 16 mechanism/region combinations. Each combination contains ten independently launched process results. The mean, minimum, maximum and population standard deviation are calculated across the ten *per-process medians*. The final column is the arithmetic mean of the ten per-process p95 values; it is not a pooled p95 recomputed from all raw timed samples.

### Aggregated timings

All values are nanoseconds. `CV` is population standard deviation divided by the mean of per-process medians.

| Mechanism | Regions | Mean median (ns) | Min–max (ns) | Population SD (ns) | CV | Mean run-p95 (ns) |
|---|---:|---:|---:|---:|---:|---:|
| `world.transport_signals` | 64 | 5,612 | 5,231–8,365 | 918.26 | 16.36% | 6,101.3 |
| `world.transport_signals` | 256 | 43,998.4 | 38,628–70,749 | 9,247.12 | 21.02% | 62,937.1 |
| `world.transport_signals` | 1,024 | 285,906.1 | 283,574–287,758 | 1,579.97 | 0.55% | 311,536.6 |
| `world.transport_signals` | 4,096 | 1,309,914.7 | 1,274,122–1,333,919 | 16,080.99 | 1.23% | 1,359,649.8 |
| `signal_ecology.step` | 64 | 5,674.1 | 5,082–8,911 | 1,184.36 | 20.87% | 5,959.8 |
| `signal_ecology.step` | 256 | 32,057.1 | 29,384–39,234 | 2,675.74 | 8.35% | 45,730.5 |
| `signal_ecology.step` | 1,024 | 247,692.9 | 244,871–250,527 | 2,015.93 | 0.81% | 270,854.3 |
| `signal_ecology.step` | 4,096 | 1,133,312.4 | 1,097,150–1,158,920 | 16,736.75 | 1.48% | 1,189,528.6 |
| `homeostasis.step` | 64 | 5,545.5 | 5,026–9,726 | 1,393.74 | 25.13% | 6,395.8 |
| `homeostasis.step` | 256 | 27,732.2 | 27,121–28,428 | 406.42 | 1.47% | 35,549.2 |
| `homeostasis.step` | 1,024 | 215,148.8 | 213,749–217,531 | 1,019.33 | 0.47% | 244,952.9 |
| `homeostasis.step` | 4,096 | 947,988 | 922,592–963,024 | 10,763.76 | 1.14% | 989,196.4 |
| `allostasis.step` | 64 | 6,274.6 | 5,589–12,003 | 1,909.64 | 30.43% | 7,761.3 |
| `allostasis.step` | 256 | 26,739.5 | 26,462–27,034 | 164.90 | 0.62% | 32,239.8 |
| `allostasis.step` | 1,024 | 217,259.2 | 215,469–218,988 | 1,118.27 | 0.51% | 245,804.7 |
| `allostasis.step` | 4,096 | 956,516.4 | 945,472–967,996 | 6,751.70 | 0.71% | 1,018,663 |
 
### Scaling across the measured range

The ratio below divides the ten-process mean median at 4,096 regions by the mean median at 1,024 regions (a 4× increase in region count):

| Mechanism | 1,024 → 4,096 region time ratio |
|---|---:|
| `world.transport_signals` | 4.58× |
| `signal_ecology.step` | 4.58× |
| `homeostasis.step` | 4.41× |
| `allostasis.step` | 4.40× |

For this tested 1,024–4,096 interval and the benchmark's sparse line topology, the observed fourfold input increase produced approximately 4.4–4.6× median-time increases. This is consistent with near-linear scaling over that interval; it does not prove an asymptotic complexity class, nor does it establish behavior for dense graphs, larger sizes or full runtime loads.

### Stability and comparison with the initial three-process baseline

At 1,024 regions, CV across ten process medians ranged from 0.47% to 0.81%. At 4,096 regions it ranged from 0.71% to 1.48%. This provides a stronger repeatability signal for these larger isolated workloads than the first three-process series.

Small cases showed greater dispersion: CV ranged from 16.36% to 30.43% at 64 regions; at 256 regions the world transport path showed 21.02% and signal ecology 8.35%, while homeostasis and allostasis were below 1.5%. The measurements do not identify the cause of this dispersion. Startup effects, scheduler activity, background work, frequency management and measurement resolution remain possible contributors, not confirmed explanations.

The ten-process mean medians at 1,024 and 4,096 regions closely match the earlier three-process baseline (differences below approximately 1% for all eight mechanism/size pairs). That consistency supports repeatability for the larger tested cases on this host. Small-size differences were larger, as expected from the higher observed variation.

### Interpretation boundaries

- The timed operations are isolated BA Core mechanisms, not end-to-end BA runtime latency.
- The benchmark uses a synthetic sparse line topology with `E = N - 1`; these results must not be generalized to dense or irregular topologies without further tests.
- Each row's p95 is calculated inside its own process. The reported mean of those p95 values is not a pooled p95 and is not a confidence interval.
- The number of timed samples differs by region count (100 at 64/256, 50 at 1,024, 20 at 4,096 per process), as defined by the harness.
- The data support a host-specific repeatability and scaling observation, not a universal performance claim or biological capability claim.


## Paired idle/active RAPL baseline — 2026-11-21

A short paired baseline experiment compared three idle intervals with three immediately following active intervals. Each active interval executed 60 independent full invocations of the release scaling benchmark. The benchmark process remained unprivileged; only RAPL counter reads used `sudo`.

### Observed intervals

Package and core average powers below are recalculated from the raw energy and elapsed-time values supplied by the host, rather than from the three-decimal rounded shell display.

| Pair | State | Interval (s) | Package energy (J) | Package average (W) | Core energy (J) | Core average (W) |
|---:|---|---:|---:|---:|---:|---:|
| 1 | Idle | 11.098 | 35.058199 | 3.158965 | 19.725535 | 1.777395 |
| 1 | Active, 60 runs | 10.388 | 156.308681 | 15.047043 | 141.918399 | 13.661763 |
| 2 | Idle | 11.034 | 32.227762 | 2.920769 | 16.879535 | 1.529775 |
| 2 | Active, 60 runs | 10.753 | 180.263760 | 16.764044 | 165.132817 | 15.356907 |
| 3 | Idle | 11.073 | 36.525908 | 3.298646 | 21.118782 | 1.907232 |
| 3 | Active, 60 runs | 10.626 | 171.589648 | 16.148094 | 156.682094 | 14.745162 |

### Paired baseline-subtracted estimate

For each pair, the idle package average power was used as the local baseline for its active interval:

`P_incremental = P_active - P_idle`

`E_incremental = E_active - (P_idle × t_active)`

The same calculation was made separately for the nested core domain. The resulting estimates are:

| Pair | Incremental package average (W) | Incremental package energy per 60-run batch (J) | Per benchmark invocation (J) | Incremental core average (W) |
|---:|---:|---:|---:|---:|
| 1 | 11.888077 | 123.493347 | 2.058222 | 11.884368 |
| 2 | 13.843275 | 148.856734 | 2.480946 | 13.827132 |
| 3 | 12.849448 | 136.538235 | 2.275637 | 12.837930 |
| **Mean** | **12.860267** | **136.296105** | **2.271602** | **12.849810** |

The mean active interval lasted 10.589 s, or approximately 0.1765 s per invocation. The mean incremental package-energy estimate was approximately 2.272 J per complete benchmark process. This includes process launch/exit and the full harness execution (all four mechanisms at all four region counts), not just the inner timed operation sections.

### Interpretation and limits

- Idle package baseline power ranged from 2.921 W to 3.299 W. Active package power ranged from 15.047 W to 16.764 W. The paired incremental package-power estimates ranged from 11.888 W to 13.843 W.
- The three active/idle pairs are sequential, not randomized or interleaved at a finer timescale. The estimate assumes each preceding idle interval is a reasonable baseline for the following active interval.
- System load averages were approximately 1.15–1.71 before/after the paired periods. Load average is not a direct measure of CPU utilization, and unrelated system tasks may contribute to RAPL.
- Counter read overhead and shell/process orchestration are included in the measured intervals. Because both idle and active intervals use the same measurement wrapper, their difference reduces but does not eliminate measurement overhead.
- The package counter measures the whole CPU package. Baseline subtraction estimates the incremental package energy associated with the active workload under these conditions; it does not directly measure energy used only by BA instructions.
- The nested `core` domain is reported separately. It must not be added to package energy. The close package/core deltas in this capture must not be interpreted as a separately measured uncore energy domain.
- Three paired observations are insufficient for a robust statistical confidence interval or a general per-invocation energy guarantee. More randomized or alternating trials and a longer idle characterization are required to quantify drift and variability.
- The current benchmark remains CPU-only. These results do not measure Radeon GPU energy, GPU acceleration, memory-controller energy, wall-socket energy or full BA runtime energy.
- The per-invocation value applies to this exact release harness on the observed host; it is not an energy estimate for every BA task or for a future full BA runtime.

This paired baseline is a preliminary, host-specific estimate. It improves on reporting raw active package energy alone, but it must remain labeled as baseline-subtracted package energy rather than BA-only energy.


## Sustained single-mechanism energy workload

A dedicated release example, `ba_core/examples/energy_benchmark.rs`, was added after the initial whole-harness energy experiment to make the four mechanisms measurable separately.

Run one mechanism and one region count from the repository root:

```sh
cargo run --release --manifest-path ba_core/Cargo.toml --example energy_benchmark -- \
  --mechanism world.transport_signals --regions 4096 --iterations 4000
```

Supported mechanism arguments are `world.transport_signals`, `signal_ecology.step`, `homeostasis.step` and `allostasis.step`. Supported sizes are 64, 256, 1,024 and 4,096 regions. Iterations must be between 1 and 10,000,000.

The selected fixture and update records are constructed before the example's internal `Instant` timer. The chosen state is then advanced repeatedly without recreating a fresh fixture between iterations. This models a sustained stateful runtime path and avoids timing process/fixture cloning on every operation. State values evolve during the loop; consequently, this workload is not byte-for-byte identical to the original scaling harness, which clones a pristine fixture before every individually timed operation. The example prints elapsed nanoseconds and mean nanoseconds per step.

For RAPL collection, keep the benchmark process unprivileged and bracket its invocation with privileged reads of `package-0/energy_uj` and `core/energy_uj`. Pair each active interval with a nearby idle interval of similar duration. The RAPL bracket includes process startup, fixture construction, the repeated workload, teardown and counter-read/orchestration overhead; baseline subtraction estimates the incremental package cost under the paired host conditions. Do not label it as instruction-only or universal per-step energy.

Approximate starting iteration counts intended to yield roughly 4–7 seconds of active work on the measured i5-12400F are:

| Regions | Suggested iterations |
|---:|---:|
| 64 | 1,000,000 |
| 256 | 150,000 |
| 1,024 | 20,000 |
| 4,096 | 4,000 |

These are calibration starting points derived from the prior timing baseline, not guaranteed durations. Adjust based on the example's reported elapsed time. Compare the same mechanism, region count and iteration count across repeated trials. Use at least three paired idle/active trials; more trials are needed for a stronger uncertainty estimate.

The example does not read RAPL itself, require elevated privileges, dispatch GPU work, or modify CPU/GPU settings. CI compiles, lints and tests the example through the existing `cargo clippy --all-targets` and `cargo test --all-targets` workflow; CI does not collect hardware energy measurements.


## First target-host sustained single-mechanism run — 2026-11-21

The new `energy_benchmark` example was executed on the target host for the first time:

```text
mechanism,regions,iterations,elapsed_ns,mean_ns_per_step
world.transport_signals,4096,4000,5374350251,1343587.563
```

| Field | Observed value |
|---|---:|
| Mechanism | `world.transport_signals` |
| Regions | 4,096 |
| Iterations | 4,000 consecutive stateful steps |
| Internal timed-loop duration | 5.374350251 s |
| Mean internal time per step | 1,343,587.563 ns (1.344 ms) |

The example compiled successfully in release mode on the target host. Fixture construction occurred before the example's internal timer. The same `World` state was updated repeatedly; it was not reset to a pristine fixture between steps.

No RAPL start/end counters, GNU Time peak-RSS measurement, or synchronized GPU telemetry were collected for this invocation. It is therefore a sustained CPU timing calibration only, not an energy or memory measurement. The value must not be multiplied by the previously estimated 2.272 J per full-harness process; that earlier estimate used a different workload containing all four mechanisms and four topology sizes, with process startup and teardown.

At the time of this initial record, this was the first target-host execution of the sustained example; subsequent measurements for the other three mechanisms are recorded in the follow-up section below.


## Sustained single-mechanism measurements — follow-up — 2026-11-21

After the initial `world.transport_signals` run, the target host executed the remaining three mechanisms with the same `energy_benchmark` binary, 4,096 regions and 4,000 consecutive stateful steps per invocation. Each mechanism was run three times independently. The benchmark binary corresponds to the harness source validated in commit `b011d0ac02396f3790391baa9992c82d891f240d`.

### Raw results

All times are from the example's internal loop timer. Fixture construction is outside that timer; state is advanced repeatedly rather than reset between iterations.

| Mechanism | Run | Elapsed (ns) | Mean per step (ns) |
|---|---:|---:|---:|
| `signal_ecology.step` | 1 | 4,510,300,137 | 1,127,575.034 |
| `signal_ecology.step` | 2 | 4,543,553,913 | 1,135,888.478 |
| `signal_ecology.step` | 3 | 4,486,267,701 | 1,121,566.925 |
| `homeostasis.step` | 1 | 3,799,341,438 | 949,835.360 |
| `homeostasis.step` | 2 | 3,799,962,323 | 949,990.581 |
| `homeostasis.step` | 3 | 3,771,515,672 | 942,878.918 |
| `allostasis.step` | 1 | 3,231,960,983 | 807,990.246 |
| `allostasis.step` | 2 | 3,219,167,016 | 804,791.754 |
| `allostasis.step` | 3 | 3,268,830,760 | 817,207.690 |

### Three-run summary

The mean, sample standard deviation and coefficient of variation (CV) below are calculated from the three per-invocation mean-nanoseconds-per-step values. CV is descriptive for this small sample, not a confidence interval.

| Mechanism | Runs | Mean per step (ns) | Min–max (ns) | Sample SD (ns) | CV |
|---|---:|---:|---:|---:|---:|
| `signal_ecology.step` | 3 | 1,128,343.479 | 1,121,566.925–1,135,888.478 | 7,191.634 | 0.637% |
| `homeostasis.step` | 3 | 947,568.286 | 942,878.918–949,990.581 | 4,061.853 | 0.429% |
| `allostasis.step` | 3 | 809,996.563 | 804,791.754–817,207.690 | 6,446.537 | 0.796% |

For orientation, the earlier single `world.transport_signals` invocation at the same size and iteration count measured 1,343,587.563 ns/step (one run only). It is not yet a three-run repeatability result and should not be ranked as though its sample count matched the other mechanisms.

### Allostasis profile qualification

The `allostasis.step` fixture used by the current energy example remains subthreshold: its defended/reference target is 0.5, the desired target differs by only 0.1, and the activation threshold is 0.5. The persistence signal therefore cannot reach the activation threshold under this steady stimulus. These measurements capture the subthreshold/inactive adaptive-actuator path, **not active defended-target adaptation**.

The result is valid as a baseline for this configured path, but it must not be described as the execution cost of active allostatic adaptation. A separate deterministic `adaptive-cycle` workload profile has since been added to the energy example and its activation/target-change behavior is covered by Rust tests. It has passed the BA Core CI formatting, Clippy and test steps, but it still requires target-host execution before any active-adaptation timing or energy claim can be made.

### Measurement boundaries

No RAPL counters, GNU Time peak-RSS measurements or synchronized GPU telemetry were collected for these nine sustained invocations. These are CPU timing measurements only. The repeated-state workload is not directly interchangeable with the original scaling harness, which recreates/clones fixtures around individually timed operations. No energy-per-step value can be inferred from the earlier full-harness RAPL estimate.

The three-run results show low observed dispersion on this host for these specific sustained workloads (CV below 0.8%). They do not establish end-to-end BA latency, energy, memory demand, GPU performance, behavior on another topology, or biological equivalence.


## Active allostasis benchmark profile — implementation and validation

The sustained benchmark now has an explicit profile option for `allostasis.step`:

```sh
cargo run --release --manifest-path ba_core/Cargo.toml --example energy_benchmark -- \
  --mechanism allostasis.step --allostasis-profile adaptive-cycle \
  --regions 4096 --iterations 4000
```

The option `--allostasis-profile` accepts `subthreshold` or `adaptive-cycle`. The default remains `subthreshold`, preserving the configuration used in the already-recorded target-host measurements. The CSV output now includes an `allostasis_profile` column; non-allostasis mechanisms report `n/a`.

The `adaptive-cycle` profile is a deterministic mechanism-level stimulus, not a claim of real environmental sensing. It supplies opposing local desired targets (0.9 and 0.1) and alternates their direction every 150 iterations (15 units of simulated time at `dt=0.1`). The configured activation/deactivation thresholds are 0.15/0.03, while persistence time, adaptation gain, rate bound and reserve retain their explicit fixture values. Both update vectors are allocated before the timed loop.

Two example-level Rust tests cover the profile boundary:
- The `subthreshold` profile runs 1,000 updates without activating adaptation or moving defended targets.
- The `adaptive-cycle` profile runs four phases, verifies that the activation threshold is crossed and target changes occur, and checks that opposing local regions track their final opposite cues.

The implementation is in commit `0457ee696fd1bd9e5b6409a1057bfa34bfaa5d7d`. The BA Core push workflow passed formatting, Clippy and `cargo test --all-targets` on this commit. The separate general Tests workflow was still running when this record was prepared.

This validates the synthetic workload and its expected state transitions. The first target-host timing series for the active profile is now recorded below. It remains a CPU timing-only result: no active-profile RAPL, RSS or GPU telemetry was collected. Any active-allostasis energy conclusion still requires a separate paired RAPL protocol.

## First target-host active allostasis measurement — 2026-11-21

The target host executed the `adaptive-cycle` profile using the release `energy_benchmark` example after pulling documentation/code head `1c5d0a7e341182674413c0e55e5273fb4ef04f95`. Each invocation used 4,096 regions and 4,000 consecutive stateful steps.

### Raw results

| Profile | Run | Elapsed loop time (ns) | Mean per step (ns) |
|---|---:|---:|---:|
| `adaptive-cycle` | 1 | 3,449,282,169 | 862,320.542 |
| `adaptive-cycle` | 2 | 3,433,366,497 | 858,341.624 |
| `adaptive-cycle` | 3 | 3,410,308,470 | 852,577.118 |

### Three-run summary

Statistics are calculated from the three per-invocation mean-nanoseconds-per-step results. The standard deviation is the sample standard deviation (`n-1`); CV is descriptive and is not a confidence interval.

| Mechanism/profile | Runs | Mean per step (ns) | Min–max (ns) | Sample SD (ns) | CV |
|---|---:|---:|---:|---:|---:|
| `allostasis.step` / `adaptive-cycle` | 3 | 857,746.428 | 852,577.118–862,320.542 | 4,898.905 | 0.571% |

The mean internal loop duration was approximately 3.431 s per 4,000-step invocation; mean time was 0.858 ms per step. The observed CV of 0.571% indicates low dispersion across these three runs on this host.

### Interpretation and limits

- This profile uses the deterministic alternating local cues documented above. Its test asserts activation and nonzero defended-target changes, with opposing regions tracking opposing final cues. The performance result therefore measures the configured active-adaptation workload rather than the previous subthreshold path.
- This result must remain separate from the earlier subthreshold `allostasis.step` series (mean 809,996.563 ns/step). The active profile's mean is descriptively about 5.9% higher in this fixture, but this is **not** an isolated causal estimate of adaptation overhead: stimulus magnitude, thresholds and state trajectory differ between profiles.
- The example's internal timer excludes fixture construction but includes repeated system step calls and the changing desired-target phase selection. The state persists across the 4,000 iterations.
- No RAPL counters, GNU Time peak-RSS measurement, or synchronized GPU telemetry were collected for these invocations. No energy-per-step estimate can be inferred from the earlier full-harness RAPL experiment.
- The benchmark uses CPU-side BA Core code and does not demonstrate GPU execution, whole-runtime latency, general resource needs, or biological equivalence.

This is the first target-host timing baseline for the active allostasis profile. A follow-up energy experiment should bracket the same binary/profile/region count/iteration count with package RAPL reads, pair it with a nearby idle baseline of comparable duration, and repeat several pairs. The package result must remain labeled as baseline-subtracted whole-package energy, not energy attributable solely to BA instructions.

## Active allostasis paired RAPL measurement — 2026-11-21

The target host measured the same `allostasis.step` / `adaptive-cycle` workload used in the timing series above: 4,096 regions and 4,000 iterations per active invocation. Package and nested core energy counters were read immediately before and after each interval. The benchmark itself ran unprivileged; `sudo cat` was used only for read-only RAPL counter snapshots.

### Raw paired measurements

Energy is shown in joules and average power in watts. The elapsed interval includes counter-read and shell orchestration overhead.

| Pair | State | Elapsed (s) | Package energy (J) | Package power (W) | Core energy (J) | Core power (W) |
|---:|---|---:|---:|---:|---:|---:|
| 1 | idle | 5.777896 | 16.183980 | 2.801016 | 11.281893 | 1.952595 |
| 1 | active | 3.410699 | 56.868140 | 16.673455 | 52.066517 | 15.265644 |
| 2 | idle | 3.486244 | 20.718575 | 5.942950 | 15.756429 | 4.519600 |
| 2 | active | 3.481753 | 58.377231 | 16.766620 | 53.495347 | 15.364486 |
| 3 | idle | 3.484982 | 13.329312 | 3.824787 | 8.440225 | 2.421885 |
| 3 | active | 3.491061 | 57.457555 | 16.458478 | 52.583056 | 15.062198 |

### Baseline-subtracted package estimate

For each pair, the estimated incremental package energy is calculated as:

`E_incremental = E_active - (P_idle × t_active)`

This applies the preceding idle interval's average package power to the duration of the active interval. It is a paired baseline estimate, not a direct counter for BA instructions.

| Pair | Active package energy (J) | Idle baseline power (W) | Estimated idle-equivalent energy (J) | Incremental package energy (J) | Incremental average power (W) | Incremental energy per 4,000-step invocation (mJ/step) |
|---:|---:|---:|---:|---:|---:|---:|
| 1 | 56.868140 | 2.801016 | 9.553423 | 47.314717 | 13.872439 | 11.828679 |
| 2 | 58.377231 | 5.942950 | 20.691885 | 37.685346 | 10.823670 | 9.421337 |
| 3 | 57.457555 | 3.824787 | 13.352566 | 44.104989 | 12.633691 | 11.026247 |

Across the three pairs:

- Mean raw active package energy: **57.567642 J** per 4,000-step invocation (14.391911 mJ/step before baseline subtraction).
- Mean estimated incremental package energy: **43.035018 J** per invocation, or **10.758755 mJ/step**.
- Mean baseline-subtracted package power over the active intervals: **12.443267 W**.
- Sample standard deviation of the three incremental package-energy estimates: **4.903042 J**; descriptive CV: **11.393%**.
- The nested core-domain baseline-subtracted estimates were 45.406803 J, 37.759216 J and 44.128107 J (mean **42.431375 J**). This core domain is nested within package and must be reported separately, never added to package energy.

### Interpretation and limits

- This is the first paired RAPL estimate for the active `adaptive-cycle` profile. It is specific to the i5-12400F host, this release harness, 4,096 regions and 4,000 iterations.
- The package counter measures the whole CPU package. The baseline-subtracted result estimates incremental package energy associated with this workload under the observed conditions; it is **not** energy attributable exclusively to BA instructions.
- The idle baseline varied from 2.801 W to 5.943 W. Pair 1's idle interval lasted 5.778 s because the first `sudo` read prompted for interactive authentication inside the measurement bracket; the other idle brackets lasted about 3.49 s. Pair 2 also had a notably higher idle-power estimate. These differences indicate host/protocol variability and weaken the precision of a three-pair estimate.
- The active bracket averaged 3.461 s, while the benchmark's internal loop averaged about 3.431 s. Counter reads, process startup/teardown and shell orchestration are included in the RAPL bracket but excluded from the internal loop timer.
- Three pairs are not sufficient for a robust confidence interval or universal energy-per-step claim. Treat 10.759 mJ/step as a preliminary whole-package incremental estimate, not as a stable constant.
- No GPU energy, DRAM-only energy, wall-socket energy, per-process hardware energy attribution, peak RSS or complete BA runtime energy was measured. The benchmark remains CPU-only.

For a stronger follow-up, pre-authorize the privileged read before starting the timer (`sudo -v`), keep unrelated workloads quiet, and collect at least 5–10 matched idle/active pairs. Retain both raw package/core counters and report the paired baseline-subtraction method. Do not alter CPU/GPU clocks or power policy merely to improve the result.

## Active allostasis paired RAPL validation — seven-pair series — 2026-11-21

This is the follow-up to the initial three-pair experiment above. The target host repeated the same `allostasis.step` / `adaptive-cycle` release workload using 4,096 regions and 4,000 iterations per active invocation. Seven idle/active pairs were collected. The privileged RAPL access was pre-authorized with `sudo -v` before the measurement brackets, avoiding the interactive authentication delay that affected the first experiment.

### Raw measurements

The elapsed values cover the full counter-read bracket, including the start/end reads and shell orchestration. Power is the corresponding counter delta divided by bracket duration.

| Pair | State | Elapsed (s) | Package energy (J) | Package power (W) | Core energy (J) | Core power (W) |
|---:|---|---:|---:|---:|---:|---:|
| 1 | idle | 3.504923 | 13.989527 | 3.991394 | 9.118690 | 2.601681 |
| 1 | active | 3.385787 | 51.918934 | 15.334376 | 47.252015 | 13.955991 |
| 2 | idle | 3.486530 | 10.152196 | 2.911834 | 5.305650 | 1.521757 |
| 2 | active | 3.361017 | 52.812365 | 15.713210 | 48.162840 | 14.329841 |
| 3 | idle | 3.480268 | 11.781464 | 3.385217 | 6.943402 | 1.995077 |
| 3 | active | 3.453488 | 55.105999 | 15.956621 | 50.283441 | 14.560190 |
| 4 | idle | 3.486239 | 14.577904 | 4.181556 | 9.719946 | 2.788090 |
| 4 | active | 3.393191 | 58.099888 | 17.122492 | 53.302903 | 15.708783 |
| 5 | idle | 3.486821 | 19.797801 | 5.677895 | 14.841576 | 4.256478 |
| 5 | active | 3.527408 | 60.059478 | 17.026517 | 55.079937 | 15.614846 |
| 6 | idle | 3.487820 | 12.416655 | 3.560005 | 7.575481 | 2.171982 |
| 6 | active | 3.463967 | 57.017676 | 16.460226 | 52.193714 | 15.067614 |
| 7 | idle | 3.468572 | 33.795385 | 9.743313 | 28.756762 | 8.290663 |
| 7 | active | 3.480607 | 74.434380 | 21.385457 | 69.254095 | 19.897129 |

### Paired baseline subtraction

For each pair, the estimated incremental package energy is:

`E_incremental = E_active - (P_idle × t_active)`

The idle power is therefore applied over that pair's active bracket duration. This is a whole-package baseline estimate, not instruction-level attribution.

| Pair | Idle-equivalent package energy (J) | Active package energy (J) | Incremental package energy (J) | Incremental package power (W) | Incremental energy (mJ/step) |
|---:|---:|---:|---:|---:|---:|
| 1 | 13.514010 | 51.918934 | 38.404924 | 11.342982 | 9.601231 |
| 2 | 9.786724 | 52.812365 | 43.025641 | 12.801376 | 10.756410 |
| 3 | 11.690806 | 55.105999 | 43.415193 | 12.571404 | 10.853798 |
| 4 | 14.188819 | 58.099888 | 43.911069 | 12.940936 | 10.977767 |
| 5 | 20.028254 | 60.059478 | 40.031224 | 11.348622 | 10.007806 |
| 6 | 12.331739 | 57.017676 | 44.685937 | 12.900221 | 11.171484 |
| 7 | 33.912647 | 74.434380 | 40.521733 | 11.642144 | 10.130433 |

### Seven-pair summary

Statistics below use the seven paired incremental package-energy observations. SD is sample standard deviation (`n-1`); CV is descriptive, not a confidence interval.

| Metric | Result |
|---|---:|
| Mean incremental package energy per invocation | **41.999389 J** |
| Sample SD | 2.341904 J |
| CV | **5.576%** |
| Minimum–maximum | 38.404924–44.685937 J |
| Mean incremental package power | **12.221098 W** |
| Mean incremental package energy per 4,000-step run | **10.499847 mJ/step** |
| Mean raw active package energy | 58.492674 J |
| Mean raw active package power | 16.999843 W |
| Mean idle package power | 4.778745 W |
| Median idle package power | 3.991394 W |
| Idle package power range | 2.911834–9.743313 W |
| Mean active RAPL bracket duration | 3.437924 s |

The nested core domain produced a mean baseline-subtracted estimate of **41.980072 J** per invocation (sample SD 2.328131 J; CV 5.546%). It is reported separately and is not added to package energy. The close values must not be interpreted as a separately isolated uncore measurement; the core domain is nested within package and both are platform energy-accounting domains.

### Interpretation and comparison with the initial three-pair run

- The seven-pair estimate (41.999 J, CV 5.576%) is the primary active-profile RAPL reference for this host and workload. It supersedes the initial three-pair estimate as the preferred estimate; the earlier raw experiment remains in the record and the two series are not pooled.
- The idle brackets were all approximately 3.47–3.50 seconds. Pre-authorizing `sudo` removed the long interactive-authentication interval from the measurement bracket.
- Pair 7 had distinctly elevated idle package power (9.743 W) and active package power (21.385 W). Its baseline-subtracted estimate (40.522 J) remained within the seven-pair range and was retained rather than discarded. This suggests that pairwise subtraction reduced some common host-load variation, but it does not prove that all background effects were cancelled.
- The package active raw energy varied more than the incremental estimate (raw active-energy CV about 12.98%, versus 5.58% after paired subtraction). The raw values and pair-specific baselines must remain available for any later reanalysis.
- The mean incremental power (12.221 W) multiplied by the internally measured mean step time (about 0.858 ms) is consistent with approximately 10.50 mJ per step. The RAPL active bracket includes process startup/teardown and counter-read overhead, while the benchmark's internal timer excludes fixture construction and process orchestration; the agreement is a consistency check, not proof of exact per-step energy attribution.
- This result remains specific to the i5-12400F host, this release harness, deterministic `adaptive-cycle` stimulus, 4,096 regions and 4,000 iterations. It is not the energy cost of the whole BA runtime or every future task.
- No GPU workload, GPU energy, DRAM-only energy, wall-socket energy, per-process hardware energy attribution or peak RSS was measured.

The seven-pair series is a stronger preliminary reference than the initial three-pair run. It is still a small sample, so a 5–10-pair follow-up can be reserved for cases where background load is controlled more tightly or where an independent repeatability check is needed. The next profiling priority is to apply the same paired protocol to the other BA Core mechanisms, keeping mechanism, topology size, iteration count and host conditions consistent.

## World transport paired RAPL measurement — five-pair series — 2026-11-21

The target host measured the sustained `world.transport_signals` workload with 4,096 regions and 4,000 iterations per active invocation. Five idle/active pairs were collected. The unprivileged benchmark was bracketed by read-only Intel RAPL package and nested core counter reads; privileged access was pre-authorized with `sudo -v` before the measurement series.

### Raw measurements

Elapsed duration includes the counter-read brackets and shell orchestration. Power is the corresponding RAPL energy delta divided by the measured bracket duration.

| Pair | State | Elapsed (s) | Package energy (J) | Package power (W) | Core energy (J) | Core power (W) |
|---:|---|---:|---:|---:|---:|---:|
| 1 | idle | 5.481304 | 24.072143 | 4.391682 | 16.403035 | 2.992543 |
| 1 | active | 5.070796 | 73.675165 | 14.529310 | 66.677197 | 13.149257 |
| 2 | idle | 5.466415 | 20.876290 | 3.819010 | 13.236782 | 2.421474 |
| 2 | active | 5.151343 | 80.288186 | 15.585874 | 73.115535 | 14.193489 |
| 3 | idle | 5.485957 | 17.393022 | 3.170462 | 9.758459 | 1.778807 |
| 3 | active | 4.916665 | 70.624758 | 14.364363 | 63.831624 | 12.982708 |
| 4 | idle | 5.485318 | 13.459011 | 2.453643 | 5.845016 | 1.065575 |
| 4 | active | 4.914656 | 69.515935 | 14.144620 | 62.752097 | 12.768361 |
| 5 | idle | 5.484805 | 13.434231 | 2.449355 | 5.848190 | 1.066253 |
| 5 | active | 4.889926 | 70.095524 | 14.334679 | 63.352743 | 12.955767 |

### Paired baseline subtraction

For each pair, the estimated incremental package energy is calculated as:

`E_incremental = E_active - (P_idle × t_active)`

The preceding idle package power is applied over that pair's active bracket duration. This estimates incremental whole-package energy under the observed host conditions; it is not a direct measurement of energy attributable only to BA instructions.

| Pair | Idle-equivalent package energy (J) | Active package energy (J) | Incremental package energy (J) | Incremental package power (W) | Incremental energy (mJ/step) |
|---:|---:|---:|---:|---:|---:|
| 1 | 22.269324 | 73.675165 | 51.405841 | 10.137628 | 12.851460 |
| 2 | 19.673029 | 80.288186 | 60.615157 | 11.766864 | 15.153789 |
| 3 | 15.588101 | 70.624758 | 55.036657 | 11.193900 | 13.759164 |
| 4 | 12.058809 | 69.515935 | 57.457126 | 11.690977 | 14.364281 |
| 5 | 11.977163 | 70.095524 | 58.118361 | 11.885325 | 14.529590 |

### Five-pair summary

SD is sample standard deviation (`n-1`); CV is descriptive and is not a confidence interval.

| Metric | Result |
|---|---:|
| Mean incremental package energy per invocation | **56.526628 J** |
| Sample SD | 3.484178 J |
| CV | **6.164%** |
| Minimum–maximum | 51.405841–60.615157 J |
| Mean incremental package power | **11.334939 W** |
| Mean incremental energy per 4,000-step run | **14.131657 mJ/step** |
| Mean raw active package energy | 72.839914 J |
| Mean idle package power | 3.256830 W |
| Idle package power range | 2.449355–4.391682 W |
| Mean active RAPL bracket duration | 4.988677 s |
| Mean idle RAPL bracket duration | 5.480760 s |

The nested core domain produced a mean baseline-subtracted estimate of **56.576829 J** per active invocation (sample SD 3.457388 J; CV 6.111%). It is reported separately and must not be added to package energy. The core counter is nested within package, and the close estimates do not isolate an independent uncore component.

### Interpretation and limits

- This is the first paired RAPL series for `world.transport_signals` in the sustained benchmark harness. It is specific to the i5-12400F host, release binary, sparse line-topology fixture, 4,096 regions and 4,000 stateful iterations.
- The idle intervals were close to the requested 5.45 seconds; measured bracket duration averaged 5.481 seconds because start/end counter reads and shell orchestration are included. Active intervals averaged 4.989 seconds.
- The idle baseline varied from 2.449 W to 4.392 W. Pairwise baseline subtraction was applied using each pair's own idle average rather than a global idle-power estimate.
- The active package raw-energy mean (72.840 J) is not the incremental estimate. The primary preliminary reference is 56.527 J per invocation after paired baseline subtraction.
- The internal benchmark timer and RAPL bracket measure different scopes: the internal timer is inside the Rust example, while RAPL includes process startup/teardown, counter reads and wrapper overhead. Do not infer exact Rust-loop energy by treating the full bracket as though it were the internal timer.
- Five pairs provide an initial estimate, not a robust confidence interval or universal workload constant. Background system activity may not remain stationary between idle and active intervals.
- No GPU work was dispatched. GPU energy, PCIe transfer, DRAM-only energy, wall-socket energy, per-process hardware attribution, per-mechanism RSS and full BA runtime energy remain unmeasured.

The `world.transport_signals` five-pair result is the second mechanism-level paired energy record after active allostasis. Its result must not be compared as an energy-efficiency ranking until both mechanisms use equivalent measurement scopes, and until other mechanisms have been measured under the same protocol.

## Signal ecology paired RAPL measurement — five-pair series — 2026-11-21

The target host measured the sustained `signal_ecology.step` workload with 4,096 regions and 4,000 iterations per active invocation. Five idle/active pairs were collected. The benchmark process ran unprivileged; Intel RAPL package and nested core counters were read through privileged, read-only snapshots. Privileged access was pre-authorized using `sudo -v` before the measurement loop.

### Raw measurements

Elapsed values include start/end counter reads and shell orchestration. Power is the corresponding energy delta divided by bracket duration.

| Pair | State | Elapsed (s) | Package energy (J) | Package power (W) | Core energy (J) | Core power (W) |
|---:|---|---:|---:|---:|---:|---:|
| 1 | idle | 4.692555 | 16.154805 | 3.442646 | 9.638403 | 2.053978 |
| 1 | active | 4.587272 | 67.155101 | 14.639441 | 60.826688 | 13.259882 |
| 2 | idle | 4.685159 | 17.177629 | 3.666392 | 10.655490 | 2.274307 |
| 2 | active | 4.584295 | 75.899830 | 16.556490 | 69.481146 | 15.156343 |
| 3 | idle | 4.687553 | 19.124646 | 4.079878 | 12.574065 | 2.682437 |
| 3 | active | 4.622022 | 73.703302 | 15.946116 | 67.277843 | 14.555932 |
| 4 | idle | 4.689692 | 14.830285 | 3.162315 | 8.324136 | 1.774986 |
| 4 | active | 4.610062 | 71.833557 | 15.581908 | 65.404191 | 14.187270 |
| 5 | idle | 4.686819 | 24.891415 | 5.310940 | 18.303542 | 3.905323 |
| 5 | active | 4.604961 | 79.430766 | 17.248957 | 72.876461 | 15.825643 |

### Paired baseline subtraction

For each pair:

`E_incremental = E_active - (P_idle × t_active)`

The preceding idle package power is applied over that pair's active bracket duration. This estimates incremental whole-package energy under the observed conditions; it is not a direct measurement of energy used exclusively by BA instructions.

| Pair | Idle-equivalent package energy (J) | Active package energy (J) | Incremental package energy (J) | Incremental package power (W) | Incremental energy (mJ/step) |
|---:|---:|---:|---:|---:|---:|
| 1 | 15.792355 | 67.155101 | 51.362746 | 11.196795 | 12.840687 |
| 2 | 16.807822 | 75.899830 | 59.092008 | 12.890098 | 14.773002 |
| 3 | 18.857287 | 73.703302 | 54.846015 | 11.866238 | 13.711504 |
| 4 | 14.578467 | 71.833557 | 57.255090 | 12.419593 | 14.313772 |
| 5 | 24.456669 | 79.430766 | 54.974097 | 11.938017 | 13.743524 |

### Five-pair summary

SD is sample standard deviation (`n-1`); CV is descriptive and not a confidence interval.

| Metric | Result |
|---|---:|
| Mean incremental package energy per invocation | **55.505991 J** |
| Sample SD | 2.907053 J |
| CV | **5.237%** |
| Minimum–maximum | 51.362747–59.092008 J |
| Mean incremental package power | **12.062148 W** |
| Mean incremental package energy per 4,000-step run | **13.876498 mJ/step** |
| Mean raw active package energy | 73.604511 J |
| Mean raw active package power | 15.994582 W |
| Mean idle package power | 3.932434 W |
| Idle package power range | 3.162315–5.310940 W |
| Mean active RAPL bracket duration | 4.601722 s |
| Mean idle RAPL bracket duration | 4.688356 s |

The nested core domain produced a mean baseline-subtracted estimate of **55.490629 J** per invocation (sample SD 2.877842 J; CV 5.186%). It is reported separately and must not be added to package energy. The core domain is nested within package; the similar estimates do not isolate an independent uncore energy domain.

### Interpretation and limits

- This is the first five-pair paired RAPL series for `signal_ecology.step` in the sustained benchmark harness. It is specific to the i5-12400F host, release example, sparse line topology, 4,096 regions and 4,000 stateful iterations.
- Idle bracket durations averaged 4.688 s and active brackets averaged 4.602 s. Both include counter reads and orchestration; they are not identical to the example's internal timer.
- Idle package power ranged from 3.162 W to 5.311 W, corresponding to a descriptive CV of about 21.37%. Pair-specific subtraction was used rather than one global idle baseline.
- The active raw package-energy mean (73.605 J) is not the incremental estimate. The primary preliminary reference is **55.506 J** per invocation after paired baseline subtraction.
- Five paired observations provide an initial host-specific estimate, not a confidence interval or universal energy constant. Background activity may differ between each idle and active interval.
- The signal ecology fixture has positive nonzero concentrations and source production, with uptake and degradation sinks. This is a concentration/kinetics workload; the benchmark does not classify signals as beneficial, harmful or neutral.
- No GPU workload was dispatched. GPU energy, PCIe transfer, DRAM-only energy, wall-socket energy, per-process energy attribution, per-mechanism RSS and complete BA runtime energy remain unmeasured.

This result is the second non-allostasis mechanism-level energy measurement in the current matrix (following `world.transport_signals` in recording order). It must not yet be treated as a robust efficiency ranking: each mechanism has a different computational path and fixture dynamics, and only five pairs are available per series. The next matrix entries should retain the same region count, iteration count, paired-baseline method and explicit measurement boundaries.

## Homeostasis paired RAPL measurement — five-pair series — 2026-11-21

The target host measured the sustained `homeostasis.step` workload with 4,096 regions and 4,000 iterations per active invocation. Five idle/active pairs were collected. The benchmark ran unprivileged; Intel RAPL package and nested core counters were read through privileged, read-only snapshots. Privileged access was pre-authorized using `sudo -v` before measurement.

### Raw measurements

Elapsed values include counter reads and shell orchestration. Power is the corresponding RAPL energy delta divided by the measured bracket duration.

| Pair | State | Elapsed (s) | Package energy (J) | Package power (W) | Core energy (J) | Core power (W) |
|---:|---|---:|---:|---:|---:|---:|
| 1 | idle | 3.995860 | 13.899012 | 3.478354 | 8.356790 | 2.091362 |
| 1 | active | 3.943087 | 59.914885 | 15.194920 | 54.474653 | 13.815232 |
| 2 | idle | 3.985556 | 14.261804 | 3.578373 | 8.726235 | 2.189465 |
| 2 | active | 3.937459 | 61.352138 | 15.581658 | 55.881876 | 14.192371 |
| 3 | idle | 3.986143 | 18.646376 | 4.677799 | 13.039517 | 3.271212 |
| 3 | active | 3.938537 | 64.046283 | 16.261438 | 58.558871 | 14.868177 |
| 4 | idle | 3.986194 | 17.206743 | 4.316584 | 11.625276 | 2.916385 |
| 4 | active | 3.942083 | 62.884178 | 15.952018 | 57.403479 | 14.561712 |
| 5 | idle | 3.988005 | 15.519858 | 3.891634 | 9.957555 | 2.496876 |
| 5 | active | 3.948791 | 61.545741 | 15.585970 | 56.073953 | 14.200283 |

### Paired baseline subtraction

For each pair:

`E_incremental = E_active - (P_idle × t_active)`

The preceding idle package power is applied over that pair's active bracket duration. The estimate is incremental whole-package energy under these host conditions; it is not energy attributable exclusively to BA instructions.

| Pair | Idle-equivalent package energy (J) | Active package energy (J) | Incremental package energy (J) | Incremental package power (W) | Incremental energy (mJ/step) |
|---:|---:|---:|---:|---:|---:|
| 1 | 13.715451 | 59.914885 | 46.199434 | 11.716566 | 11.549859 |
| 2 | 14.089697 | 61.352138 | 47.262441 | 12.003285 | 11.815610 |
| 3 | 18.423686 | 64.046283 | 45.622597 | 11.583639 | 11.405649 |
| 4 | 17.016332 | 62.884178 | 45.867846 | 11.635434 | 11.466961 |
| 5 | 15.367250 | 61.545741 | 46.178491 | 11.694336 | 11.544623 |

### Five-pair summary

SD is sample standard deviation (`n-1`); CV is descriptive and not a confidence interval.

| Metric | Result |
|---|---:|
| Mean incremental package energy per invocation | **46.226162 J** |
| Sample SD | 0.626407 J |
| CV | **1.355%** |
| Minimum–maximum | 45.622597–47.262441 J |
| Mean incremental package power | **11.726652 W** |
| Mean incremental package energy per 4,000-step run | **11.556540 mJ/step** |
| Mean raw active package energy | 61.948645 J |
| Mean raw active package power | 15.715201 W |
| Mean idle package power | 3.988549 W |
| Idle package power range | 3.478354–4.677799 W |
| Mean active RAPL bracket duration | 3.941991 s |
| Mean idle RAPL bracket duration | 3.988352 s |

The nested core domain produced a mean baseline-subtracted estimate of **46.257084 J** per invocation (sample SD 0.606588 J; CV 1.311%). It is reported separately and must not be added to package energy. The core counter is nested within package; the similar estimates do not isolate an independent uncore energy domain.

### Interpretation and limits

- This is the first five-pair paired RAPL series for `homeostasis.step` in the sustained benchmark harness. It is specific to the i5-12400F host, release example, 4,096 regions and 4,000 stateful iterations.
- All idle intervals were approximately 3.986–3.996 s and active intervals 3.937–3.949 s, giving closely matched measurement brackets. Each bracket still includes counter reads and shell orchestration.
- Idle package power ranged from 3.478 W to 4.678 W. Pair-specific subtraction was used rather than a single global baseline.
- The raw active package-energy mean (61.949 J) is not the incremental estimate. The primary preliminary reference is **46.226 J** per invocation after paired baseline subtraction.
- The five incremental estimates had the lowest observed dispersion among the three five-pair mechanism series recorded so far (CV 1.355% versus 6.164% for world transport and 5.237% for signal ecology). This is descriptive repeatability on this host and does not establish lower energy efficiency; the workload costs differ and the measurement scopes must be kept consistent.
- The internal Rust timer and RAPL bracket measure different scopes. The RAPL bracket includes process startup/teardown, counter reads and wrapper overhead; the internal benchmark timer excludes fixture setup and process orchestration. The 11.557 mJ/step figure is a normalized package estimate, not a directly measured energy counter for an individual Rust step.
- Five paired observations provide an initial host-specific estimate, not a confidence interval or universal energy constant. Background system activity may differ between idle and active intervals.
- No GPU workload was dispatched. GPU energy, PCIe transfer, DRAM-only energy, wall-socket energy, per-process hardware attribution, per-mechanism RSS and complete BA runtime energy remain unmeasured.

This series completes the third five-pair mechanism-level energy record after active allostasis and signal ecology (world transport is also documented). The next and final planned first-matrix energy case is the subthreshold allostasis profile. Its results must remain separate from the adaptive-cycle profile because they represent different state-transition paths.

## Allostasis subthreshold paired RAPL measurement — five-pair series — 2026-11-21

The target host measured the sustained `allostasis.step` workload using the explicit `subthreshold` profile, 4,096 regions and 4,000 iterations per active invocation. Five idle/active pairs were collected. The benchmark ran unprivileged; Intel RAPL package and nested core counters were read through privileged, read-only snapshots. Access was pre-authorized using `sudo -v` before the measurement loop.

### Raw measurements

Elapsed values include counter reads and shell orchestration. Power is the RAPL energy delta divided by the measured bracket duration.

| Pair | State | Elapsed (s) | Package energy (J) | Package power (W) | Core energy (J) | Core power (W) |
|---:|---|---:|---:|---:|---:|---:|
| 1 | idle | 3.422868 | 14.074732 | 4.111970 | 9.295936 | 2.715832 |
| 1 | active | 3.309884 | 57.624914 | 17.409949 | 52.959154 | 16.000305 |
| 2 | idle | 3.432880 | 15.852010 | 4.617700 | 11.036227 | 3.214860 |
| 2 | active | 3.341945 | 59.922637 | 17.930469 | 55.164714 | 16.506770 |
| 3 | idle | 3.435680 | 11.773529 | 3.426841 | 7.012555 | 2.041097 |
| 3 | active | 3.335018 | 54.700421 | 16.401835 | 50.055719 | 15.009129 |
| 4 | idle | 3.432416 | 12.133941 | 3.535103 | 7.361553 | 2.144715 |
| 4 | active | 3.311133 | 51.464834 | 15.542968 | 46.899721 | 14.164252 |
| 5 | idle | 3.428894 | 11.504793 | 3.355249 | 6.741132 | 1.965978 |
| 5 | active | 3.318758 | 52.201648 | 15.729271 | 47.627563 | 14.351019 |

### Paired baseline subtraction

For each pair:

`E_incremental = E_active - (P_idle × t_active)`

The preceding idle package power is applied over that pair's active bracket duration. This estimates incremental whole-package energy under the observed host conditions; it is not a direct measurement of energy attributable exclusively to BA instructions.

| Pair | Idle-equivalent package energy (J) | Active package energy (J) | Incremental package energy (J) | Incremental package power (W) | Incremental energy (mJ/step) |
|---:|---:|---:|---:|---:|---:|
| 1 | 13.610144 | 57.624914 | 44.014770 | 13.297979 | 11.003693 |
| 2 | 15.432099 | 59.922637 | 44.490538 | 13.312769 | 11.122635 |
| 3 | 11.428577 | 54.700421 | 43.271844 | 12.974994 | 10.817961 |
| 4 | 11.705196 | 51.464834 | 39.759638 | 12.007865 | 9.939909 |
| 5 | 11.135260 | 52.201648 | 41.066388 | 12.374022 | 10.266597 |

### Five-pair summary

SD is sample standard deviation (`n-1`); CV is descriptive and not a confidence interval.

| Metric | Result |
|---|---:|
| Mean incremental package energy per invocation | **42.520636 J** |
| Sample SD | 2.025785 J |
| CV | **4.764%** |
| Minimum–maximum | 39.759638–44.490538 J |
| Mean incremental package power | **12.793526 W** |
| Mean incremental package energy per 4,000-step run | **10.630159 mJ/step** |
| Mean raw active package energy | 55.182891 J |
| Mean raw active package power | 16.602898 W |
| Mean idle package power | 3.809373 W |
| Idle package power range | 3.355249–4.617700 W |
| Mean active RAPL bracket duration | 3.323348 s |
| Mean idle RAPL bracket duration | 3.430547 s |

The nested core domain produced a mean baseline-subtracted estimate of **42.508152 J** per invocation (sample SD 1.978748 J; CV 4.655%). It is reported separately and must not be added to package energy. The core counter is nested within package; the close estimates do not isolate an independent uncore energy domain.

### Interpretation and limits

- This is the first five-pair paired RAPL series for `allostasis.step` / `subthreshold` in the sustained benchmark harness. It is specific to the i5-12400F host, release example, 4,096 regions and 4,000 stateful iterations.
- Idle brackets averaged 3.431 s and active brackets 3.323 s. The RAPL bracket includes counter reads, process startup/teardown and shell orchestration; the Rust example's internal timer excludes fixture construction and wrapper overhead.
- Idle package power ranged from 3.355 W to 4.618 W. Pair-specific subtraction was used instead of a single global baseline.
- The raw active package-energy mean (55.183 J) is not the incremental estimate. The primary preliminary reference is **42.521 J** per invocation after paired baseline subtraction.
- The five incremental estimates had a descriptive CV of 4.764%. Five pairs are an initial host-specific baseline, not a confidence interval or universal energy constant.
- This profile remains subthreshold and must not be conflated with `adaptive-cycle`. The earlier timing harness established that this fixture does not cross the activation threshold or move the defended target. Similar energy estimates for the two profiles do not isolate adaptation overhead because the stimuli, thresholds and state trajectories differ.
- No GPU workload was dispatched. GPU energy, PCIe transfer, DRAM-only energy, wall-socket energy, per-process hardware attribution, per-mechanism RSS and complete BA runtime energy remain unmeasured.

This result closes the final planned case in the first five-profile mechanism-level energy matrix. All profiles remain separate records with their own fixtures and limitations.

## First mechanism-level energy matrix — target host — 2026-11-21

The table below summarizes the baseline-subtracted package estimates from the completed first matrix. Each estimate uses the mean of pair-specific differences, not the mean raw active energy. The energy-per-step column is the mean incremental estimate divided by 4,000 benchmark iterations.

| Mechanism/profile | Pairs | Mean incremental package energy (J/run) | SD (J) | CV | Mean incremental energy (mJ/step) |
|---|---:|---:|---:|---:|---:|
| `world.transport_signals` | 5 | 56.526628 | 3.484178 | 6.164% | 14.131657 |
| `signal_ecology.step` | 5 | 55.505991 | 2.907053 | 5.237% | 13.876498 |
| `homeostasis.step` | 5 | 46.226162 | 0.626407 | 1.355% | 11.556540 |
| `allostasis.step` / `subthreshold` | 5 | 42.520636 | 2.025785 | 4.764% | 10.630159 |
| `allostasis.step` / `adaptive-cycle` | 7 | 41.999389 | 2.341904 | 5.576% | 10.499847 |

### How to use this matrix

- Treat the values as **host-specific baseline-subtracted whole-package reference estimates**, not energy consumed exclusively by BA instructions.
- This is a first cost profile, not a strict efficiency ranking. Different mechanisms perform different work, maintain different state trajectories, and have different benchmark fixture dynamics.
- The RAPL brackets include process startup/teardown and counter-read/orchestration costs. Dividing by 4,000 normalizes each invocation for comparison, but does not yield a direct hardware energy counter for the internal Rust loop alone.
- The `core` domain is nested inside `package`; it is recorded separately and never added to package energy.
- Five to seven pairs provide useful initial repeatability evidence, not high-confidence population estimates. Repeat a case when host load changes, hardware/firmware changes, runtime code changes, or observed variation becomes too large.
- The two allostasis profiles are not an experiment that isolates the energy cost of adaptation. They use intentionally different stimulus and state-transition regimes; the close measured values do not prove the adaptation actuator has zero incremental cost.
- The matrix does not cover GPU execution, PCIe transfer, memory-controller energy, per-mechanism memory allocation, whole-runtime energy, or other machines.

**Next architectural use:** store these results as versioned cost-profile evidence with provenance (host fingerprint, code revision, benchmark profile, topology, iterations, RAPL domain, baseline method, raw pairs and uncertainty). The resource-selection layer should query and qualify that evidence, not treat the current means as immutable constants. Before any CPU/GPU placement policy is enabled, add real GPU workloads and synchronized transfer/synchronization/energy measurements, collect per-workload RSS/VRAM peaks, and validate the policy in shadow mode against observed outcomes.

## Allostasis subthreshold paired RAPL measurement — five-pair series — 2026-11-21

The target host measured the sustained `allostasis.step` workload using the explicit `subthreshold` profile, 4,096 regions and 4,000 iterations per active invocation. Five idle/active pairs were collected. The benchmark ran unprivileged; Intel RAPL package and nested core counters were read through privileged, read-only snapshots. Access was pre-authorized using `sudo -v` before the measurement loop.

### Raw measurements

Elapsed values include counter reads and shell orchestration. Power is the RAPL energy delta divided by the measured bracket duration.

| Pair | State | Elapsed (s) | Package energy (J) | Package power (W) | Core energy (J) | Core power (W) |
|---:|---|---:|---:|---:|---:|---:|
| 1 | idle | 3.422868 | 14.074732 | 4.111970 | 9.295936 | 2.715832 |
| 1 | active | 3.309884 | 57.624914 | 17.409949 | 52.959154 | 16.000305 |
| 2 | idle | 3.432880 | 15.852010 | 4.617700 | 11.036227 | 3.214860 |
| 2 | active | 3.341945 | 59.922637 | 17.930469 | 55.164714 | 16.506770 |
| 3 | idle | 3.435680 | 11.773529 | 3.426841 | 7.012555 | 2.041097 |
| 3 | active | 3.335018 | 54.700421 | 16.401835 | 50.055719 | 15.009129 |
| 4 | idle | 3.432416 | 12.133941 | 3.535103 | 7.361553 | 2.144715 |
| 4 | active | 3.311133 | 51.464834 | 15.542968 | 46.899721 | 14.164252 |
| 5 | idle | 3.428894 | 11.504793 | 3.355249 | 6.741132 | 1.965978 |
| 5 | active | 3.318758 | 52.201648 | 15.729271 | 47.627563 | 14.351019 |

### Paired baseline subtraction

For each pair:

`E_incremental = E_active - (P_idle × t_active)`

The preceding idle package power is applied over that pair's active bracket duration. This estimates incremental whole-package energy under the observed host conditions; it is not a direct measurement of energy attributable exclusively to BA instructions.

| Pair | Idle-equivalent package energy (J) | Active package energy (J) | Incremental package energy (J) | Incremental package power (W) | Incremental energy (mJ/step) |
|---:|---:|---:|---:|---:|---:|
| 1 | 13.610144 | 57.624914 | 44.014770 | 13.297979 | 11.003693 |
| 2 | 15.432099 | 59.922637 | 44.490538 | 13.312769 | 11.122635 |
| 3 | 11.428577 | 54.700421 | 43.271844 | 12.974994 | 10.817961 |
| 4 | 11.705196 | 51.464834 | 39.759638 | 12.007865 | 9.939909 |
| 5 | 11.135260 | 52.201648 | 41.066388 | 12.374022 | 10.266597 |

### Five-pair summary

SD is sample standard deviation (`n-1`); CV is descriptive and not a confidence interval.

| Metric | Result |
|---|---:|
| Mean incremental package energy per invocation | **42.520636 J** |
| Sample SD | 2.025785 J |
| CV | **4.764%** |
| Minimum–maximum | 39.759638–44.490538 J |
| Mean incremental package power | **12.793526 W** |
| Mean incremental package energy per 4,000-step run | **10.630159 mJ/step** |
| Mean raw active package energy | 55.182891 J |
| Mean raw active package power | 16.602898 W |
| Mean idle package power | 3.809373 W |
| Idle package power range | 3.355249–4.617700 W |
| Mean active RAPL bracket duration | 3.323348 s |
| Mean idle RAPL bracket duration | 3.430547 s |

The nested core domain produced a mean baseline-subtracted estimate of **42.508152 J** per invocation (sample SD 1.978748 J; CV 4.655%). It is reported separately and must not be added to package energy. The core counter is nested within package; the close estimates do not isolate an independent uncore energy domain.

### Interpretation and limits

- This is the first five-pair paired RAPL series for `allostasis.step` / `subthreshold` in the sustained benchmark harness. It is specific to the i5-12400F host, release example, 4,096 regions and 4,000 stateful iterations.
- Idle brackets averaged 3.431 s and active brackets 3.323 s. The RAPL bracket includes counter reads, process startup/teardown and shell orchestration; the Rust example's internal timer excludes fixture construction and wrapper overhead.
- Idle package power ranged from 3.355 W to 4.618 W. Pair-specific subtraction was used instead of a single global baseline.
- The raw active package-energy mean (55.183 J) is not the incremental estimate. The primary preliminary reference is **42.521 J** per invocation after paired baseline subtraction.
- The five incremental estimates had a descriptive CV of 4.764%. Five pairs are an initial host-specific baseline, not a confidence interval or universal energy constant.
- This profile remains subthreshold and must not be conflated with `adaptive-cycle`. The earlier timing harness established that this fixture does not cross the activation threshold or move the defended target. Similar energy estimates for the two profiles do not isolate adaptation overhead because the stimuli, thresholds and state trajectories differ.
- No GPU workload was dispatched. GPU energy, PCIe transfer, DRAM-only energy, wall-socket energy, per-process hardware attribution, per-mechanism RSS and complete BA runtime energy remain unmeasured.

This result closes the final planned case in the first five-profile mechanism-level energy matrix. All profiles remain separate records with their own fixtures and limitations.

## First mechanism-level energy matrix — target host — 2026-11-21

The table below summarizes the baseline-subtracted package estimates from the completed first matrix. Each estimate uses the mean of pair-specific differences, not the mean raw active energy. The energy-per-step column is the mean incremental estimate divided by 4,000 benchmark iterations.

| Mechanism/profile | Pairs | Mean incremental package energy (J/run) | SD (J) | CV | Mean incremental energy (mJ/step) |
|---|---:|---:|---:|---:|---:|
| `world.transport_signals` | 5 | 56.526628 | 3.484178 | 6.164% | 14.131657 |
| `signal_ecology.step` | 5 | 55.505991 | 2.907053 | 5.237% | 13.876498 |
| `homeostasis.step` | 5 | 46.226162 | 0.626407 | 1.355% | 11.556540 |
| `allostasis.step` / `subthreshold` | 5 | 42.520636 | 2.025785 | 4.764% | 10.630159 |
| `allostasis.step` / `adaptive-cycle` | 7 | 41.999389 | 2.341904 | 5.576% | 10.499847 |

### How to use this matrix

- Treat the values as **host-specific baseline-subtracted whole-package reference estimates**, not energy consumed exclusively by BA instructions.
- This is a first cost profile, not a strict efficiency ranking. Different mechanisms perform different work, maintain different state trajectories, and have different benchmark fixture dynamics.
- The RAPL brackets include process startup/teardown and counter-read/orchestration costs. Dividing by 4,000 normalizes each invocation for comparison, but does not yield a direct hardware energy counter for the internal Rust loop alone.
- The `core` domain is nested inside `package`; it is recorded separately and never added to package energy.
- Five to seven pairs provide useful initial repeatability evidence, not high-confidence population estimates. Repeat a case when host load changes, hardware/firmware changes, runtime code changes, or observed variation becomes too large.
- The two allostasis profiles are not an experiment that isolates the energy cost of adaptation. They use intentionally different stimulus and state-transition regimes; the close measured values do not prove the adaptation actuator has zero incremental cost.
- The matrix does not cover GPU execution, PCIe transfer, memory-controller energy, per-mechanism memory allocation, whole-runtime energy, or other machines.

**Next architectural use:** store these results as versioned cost-profile evidence with provenance (host fingerprint, code revision, benchmark profile, topology, iterations, RAPL domain, baseline method, raw pairs and uncertainty). The resource-selection layer should query and qualify that evidence, not treat the current means as immutable constants. Before any CPU/GPU placement policy is enabled, add real GPU workloads and synchronized transfer/synchronization/energy measurements, collect per-workload RSS/VRAM peaks, and validate the policy in shadow mode against observed outcomes.

