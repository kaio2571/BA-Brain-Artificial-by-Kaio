# Phase 5.3 — Temporal Resource Regulation

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Purpose

Temporal Resource Regulation prevents the BA's resource adaptation from being driven by observations that are stale, incomparable, replayed, too imprecise, or separated by an unsafe control interval.

The implementation separates two clocks because sample freshness and control integration have different semantics:

| Clock | BA purpose | Suspend behavior | Linux source |
|---|---|---|---|
| BOOTTIME | Age/freshness of telemetry | Includes suspend | `/proc/uptime` |
| MONOTONIC | Hysteresis persistence and allostatic `dt` | Excludes suspend | Rust `std::time::Instant` backend |

RTC/wall time is not used to calculate elapsed control time. It is not monotonic and may be adjusted.

## Temporal evidence chain

```text
Linux providers
    |
    | SampleTime { domain, ticks_ns, resolution_ns, sequence }
    v
Self-Model composition
    |
    | BOOTTIME reference + per-metric freshness policies
    v
Cgroup memory budget
    |
    | sequence guard (transactional)
    | current / hard-limit / soft-threshold assessments
    v
Allostatic resource feedback
    |
    | hard scarcity: immediate block
    | soft pressure: persistence / hysteresis
    | recovery: Scarcity -> Pressure -> Available
    v
AllostasisSystem
    |
    | MONOTONIC-derived dt
    | bounded interval; no catch-up after gaps
    | clock commit only if state transition succeeds
    v
AllostasisSystemReport
    |
    | clock provenance + dt + resource evidence
    v
Audit / evaluation
```

## Clock-domain contracts

### BOOTTIME for freshness

The Linux adapter reads:

- `/proc/uptime` for the BOOTTIME value;
- `/proc/sys/kernel/random/boot_id` for boot identity;
- `/proc/self/ns/time` for time-namespace identity;
- a process epoch token and a monotonically increasing sample sequence.

The `/proc/uptime` interface exposes centisecond precision. BA therefore declares a 10 ms resolution instead of claiming nanosecond precision. Ticks are still represented in nanoseconds so arithmetic and contracts have one unit; the resolution field communicates the actual granularity.

A sample from a different boot, time namespace, or process epoch is not comparable. A timestamp in the future, an unknown freshness policy, or a policy tighter than the clock's resolution fails closed.

### MONOTONIC for control

`LinuxActiveClock` uses Rust's Linux `Instant` backend, which maps to the monotonic clock. The adapter creates a process-scoped domain and measures the smallest positive interval observed during a bounded startup probe. This is an empirical observed resolution, not a claim about the hardware oscillator's theoretical resolution or a substitute for `clock_getres`.

The active clock is used by:

- `TemporalPressureRegulator` for persistence and recovery;
- `TemporalStepClock` for the allostatic `dt`;
- `AllostasisSystem::step_with_temporal_resource_feedback` for bounded integration.

A suspend-inclusive or unknown clock cannot drive active control. Excessive gaps are rejected; no catch-up integration is performed.

## Sequencing and replay

`SampleTime.sequence` is optional for generic providers. The Linux clock adapter emits a process-monotonic sequence. `TemporalSequenceGuard` validates a sample by stream key, expected clock domain and sequence.

The general API now includes:
- `observe_batch(batch, expected_domain)`: validates every timestamped observation as an independent provider/metric/scope/device stream.
- `observe_batches(batches, expected_domain)`: applies multiple provider batches as one transaction.
- Both APIs clone the guard and commit only if every timestamped observation passes. Missing sequence, replay, clock regression, malformed batch or domain mismatch leaves the original guard unchanged.
- Untimestamped observations are skipped by the sequence guard; they remain unusable to freshness-qualified consumers and must not be treated as fresh evidence.
- Callers must supply the expected `ClockDomain`; the guard never infers or silently trusts the sample's domain.

`SelfModelComposition::from_batches_with_sequence` is the composition boundary for providers that share one clock domain. It validates the composition first, applies sequence checks to every timestamped provider stream, and commits the caller's guard only after both operations succeed. The Linux `metabolic_probe` now uses this path for procfs, process/cgroup memory and hwmon batches. Providers in different clock domains must be qualified separately; their ticks are never compared or merged.

The cgroup resource path uses `advisory_cgroup_memory_budget_with_temporal_sequence`:

1. Derive and temporally qualify current usage, hard limit and soft threshold.
2. Clone the caller's sequence guard.
3. Validate each fresh contributing stream.
4. Commit the cloned guard only if every sequence check succeeds.
5. Mark the budget `sequence_qualified` only after successful validation.

The allostatic feedback function rejects budgets that are not sequence-qualified. The unsequenced and legacy builders cannot authorize adaptation.

Equal BOOTTIME ticks alone do not prove replay because two valid samples can fall inside the same 10 ms quantization window. The sequence counter disambiguates them.

## Freshness and fail-closed behavior

Freshness comparisons use a conservative age upper bound: nominal tick difference plus the maximum of the sample and reference clock resolutions. `TemporalAssessment::Fresh.age_ns` and `Stale.age_ns` report this upper bound, not the unadjusted tick difference. A sample close to its configured age limit is therefore rejected when clock quantization could place its true age beyond the limit.

The cgroup path uses independent policies for:

- `CgroupMemoryCurrent`;
- `CgroupMemoryLimit`;
- `CgroupMemoryHigh`.

Policies are supplied by the caller. Providers currently leave `freshness_limit_ms = None`; production windows must be selected from the real polling cadence, sensor behavior and acceptable control latency. No arbitrary universal default is imposed.

The allostatic gate requires fresh, sequence-qualified current usage and hard-limit evidence. Soft evidence must also be fresh before soft-pressure regulation is applied. A fresh hard scarcity diagnosis is retained even if soft evidence is unavailable.

## Hysteresis and recovery

`TemporalPressureRegulator` has explicit entry, exit and maximum-gap thresholds.

- Normal -> Pressure requires configured consecutive pressure samples.
- Pressure -> Normal requires configured consecutive normal samples.
- Scarcity from a hard-limit decision blocks adaptation immediately.
- Recovery from Scarcity first returns to Pressure; only subsequent normal samples restore Available.
- Unknown samples clear pending persistence and are never treated as Normal.
- Equal timestamps do not increment persistence.
- A long gap returns Unknown and clears pending persistence.

The regulator only emits a bounded resource state. It does not modify the host or execute adaptation.

## Atomic allostatic integration

`AllostasisSystem::step_with_temporal_resource_feedback` works on a cloned `TemporalStepClock`. It:

1. validates clock domain, suspend semantics, resolution, regression and maximum `dt`;
2. computes the candidate allostatic transition;
3. attaches temporal evidence to `AllostasisSystemReport`;
4. commits the candidate clock only after the transition succeeds.

If the allostatic transition fails, the clock baseline remains unchanged. A failed state update therefore does not consume elapsed time.

The report can retain:

- clock domain and epoch;
- current tick and observed resolution;
- elapsed `dt` in nanoseconds;
- suspend semantics;
- resource state and adaptation-rate scale;
- freshness assessment for current usage, hard limit and soft threshold;
- sequence-qualification status.

## Transactional caller-owned adaptive cycle

The module `temporal_adaptive_cycle.rs` provides `TemporalAdaptiveCycle` with two input APIs. The legacy `step` path uses the single-domain composition guard and the separate critical cgroup budget guard. The provider-specific `step_with_provider_evidence` path uses its own per-provider/metric/device sequence guard and the same independent cgroup budget guard. The pressure regulator and active step clock are shared, and switching APIs requires an explicit reset.

A caller supplies each cycle's provider batches, BOOTTIME freshness reference, MONOTONIC active reference, cgroup identity, explicit policy bundle and desired regional targets. The cycle performs:

1. sequence-qualified Self-Model composition;
2. freshness- and sequence-qualified cgroup budget derivation;
3. resource feedback and temporal hysteresis;
4. bounded active-time allostasis;
5. a report with provider, observation, budget, feedback and temporal evidence.

The entire transition is staged on cloned cycle and allostasis state. Neither state is committed if composition, freshness, sequence, feedback, clock or allostatic validation fails. Tests exercise a successful integrated transition, replay rejection, suspend-semantics rejection and rollback after a downstream allostasis error.

The high-level API is still caller-owned: it does not create a daemon, choose a polling cadence, invent freshness thresholds, schedule itself or write to the operating system. The caller must preserve the cycle instance and provide calibrated policies on each call.

## Multi-provider evidence convergence into Allostasis

The provider-specific evidence and Self-Model budget contracts from the separate #113/#114 development line are now connected to the caller-owned temporal cycle through an additive API in the convergence branch / PR #138.

The existing `TemporalAdaptiveCycle::step` single-domain batch API remains available. The new `TemporalAdaptiveCycle::step_with_provider_evidence` accepts a `BodySnapshot`, a `TemporalEvidenceConfiguration`, the existing cgroup and active-clock references, and an explicit provider-cycle policy. It does not collect telemetry or infer any clock, freshness window, polling cadence or resource threshold.

### Independent provider clocks

`TemporalEvidenceConfiguration` binds each provider ID to its own clock source and epoch, and each provider/metric pair to a caller-supplied `FreshnessPolicy`. Provider observations retain their own `sampled_at`; neither `BodySnapshot::collected_at` nor `TelemetryBatch::captured_at` is substituted for the observation timestamp.

Each provider clock reference used for freshness must declare `SuspendSemantics::IncludesSuspend`. This is the configuration boundary for BOOTTIME-like freshness. Active cycle integration continues to use the separate suspend-excluding MONOTONIC reference. Provider sequence state is retained independently from the cgroup sequence guard and from the legacy single-domain composition guard.

The temporal evidence result preserves provider success/failure reports, original observation payloads, freshness assessments and sequence assessments. The existing Self-Model join from #114 requires the exact provider, metric, scope, device and sampled timestamp to match, and also verifies that the evidence still refers to the original observation payload. Only Fresh + Qualified inputs contribute to the advisory CPU/RAM budget.

### Explicit CPU and RAM eligibility

`TemporalMetabolicEligibilityPolicy` requires an explicit choice for each dimension:

| Requirement | Behavior |
|---|---|
| `Advisory` | The qualified value is reported, but its absence or amount does not independently gate adaptation. |
| `Required { minimum_fraction }` for CPU | The CPU headroom fraction must be present and meet the caller's minimum. |
| `Required { device_id, minimum_bytes }` for memory | A qualified memory domain must meet the caller's byte minimum. |

The CPU fraction and RAM bytes remain separate quantities. A required memory dimension with a concrete `device_id` selects that domain explicitly. With `device_id: None`, only one uniquely qualified memory domain can satisfy the requirement; multiple domains are not summed or treated as interchangeable.

The current v1 policy is intentionally a binary eligibility gate. When every required dimension is satisfied, the metabolic gate contributes a scale of 1.0; when a required dimension is missing, stale, replayed, ambiguous or below its minimum, it contributes 0.0. No uncalibrated formula converts CPU percentage and RAM bytes into a continuous adaptation multiplier. A future continuous policy would require measured calibration and its own validation.

### Cgroup priority and transactional state

The task-cgroup budget continues to be derived and qualified through the existing cgroup-specific path. Host-wide CPU/RAM headroom cannot increase or cancel the cgroup feedback scale:

`effective_scale = min(cgroup_scale, metabolic_eligibility_scale)`

A cgroup hard scarcity or cgroup Unknown decision is preserved as-is. When the cgroup decision is Available or Pressure but a required global metabolic dimension is ineligible, the effective feedback is marked `Unknown(MetabolicBudgetIneligible)` and adaptation is blocked. This reason is distinct from cgroup scarcity and from missing cgroup evidence.

The provider sequence guard, cgroup budget guard, pressure regulator, active step clock and Allostasis state are staged. A failed downstream allostatic transition commits none of these candidates. The successful report retains the evidence configuration and policy, provider evidence, qualified metabolic budget, per-dimension eligibility, original cgroup feedback, effective feedback and effective scale.

A cycle instance also records which input API has been used. Switching between the legacy single-domain batch API and the provider-specific evidence API requires an explicit `TemporalAdaptiveCycle::reset`, preventing one API from silently bypassing the other API's sequence history. Reset establishes a new active-clock baseline and clears temporal guards and hysteresis; it does not mutate the external Allostasis model.

### Verification scope of the convergence increment

The integration tests cover independent CPU/RAM/cgroup clock domains in one cycle, missing CPU freshness policy, RAM-domain ambiguity and explicit domain selection, preservation of cgroup soft-pressure scaling, cgroup hard scarcity despite adequate global headroom, downstream rollback and the reset requirement when switching APIs. The provider-evidence module retains the existing provider-level fixtures for stale/future samples, epoch mismatch, replay, missing sequence, invalid batches and per-provider stream identity.

These are deterministic software-level contracts. They do not establish a calibrated continuous resource-to-adaptation model, autonomous scheduling, production cadence, load endurance, or new physical host behavior. The existing physical observations recorded elsewhere in this document remain separate and are not evidence that this new convergence path has run on Zyphon.

## Caller-side cycle shape

The intended call order is:

```rust
// Persistent across cycles:
let mut sequence_guard = TemporalSequenceGuard::default();
let mut pressure_regulator = TemporalPressureRegulator::default();
let active_clock = LinuxActiveClock::new()?;
let mut step_clock = TemporalStepClock::default();

// Initialize the active-time baseline once:
step_clock.reset(&active_clock.reference())?;

// Each cycle:
let freshness_reference = boottime_reference()?;
let budget = advisory_cgroup_memory_budget_with_temporal_sequence(
    &composition,
    cgroup_device_id,
    &metabolic_policy,
    &freshness_reference,
    &cgroup_freshness_policy,
    &mut sequence_guard,
)?;

let active_reference = active_clock.reference();
let feedback = allostatic_resource_feedback_with_hysteresis(
    &budget,
    &resource_feedback_policy,
    &mut pressure_regulator,
    &active_reference,
    hysteresis_policy,
)?;

let report = allostasis.step_with_temporal_resource_feedback(
    &mut step_clock,
    &active_reference,
    temporal_step_policy,
    &desired_targets,
    &feedback,
)?;
```

This is the intended caller-side sequence, not an autonomous daemon. The caller must retain the guard, regulator, active clock and step clock across cycles, handle each error type, and configure freshness/hysteresis policies for the actual runtime cadence.

## Current validation and remaining work

The temporal implementation originated in the historical PR #62 and was selectively ported to [PR #70](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/70), branch `feature/ba-temporal-resource-regulation-v1-mainline`, directly on top of the `main` snapshot `a48c38292626304a2587ad3e1a07b7cf6b2a398c`.

The port preserves the temporal code while retaining the benchmark-provenance and execution-cost modules already present in `main`. README, the BA Core integration manifest, canonical implementation status and roadmap remain in the separate documentation consolidation PR #67 to avoid competing edits.

The freshness assessment reports a conservative age upper bound: nominal tick difference plus the maximum of the sample and reference clock resolutions. Tests cover the exact policy boundary, a sample one nanosecond beyond that boundary, and equal quantized ticks.

**CI on the current PR HEAD:** commit `645ff0df64087b1dc1fbae2ae165368f03a8ad47` passed BA Core workflow run [`45166011427`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45166011427) and License Policy run [`45166011606`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45166011606). The BA Core run completed successfully on both Rust 1.75.0 and stable, including the temporal script syntax check, rustfmt, Clippy and `cargo test --all-targets`.

**Read-only host validation completed on 2026-11-23:** `scripts/ba_temporal_host_validation.sh` ran in a detached worktree at commit `645ff0df64087b1dc1fbae2ae165368f03a8ad47` on the target Arch Linux host.

Host/runtime identity reported by the script:

- Kernel: `Linux 7.3.4-arch1-2 x86_64`.
- Rust: `rustc 1.100.0`; Cargo: `1.100.0`.
- cgroup filesystem: cgroup v2 (`cgroup2fs`).
- The process was in `/user.slice/user-1000.slice/user@1000.service/app.slice/flatpak-session-helper.service`.
- BOOTTIME boot ID and time-namespace identity were successfully read and used in the provider clock identity.

Test execution on this host:

- 232 BA Core library tests passed; 0 failed.
- 4 `energy_benchmark` example tests passed; 0 failed.
- The `metabolic_probe`, `energy_benchmark` and `scaling_benchmark` example test targets compiled and ran.
- The live read-only probe composed 38 observations from three providers: procfs (18), process/cgroup memory (10) and hwmon (10).

The live snapshot demonstrated that the providers can obtain and preserve distinct host observations. Examples from this single snapshot included system CPU utilization of approximately 0.116, host RAM capacity of 16,580,853,760 bytes, and CPU package temperature of 48 °C. The reported AMD GPU sensors showed 53 °C edge, 55 °C junction and 62 °C memory temperature. These are point-in-time sensor readings, not thermal stability or performance benchmarks.

**Important qualification — the resource budget correctly remained unavailable:**

- The process cgroup reported `memory.max = max` and `memory.high = max`; no finite delegated memory ceiling was available in this run.
- `MemoryAvailable` was reported as an estimate with confidence `0.0` and method `MemAvailable; kernel estimate, confidence not calibrated`.
- Process RSS was also explicitly estimated with confidence `0.0`.
- The probe therefore printed `Policy not supplied: no resource budget was calculated.`

This is the expected fail-closed result. Successful telemetry collection does not make an uncalibrated estimate eligible to release adaptation headroom, and an unbounded cgroup is not converted into a fabricated finite budget.

The script ended with: `Validation completed. No cgroup, scheduler, firmware or hardware settings were written.` The build created untracked `ba_core/Cargo.lock` and `ba_core/target/` inside the detached validation worktree. Those are local build outputs, not source changes to commit. The original checkout was not the validation worktree.

### Sustained-cycle validation

The sustained-cycle suite was introduced in commit `91b656009617499c113e392e6369e94b06b54b86`, formatted and validated in `267ac40dc140a0db53b841a80fd7a0d52d135329`, then expanded for provider loss and hard-limit overage in `abc2f9cc0cedd847e92d69bc7cdba5057c73674f`. The tests use controlled, sequenced telemetry fixtures but invoke the real `TemporalAdaptiveCycle`, Self-Model composition, cgroup budget qualification, resource feedback, hysteresis and allostatic transition path. They do not write to or depend on the host cgroup hierarchy.

The eight-cycle progression verifies:

1. Normal resource state is accepted.
2. The first pressure observation does not bypass a two-sample entry threshold.
3. A downstream allostasis error rolls back the sequence guards and pending hysteresis; retrying the exact same provider sequence succeeds.
4. The second consecutive pressure observation enters Pressure.
5. A hard-limit overage enters Scarcity immediately even though the configured scarcity entry count is larger. The fixture reports current usage of 1088 MiB against a 1024 MiB hard limit; the test verifies the 64 MiB overage and adaptation scale `0.0`.
6. The first healthy recovery observation does not release Scarcity.
7. The second recovery observation moves Scarcity only to Pressure.
8. Two consecutive normal observations are required to return to Available.

A separate stale-evidence test first establishes Pressure, then marks the soft-threshold observation stale. The cycle emits `Unknown(TemporalEvidenceUnavailable)` with adaptation scale `0.0`, while the regulator retains its last stable Pressure state. Two subsequent fresh normal observations are required to recover to Available.

A provider-loss test keeps procfs telemetry alive while removing the cgroup provider. The cycle preserves the one remaining provider observation but reports the critical cgroup evidence as Unknown, emits `Unknown(TemporalEvidenceUnavailable)` with scale `0.0`, and returns to Available only after qualified cgroup evidence is supplied again.

**CI for the expanded code commit:** BA Core run [`45168454455`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45168454455) and License Policy run [`45168454412`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45168454412) both completed successfully. Rust 1.75.0 and stable each passed script syntax, rustfmt, Clippy and `cargo test --all-targets`; each reported 235 library tests and 4 energy-benchmark example tests passing.

These are deterministic integration tests using synthetic finite cgroup observations. They demonstrate the transition contracts, hard-limit overage handling, missing-provider behavior and transactional state handling, but do not constitute a live test under a real finite cgroup, a load/stress test, or validation of a production polling cadence.

### Epoch reset, repeated uncertainty and long-run validation

The next resilience suite was added and validated in commit `7f8b23cb0e2fe014a89ed2ce446a0329d7c5a8be`.

- **Epoch/process restart simulation:** after a first accepted cycle, the fixture changes both BOOTTIME and MONOTONIC domain epochs, restarts ticks and provider sequences at one, and tries to reuse the old cycle. The old cycle rejects the changed active-clock identity. The rejection leaves the allostasis model and stable regulator state unchanged. An explicit `TemporalAdaptiveCycle::reset` establishes the new active baseline, clears temporal sequence guards/regulator history, and allows the new epoch to begin. Reset does not mutate the external allostasis model.
- **Repeated uncertainty:** five consecutive cycles omit the cgroup provider while procfs remains present. Each emits Unknown with adaptation scale `0.0`; none increments the pending recovery count. After cgroup evidence returns, three fresh normal samples are still required to leave Pressure under the configured three-sample recovery policy.
- **Long-run deterministic cycle:** 256 consecutive normal cycles execute through the integrated cycle path. Each keeps a 100 ms active-time step, four sequence-qualified observations and an Available feedback decision; target, adaptation reserve and allostatic load remain finite throughout.

**CI for commit `7f8b23c`:** BA Core run [`45169844551`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45169844551) and License Policy run [`45169844598`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45169844598) both completed successfully. Rust 1.75.0 and stable each passed script syntax, rustfmt, Clippy and `cargo test --all-targets`; each reported 238 library tests and 4 energy-benchmark example tests passing.

These are deterministic software-level epoch/sequence simulations and a bounded 256-cycle integration test. **At the time this subsection's tests were completed**, they did not establish actual behavior across a physical suspend/resume, reboot or process restart on the host, and did not constitute stress testing under sustained hardware load. The physical suspend/resume behavior was tested subsequently; see the result below.

### Physical suspend/resume probe

A manual, read-only probe is now available as `ba_core/examples/temporal_suspend_probe.rs`. Run it from the repository root:

```bash
cargo run --manifest-path ba_core/Cargo.toml --release --example temporal_suspend_probe
```

Keep the process running at its prompt, suspend the computer manually through the normal desktop/system interface, resume it, and then press Enter in the same terminal. Do not close the terminal or terminate the process between the two readings.

The probe records BOOTTIME and the existing `LinuxActiveClock` (MONOTONIC) before and after the operator-controlled suspend/resume interval. It reports:

- `boottime_delta_ns`: elapsed time including suspend;
- `monotonic_delta_ns`: elapsed active time excluding suspend;
- `boottime_minus_monotonic_ns`: observed difference;
- `resolution_margin_ns`: sum of the declared endpoint resolutions;
- `conservative_excess_lower_bound_ns`: observed difference after subtracting that margin.

A positive lower bound is evidence that BOOTTIME advanced by more than MONOTONIC beyond the declared resolution margin, consistent with the expected Linux suspend semantics. A zero lower bound is inconclusive; check that the system actually suspended and repeat with a longer interval. The probe does not initiate suspend, alter power settings, require root, or write cgroup/scheduler/firmware/hardware configuration.

A separate unit test also verifies that two independently created `LinuxActiveClock` instances receive distinct clock-domain epochs.


**Physical suspend/resume result — target Linux host, 2026-11-23:** the probe was executed successfully in one process. The operator-controlled interval produced the following readings:

| Field | Measured value |
|---|---:|
| `boottime_delta_ns` | `645120000000` ns (645.120 s) |
| `monotonic_delta_ns` | `150758526719` ns (150.758526719 s) |
| `boottime_minus_monotonic_ns` | `494361473281` ns (494.361473281 s) |
| `resolution_margin_ns` | `20000042` ns (0.020000042 s) |
| `conservative_excess_lower_bound_ns` | `494341473239` ns (494.341473239 s) |

The reported assessment was `suspend-inclusive excess detected beyond declared resolution margin`. Both BOOTTIME and active-clock domain identifiers were identical before and after the interval; the active-clock identity retained `instance-1` and the same process epoch. The process therefore survived the operator-controlled suspend/resume interval and completed its second reading in the same clock domains.

This single physical run is strong host-level evidence for the expected distinction: BOOTTIME advanced by 645.120 s, whereas MONOTONIC advanced by 150.758526719 s. Their measured difference was approximately **8 min 14.361 s**; after subtracting the declared endpoint-resolution margin, the conservative lower bound remained approximately **8 min 14.341 s**. This difference is the suspend-inclusive excess inferred from the two clocks, **not an independently measured exact sleep duration**. The total BOOTTIME interval was approximately 10 min 45.120 s and the MONOTONIC interval approximately 2 min 30.759 s.

The probe reported that no host settings were written. This validates the suspend semantics on this target host for this run; it does not by itself validate reboot, process restart, time-namespace changes, cgroup enforcement, long-duration stress, or runtime scheduling.

Still pending before treating Phase 5.3 as runtime-ready:

- repeat the read-only host validation across multiple runs and operational load conditions;
- validate finite cgroup behavior using an already-delegated finite cgroup, when available, without modifying the global cgroup hierarchy or imposing limits;
- validate boot-ID change and time-namespace transition on the target hardware; distinguish these kernel identity transitions from the already validated sequential process-epoch renewal;
- choose and calibrate freshness windows per metric/provider from measured provider cadence, sensor behavior and acceptable control latency;
- add load/stress and property-style coverage for provider churn, long-term sequence behavior under failures, memory/CPU exhaustion boundaries and recovery;
- connect the cycle to the eventual BA runtime scheduler only after cadence, persistence and safety policies are explicitly defined.

The historical PR #62 remains open for traceability and is marked as superseded by PR #70. PR #70 remains a draft and has not been merged. The temporal implementation is advisory and caller-owned: it does not create an autonomous runtime loop and does not write cgroup, scheduler, quota, firmware or hardware settings.


### Cross-process clock-epoch probe

The example `ba_core/examples/temporal_process_epoch_probe.rs` provides a read-only check of process-scoped clock identity:

```bash
cargo run --manifest-path ba_core/Cargo.toml --release --example temporal_process_epoch_probe
```

The parent process launches the same executable once as a child. Each process independently obtains a BOOTTIME sample and creates a `LinuxActiveClock`. The parent verifies that both processes share the same kernel boot ID and time-namespace identity, while the BOOTTIME process epoch and MONOTONIC domain are distinct. It also checks that BOOTTIME did not regress between the two observations. No persistent files, namespace changes, cgroup settings, power settings or hardware settings are written.

**Physical host execution completed on 2026-11-23:** the probe successfully spawned a child process and verified:
- distinct parent/child PIDs;
- identical kernel boot ID and time-namespace identity;
- distinct BOOTTIME process-scoped domains;
- distinct MONOTONIC process-scoped domains;
- BOOTTIME did not regress between parent and child observations;
- both process-local BOOTTIME sequence counters started at `1`, as expected for independent process-local counters.

The probe emitted `assessment=distinct_process_epochs_confirmed_same_boot_and_time_namespace` and completed without writing host settings. The exact boot UUID and process-specific epoch tokens are intentionally not copied into this persistent report. Equal sequence values do not imply replay here: the streams belong to different process-qualified clock domains.

This validates simultaneous cross-process epoch separation on the target host. It is not a reboot test and not a restart of the same PID; it does not validate boot-ID rotation, time-namespace transitions, or persistence/restoration of higher-level BA state across process termination.


**CI do exemplo cross-process:** o commit de código corrigido `32cf892347c21fe47295e742a6233ab23bd6d824` passou BA Core [run 45173226728](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45173226728) e License Policy [run 45173226726](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45173226726). Rust 1.75.0 e stable passaram rustfmt, Clippy e `cargo test --all-targets`; cada toolchain registrou 239 testes da biblioteca e 4 testes do exemplo `energy_benchmark` aprovados. A compilação/validação CI do novo exemplo está aprovada; a execução manual no host alvo ainda é necessária para confirmar os valores físicos observados.


### Sequential process-restart clock probe

The example `ba_core/examples/temporal_process_restart_probe.rs` tests clock identity across two separate executable invocations. Run both commands from the repository root, using the same snapshot path:

First invocation — capture the current process identity and let the command exit completely:

```bash
cargo run --manifest-path ba_core/Cargo.toml --release --example temporal_process_restart_probe -- capture /tmp/ba-process-epoch.snapshot
```

Second invocation — this starts a new process and verifies the saved identity:

```bash
cargo run --manifest-path ba_core/Cargo.toml --release --example temporal_process_restart_probe -- verify /tmp/ba-process-epoch.snapshot
```

Capture uses exclusive file creation and mode `0600`; an existing file is never overwritten. After a successful verification, the snapshot is removed. If capture reports that the path already exists, inspect any leftover snapshot before deciding whether to remove it and retry. A failed verification leaves the snapshot available for diagnosis.

Verification requires the same boot ID/time-namespace prefix, a different BOOTTIME process domain, a different MONOTONIC domain, and non-regressing BOOTTIME ticks. The process-local sequence is expected to restart independently. **Physical sequential execution completed on 2026-11-23:** the first invocation captured the state and exited with PID `31117`; the second invocation ran with PID `31279`. Verification confirmed:
- the same kernel boot ID and time-namespace identity across invocations;
- a different BOOTTIME process-scoped domain;
- a different MONOTONIC process-scoped domain;
- the process-local BOOTTIME sequence began at `1` in both executions;
- BOOTTIME advanced by `11,390,000,000` ns (11.39 s) and did not regress;
- the snapshot was removed after successful verification.

The probe emitted `assessment=sequential_process_epoch_change_confirmed_same_boot_and_time_namespace` and `snapshot_cleanup=removed`; neither invocation wrote host settings. Equal local sequence values are expected because the sequence counter is process-local and the domains differ. The snapshot used mode `0600`.

This validates clock-epoch renewal across two separate process invocations on the target host. It does not restore or test higher-level BA runtime state, and it is not a reboot or time-namespace-transition test.


**CI do probe sequencial:** após o ajuste de formatação, o commit de código `8799c39690c6fce4a71ca8d4007372f1cc7394fe` passou BA Core [run 45173931493](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45173931493) e License Policy [run 45173931637](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45173931637). Rust 1.75.0 e stable passaram rustfmt, Clippy e `cargo test --all-targets`; cada toolchain registrou 239 testes da biblioteca e 4 testes do exemplo `energy_benchmark` aprovados. A validação CI confirma formatação, lint e compilação/testes dos targets. A execução física sequencial foi concluída posteriormente em 2026-11-23 e está registrada acima.


## Read-only host validation: provider evidence through Allostasis

The example `ba_core/examples/temporal_provider_cycle_probe.rs` executes one real Linux `BodySurvey` snapshot through `TemporalAdaptiveCycle::step_with_provider_evidence`. It is a one-shot diagnostic, not a daemon, scheduler, stress test or production policy.

The probe uses two existing query-only providers:

- `linux-procfs-v1`: aggregate CPU counters and host RAM metrics. The provider must take two samples to calculate CPU utilization. The probe's required `cpu-sample-interval-ms` argument only separates those two readings; it is not a recommended production cadence.
- `linux-process-cgroup-memory-v1`: process RSS and the visible current-process cgroup-v2 memory observations (`memory.current`, effective `memory.max` and `memory.high`). It does not create, configure or modify a cgroup.

The conservative `MemoryUsed` observation is now emitted by the procfs provider as `MemTotal - MemFree`. It is treated as a measured non-free footprint and intentionally includes reclaimable cache. `MemAvailable` remains a separate kernel estimate with uncalibrated confidence `0.0`; it is not substituted for `MemoryUsed` or used to qualify the RAM budget.

Provider observations retain the BOOTTIME sample clock, boot/time-namespace/process epoch and sequence. The probe creates an explicit BOOTTIME freshness reference for each provider identity, attaches a separate policy to each required provider/metric pair, and uses `LinuxActiveClock` (MONOTONIC) only for the allostatic `dt`. The integration route remains caller-owned.

The probe's `AllostasisSystem` contains one synthetic in-memory region whose target is advanced only inside the diagnostic process. It is not connected to a host actuator and cannot change operating-system resource settings. The result prints the actual provider reports, per-observation freshness and sequence status, CPU/RAM eligibility, cgroup state, effective scale, active `dt` and in-memory target transition.

### Invocation

Run from the repository root, without `sudo`. All policy values are required; the example does not invent resource thresholds, freshness windows or hysteresis:

```bash
cargo run --manifest-path ba_core/Cargo.toml --release --example temporal_provider_cycle_probe -- --help
```

The following explicit argument set reproduces the bounded diagnostic policy used in the deterministic convergence fixtures. **It is an initial host-probe configuration only, not a calibrated or production policy:**

```bash
cargo run --manifest-path ba_core/Cargo.toml --release --example temporal_provider_cycle_probe -- \
  1000 0.10 0.50 \
  536870912 536870912 0.70 \
  0.20 268435456 \
  67108864 268435456 5000 \
  1 1 2 2 1000 1000 500
```

Argument order:

1. Provider freshness maximum age in milliseconds.
2. CPU reserve fraction and maximum evolutionary CPU fraction.
3. RAM reserve bytes and maximum evolutionary RAM budget bytes.
4. Minimum estimated-value confidence.
5. Required CPU headroom fraction and required RAM headroom bytes.
6. Cgroup hard-scarcity threshold bytes, soft-pressure threshold bytes and pressure scale in basis points.
7. Hysteresis entry/exit sample counts: Pressure entry, Scarcity entry, Pressure exit and Scarcity exit.
8. Maximum hysteresis gap in milliseconds, maximum allostatic step in milliseconds, and procfs CPU sample interval in milliseconds.

### Interpreting the result

- CPU, `MemoryUsed` and `MemoryCapacity` must each show the expected provider, a `Fresh` temporal assessment and a `Qualified` sequence before the corresponding Self-Model budget can contribute.
- If `memory.max` is unbounded in the visible cgroup hierarchy, `HardLimitUnbounded` / `Unknown` and adaptation scale `0.0` are the intended fail-closed behavior. That result still exercises the provider-specific cycle, but it does not demonstrate a finite-cgroup pressure transition.
- If a required CPU/RAM input is stale, missing, ambiguous or below its explicit minimum, the metabolic eligibility gate blocks adaptation. That is a safe diagnostic result, not permission to replace the missing value with a host-wide estimate.
- A successful process exit proves that one read-only physical snapshot traversed the integrated software path. It does not prove autonomous cadence, long-run stability, production calibration, repeated recovery behavior or host actuation.

**CI for the probe and conservative MemoryUsed provider:** HEAD `d6a78f79e748b85dee7b64baf10be4dfd15d5b43`; BA Core [run 45901034747](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45901034747) and License Policy [run 45901034816](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45901034816) passed. Rust 1.75.0 and stable each passed script syntax, rustfmt, Clippy and `cargo test --all-targets`, with 281 library tests + 4 example tests and no failures.

**Physical Zyphon result:** completed on 2026-11-26; see the dedicated evidence section at the end of this document. The result is one read-only execution and does not establish finite-cgroup pressure/recovery or runtime readiness.

### Hosted Linux live-provider smoke and diagnostic-cause preservation

**CI for the integrated read-only probe on HEAD `629f2ff5946aec8e8e90a4986a75fcd687bc336f`:** BA Core [run 45901437962](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45901437962) and License Policy [run 45901437961](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45901437961) passed. Both Rust 1.75.0 and stable passed script syntax, rustfmt, Clippy, `cargo test --all-targets` and the PR-scoped live-provider probe; each toolchain passed 282 library tests + 4 example tests.

The Linux CI probe collected real provider data on the hosted Ubuntu runner:

- `linux-procfs-v1` and `linux-process-cgroup-memory-v1` both reported `Available`.
- CPU utilization and the `MemoryUsed`/`MemoryCapacity` pair were `Fresh` and `Qualified` against their provider/epoch/metric policies.
- The Self-Model reported CPU headroom `0.5` and RAM budget `536870912` bytes (512 MiB) under the explicit diagnostic policy.
- The runner's cgroup reported current usage, but both effective `memory.max` and `memory.high` were `Unbounded`.
- The allostatic feedback therefore remained `Unknown(HardLimitUnbounded)` with effective adaptation scale `0.0`; the in-memory diagnostic region did not move. This is the expected fail-closed result for a process without a finite hard cgroup limit.
- The output ended with `host_mutations=none` and `probe_result=completed`.

A diagnostic issue was found during this smoke: the hysteresis adapter previously collapsed specific immediate Unknown causes (such as `HardLimitUnbounded`) into `TemporalEvidenceUnavailable`. The implementation now preserves the original immediate Unknown reason across hysteresis and includes regression test `hysteresis_preserves_unbounded_hard_limit_reason`. Uncertainty originating later from the temporal regulator still uses the generic temporal reason. The adaptation scale remains zero in either case.

This is a **live-provider software smoke on a hosted Linux CI runner**, not a physical Zyphon test and not proof of a finite-cgroup pressure/recovery transition or long-running runtime validation. The subsequent Zyphon physical execution is recorded below.

## Physical Zyphon validation — 2026-11-26

**Status: completed for the one-shot read-only provider-specific integration probe.** The operator executed the Release example from an isolated worktree at exact HEAD `a5e3802b3a3a0e61dfb4f8697fe645c8d886683f`. Compilation and execution completed successfully.

Observed results:

- Providers `linux-procfs-v1` and `linux-process-cgroup-memory-v1` were both `Available`; 19 procfs metrics and 10 process/cgroup metrics were reported in two provider batches.
- The cycle consumed 29 observations; all 29 reported sequences were qualified.
- System CPU utilization was measured at `0.05245901639344262`. The qualified CPU headroom budget was `0.5`, satisfying the explicit minimum `0.2`.
- `MemoryCapacity` was `16580853760` bytes and `MemoryUsed` was `13917237248` bytes. The qualified RAM headroom budget was `536870912` bytes, satisfying the explicit minimum `268435456` bytes.
- Cgroup current usage was `776265728` bytes. The visible hard limit (`memory.max`) and soft threshold (`memory.high`) were both `Unbounded`.
- The cgroup and effective decisions remained `Unknown(HardLimitUnbounded)`, with adaptation scale `0`.
- The in-memory Allostasis diagnostic region remained unchanged (`target_before=0`, `target_after=0`); `active_dt_ns=1886538`.
- Final markers: `cycle_provider_count=2`, `cycle_observation_count=29`, `cycle_qualified_sequence_count=29`, `host_mutations=none`, `probe_result=completed`.

This confirms that real Zyphon provider observations traversed provider-specific temporal qualification, Self-Model CPU/RAM budgeting, the independent cgroup gate and the Allostasis step, while preserving fail-closed behavior when no finite cgroup hard limit was visible.

**Evidence boundary:** this was one read-only execution. The terminal output was supplied by the operator; no separate on-host log artifact or hash was captured in this record. The result does not demonstrate finite-cgroup pressure/recovery, sustained multi-cycle behavior, autonomous cadence, host actuation, runtime persistence or causal adaptation benefit. The Allostasis region was an in-memory diagnostic fixture, not a host actuator.

The physical execution requirement for this probe is now complete. Independent review of #70/#138, repeated temporal/environmental validation and promotion remain pending. This result does not make Phase 5.3 runtime-ready and does not change `main`.

**CI on the exact final PR #138 HEAD `a5e3802b3a3a0e61dfb4f8697fe645c8d886683f`:** BA Core [run 45901548076](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45901548076) passed on Rust stable and 1.75.0, including formatting, lint, tests and the read-only Linux provider/allostatic probe; License Policy [run 45901548010](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45901548010) passed.

