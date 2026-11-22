# BA Phase 5.1 — Self-Model and Metabolic Model v1

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

## Purpose

Phase 5.1 establishes a conservative, read-only foundation for BA to represent observable host conditions and derive advisory resource ceilings for optional work. It is a prerequisite for later sleep-cycle orchestration and isolated evolutionary experiments; it does not implement either capability.

The implementation is deliberately split:
- `hardware_telemetry` defines typed observations, units, scopes, status, provider provenance and validation.
- Linux telemetry providers collect selected read-only observations from procfs and hwmon.
- `metabolic_model` validates provider telemetry batches, preserves each source snapshot, composes observations without collapsing provenance, and derives an advisory CPU/RAM budget when evidence is sufficiently qualified.
- `execution_cost` remains a separate historical benchmark-evidence catalogue. RAPL package energy is not live process energy and is not attributed exclusively to BA.

## Implemented in this phase

### SelfModelSnapshot

`SelfModelSnapshot::from_telemetry` accepts only a `TelemetryBatch` that passes the existing telemetry contract. It preserves:
- provider identity;
- monotonic clock domain and capture tick;
- metric identity and unit;
- measured/estimated/unavailable/stale status;
- device and scope;
- sample timestamp and estimation metadata.

Missing, stale, permission-denied, unsupported or faulted measurements are not converted to zero. The snapshot does not invent aggregate GPU, storage, temperature or interconnect values.

### Cross-provider SelfModelComposition

`SelfModelComposition::from_snapshots` and `from_batches` combine validated provider snapshots while retaining each source's provider identity, capture tick and monotonic clock domain. The composition deliberately has no synthetic global timestamp: monotonic ticks from different providers are not compared or treated as synchronized.

Composition rejects duplicate provider identities, mismatches between a snapshot's provider identity and its observation provenance, and duplicate `(metric, scope, device_id)` identities across providers. It does not sum, average, select a winner, or otherwise aggregate conflicting observations. Callers retrieve observations by their full semantic identity through `find`.

The Linux probe now composes the available procfs, process/cgroup and hwmon snapshots after printing each provider independently. A provider failure remains visible as a missing source; it is not replaced with a fabricated observation.

### Advisory metabolic budget

`MetabolicBudgetPolicy` requires explicit caller-supplied limits:
- system CPU reserve fraction;
- maximum evolutionary CPU fraction of total system capacity;
- RAM reserve in bytes;
- maximum evolutionary RAM in bytes;
- minimum confidence for estimated observations.

The derived CPU ceiling is bounded by observed system CPU headroom after the configured reserve. It is a fraction of total host CPU capacity, not a process quota and not a BA-specific utilization measurement.

The RAM ceiling requires used and capacity observations from the same memory domain. Estimated values are accepted only when confidence is strictly greater than zero and meets the explicit policy threshold. The ceiling is bounded by available RAM after the configured reserve and by the configured maximum.

If evidence is absent, stale, mismatched, or below the confidence threshold, the corresponding budget is `None` (unknown), not zero. Impossible memory quantities are rejected.

Every result is marked `AdvisoryOnly`. This module does not enforce quotas, launch experiments, schedule tasks, change governors, alter power caps, or control hardware.

## Important current limitations

1. The Linux procfs provider reports `MemoryCapacity`, `MemoryFree` and `MemoryAvailable` separately. `MemoryAvailable` is the kernel estimate and carries confidence 0.0 because no BA-specific calibration has been performed. The provider does not derive or label `MemTotal - MemAvailable` as process memory used.
2. The separate Linux process/cgroup-v2 provider reports procfs `VmRSS` as an uncalibrated `Estimated` `ProcessMemoryResident` observation (confidence 0.0), leaf `memory.current` as `CgroupMemoryCurrent`, and the tightest finite ancestor values for `memory.max`, `memory.high` and `memory.swap.max`. The provider inspects the leaf and each visible non-root ancestor, then stops at the cgroup-v2 mount root because the root does not expose the regular memory limit files. If all inspected non-root cgroups report `max`, the limit status is `Unbounded`, meaning no finite limit was found in the visible non-root hierarchy; this does not rule out constraints outside the visible cgroup namespace or mount. An unreadable non-root ancestor makes the effective limit unknown. `memory.high` is a pressure/throttling boundary, not a hard memory ceiling.
3. Cgroup current is hierarchical accounting and may include descendants; it is not attributed exclusively to BA. Process RSS is process-scoped. The two values must not be added together.
4. Cross-provider composition preserves each provider snapshot and its independent clock domain. It does not time-align sources or aggregate observations. A separate cgroup-scoped advisory contract now derives hard `memory.max` and soft `memory.high` headroom from matching cgroup observations, without mixing them with system RAM or process RSS. The existing host RAM budget remains unknown unless a qualified matching `MemoryUsed`/capacity pair is supplied.
5. CPU utilization is system-scope, not BA-process scope. It can inform conservative host headroom, but cannot identify BA's own CPU consumption.
6. Temperature observations are preserved but no universal thermal threshold or throttling inference is applied. Sensor semantics vary by device and driver.
7. GPU, storage, interconnect and energy observations are not yet converted into resource budgets.
8. No live RAPL sampler is added. The existing RAPL dataset measures whole CPU-package and nested-core domains; it is historical calibration evidence, not BA-only energy.
9. The host and cgroup budgets are recommendations only. Kernel/cgroup enforcement, scheduler integration, sleep orchestration and evolutionary workload admission are explicitly out of scope.

## Target-host probe

A read-only Linux example is provided at `ba_core/examples/metabolic_probe.rs`. It samples procfs twice (the first sample warms cumulative CPU counters), constructs a SelfModelSnapshot from the second batch, reports process/cgroup memory and hwmon temperature observations independently, then composes the available provider snapshots. The composition retains each source's clock domain and capture tick; it does not claim cross-provider time alignment. The process/cgroup provider reads `/proc/self/status`, `/proc/self/cgroup` and cgroup-v2 memory files; it does not write to them.

Run without sudo:

```bash
cargo run --manifest-path ba_core/Cargo.toml --release --example metabolic_probe
```

To also calculate an advisory budget, supply all five policy values explicitly:

```bash
cargo run --manifest-path ba_core/Cargo.toml --release --example metabolic_probe -- 0.15 0.10 4294967296 2147483648 0.70
```

The example's numeric values are an illustrative diagnostic policy only, not BA defaults or a recommended production policy. The example never applies quotas, changes system settings or writes to hardware. A RAM budget may remain unknown because the current procfs memory-used estimate has confidence 0.0.

## Validation included in source

Unit tests cover:
- deriving bounded CPU and RAM ceilings from qualified observations;
- unknown rather than zero for missing, zero-confidence or low-confidence evidence;
- rejecting stale CPU observations as available headroom;
- matching used/capacity values by memory-domain identity;
- rejecting memory use above capacity;
- rejecting invalid policy values;
- preserving temperature observations without inventing aggregation;
- using canonical telemetry units;
- composing provider snapshots while preserving separate clock domains;
- rejecting duplicate provider identities, duplicate observation identities and provider-provenance mismatches.

These tests are source-level test cases. They must still be executed on the target host and in CI for the exact PR head before the phase can be declared validated.

## Acceptance criteria for phase completion

- [x] Typed telemetry batch is the only input to the self-model.
- [x] Source, unit, scope, status and clock provenance are preserved.
- [x] Missing or low-confidence measurements never become numeric zero.
- [x] CPU and RAM recommendations are bounded by explicit policy.
- [x] The module is read-only and explicitly advisory.
- [x] Unit tests for positive, negative and evidence-quality cases are present.
- [x] Rust formatting, Clippy and all-target tests pass on the current PR head (see the exact commit's BA Core workflow checks).
- [ ] Target-host telemetry is inspected on the intended Arch Linux machine.
- [x] Host RAM availability is no longer mislabeled as process memory consumption.
- [x] Process RSS and cgroup accounting/limits are represented with separate scopes.
- [x] System and cgroup PSI memory pressure are represented independently.
- [ ] Cross-provider composition preserves provider provenance and independent clock domains, and rejects ambiguous duplicate observations (implementation and tests added; execution pending).
- [x] Cgroup-aware advisory memory-budget contract is implemented; finite arithmetic unit tests, target-host Unbounded-path probe, local Rust validation and CI are passing. A constrained-cgroup finite-limit end-to-end run remains pending.
- [ ] RAM estimate semantics/confidence are calibrated before enabling memory-budget consumers.
- [ ] Independent review confirms no system-scope measurement is represented as BA-process attribution.
- [ ] GitHub Actions BA Core, Python unit/lint, and K.BA Rust workflows pass for the exact current PR head. Earlier workflow results on the Phase 5.2 base commit do not validate this extension.

## Next research steps (not implemented)

1. Calibrate memory availability and confidence without presenting kernel estimates as direct process measurements.
2. Add explicit process-scope CPU and memory telemetry where the OS exposes reliable sources.
3. Validate finite cgroup limits end-to-end inside a delegated, isolated cgroup; do not modify host-wide cgroup configuration.
4. Establish documented sensor semantics and freshness policies for CPU/GPU/storage temperatures and frequencies.
5. Design a time-aligned energy observation contract; keep whole-package RAPL separate from process/device attribution.
6. Validate the advisory budget under foreground load and resource pressure before connecting it to any sleep or REM controller.
7. Only after those validations, design the Sleep Controller's eligibility and resource reservation contracts.

## Safety boundary

This phase cannot autonomously enter sleep, wake the host, run REM simulations, mutate the active architecture, install kernel components, or alter firmware/hardware. Those capabilities require separate specifications, platform validation and explicit controls.
