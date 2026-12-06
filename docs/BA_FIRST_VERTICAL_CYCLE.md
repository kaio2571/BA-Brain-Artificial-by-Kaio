# BA Core — First Vertical Cycle v1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Phase:** integration milestone after 5.3–5.5.  
**Implementation:** `ba_core/examples/adaptive_vertical_cycle_probe.rs`.  
**Status:** implemented on a branch stacked on PR #72; not integrated into `main`.  
**Purpose:** verify that the existing organism subsystems can be composed in one deterministic execution without introducing a second controller or a host actuator.

---

## 1. What this milestone proves

The probe reuses the existing public APIs in one execution:

1. Typed telemetry batches are validated and composed into the Self-Model.
2. `TemporalAdaptiveCycle` applies provider sequence checks, temporal freshness, advisory cgroup budgeting, resource feedback and a bounded allostatic step transactionally.
3. The Homeostasis system advances a local region using explicit disturbance and tolerance.
4. The spatial body adapts units to their own local niches and transports signals through the existing conservative topology.
5. `AdaptiveCheckpoint` writes and reads a versioned checkpoint, then restores adaptive state into a destination while preserving its current environment.
6. The existing pure Shadow Decision Engine evaluates a positive synthetic workload and a negative unregistered-workload case.

The example is intentionally a vertical integration probe, not a daemon, runtime service or production workload manager.

## 2. Synthetic fixture

The example is offline and deterministic. It does not read sensors or cgroups from the executing machine.

| Input | Fixture value |
|---|---:|
| cgroup memory.current | 800 MiB |
| cgroup memory.high | 700 MiB |
| cgroup memory.max | 2 GiB |
| cgroup memory PSI some | 25% |
| system CPU utilization | 25% |
| provider sample timestamp | BOOTTIME 9.5 s |
| freshness reference | BOOTTIME 10.0 s |
| freshness policy | 2,000 ms |
| application p99 latency | 40 ms |
| application throughput | 400/s |
| application error fraction | 0.1% |

The sample uses finite memory limits to exercise the positive Shadow path. These values are test inputs and must not be interpreted as measurements of Zyphon or any other host.

The workload profile uses a synthetic owner, synthetic application provider and synthetic cgroup identity. Its `delegated_non_root=true` field exists solely to test the evaluator's positive fixture path. It is **not** kernel-verified delegation, operator authorization or a capability grant.

## 3. Transaction and persistence boundaries

The temporal cycle retains its own sequence guards and stages the allostatic transition. The Shadow fixture constructs a separate composition and separate sequence guards from the same deterministic batches because the current report API does not expose its internal composition. The probe does not mutate or bypass those guards.

Checkpoint persistence is performed under a newly created directory inside the OS temporary directory. The probe writes the checkpoint using `save_atomic`, reads it back using `load`, tests selective restoration, then removes the file and directory.

The restore check deliberately changes the destination's current environmental conditions before restoring. The phenotype and owned homeostatic/allostatic adaptive state must return to the captured values, while the destination environment must remain unchanged.

The checkpoint does not persist provider epochs, temporal sequence guards, current telemetry or scheduler state. A real runtime must reconstruct a new active clock and requalify live telemetry after restoration.

## 4. Shadow semantics

The positive fixture must produce a typed candidate with:

- `execution_mode=Shadow`;
- `status=EligibleForShadowEvaluation`;
- a non-empty candidate;
- `action_applied=false`.

The second fixture submits an empty workload registry and must abstain. Neither path has an actuator, privileged helper, cgroup write API or host scheduler interface.

This is a deterministic test of the evaluator contract. It does not show that a memory.high change would improve a real workload, does not establish causal benefit, and does not authorize Phase 5.6 or 5.7.

## 5. CI behavior

Both Rust 1.75.0 and stable jobs execute:

```bash
cargo test --all-targets
cargo run --release --example adaptive_vertical_cycle_probe
```

The example must exit nonzero if any integration, temporal, checkpoint, Shadow eligibility or fail-closed assertion fails.

## 6. CI evidence — 2026-11-23

Validated on HEAD `a41372a3d979d204cce40ddae36157c1258d4f91`.

- BA Core workflow `45206005266`: passed on Rust 1.75.0 and Rust stable.
- License Policy workflow `45206005353`: passed.
- Each toolchain passed formatting, Clippy, 295 library tests and 4 example tests.
- Both toolchains executed `cargo run --release --example adaptive_vertical_cycle_probe` and printed `adaptive_vertical_cycle=success`.

Observed assertions in both toolchains:
- two providers and five observations;
- all temporal evidence fresh and all sequences qualified;
- resource feedback reached `Pressure` for the 800 MiB / 700 MiB soft threshold fixture;
- checkpoint capture/save/load/restore succeeded and current environmental conditions remained unchanged;
- positive Shadow fixture: `EligibleForShadowEvaluation` with candidate;
- unregistered workload: `Abstained`;
- `cgroup_writes=0`, `host_resource_enforcement=none`, temporary checkpoint removed.

These are CI results for a deterministic synthetic fixture. They are not physical-host validation, kernel delegation proof, an application workload measurement, causal benefit evidence or authorization to actuate.

## 7. Expected output contract

The exact floating-point fitness value may depend on the specified fixture, but the structural result must include:

```text
adaptive_vertical_cycle=success
telemetry_mode=synthetic_deterministic_fixture
providers=2
observations=5
temporal_all_fresh=true
temporal_sequence_qualified=true
checkpoint_capture_save_load_restore=success
current_environment_preserved=true
shadow_positive_status=EligibleForShadowEvaluation
shadow_positive_candidate=true
shadow_unknown_status=Abstained
shadow_unknown_abstained=true
synthetic_delegation_is_kernel_proof=false
execution_authority=none
action_applied=false
cgroup_writes=0
host_resource_enforcement=none
temporary_checkpoint_removed=true
```

`cgroup_writes=0` means the probe contains no cgroup write path. It does create and remove its own temporary checkpoint file; therefore this is not a claim that the process performs zero filesystem writes or that the host has been syscall-audited.

## 8. What remains unproven

This milestone does not replace the remaining gates:

- a real BA-owned workload in a cgroup subtree explicitly delegated and independently verified through the kernel;
- application metrics emitted by trusted instrumentation associated with that exact process/cgroup;
- a live-provider version of the vertical cycle using current host measurements;
- durable, authenticated workload declarations and replay state;
- independent Guardian, durable journal, leases, allowlisted executor and verified rollback;
- fault injection during checkpoint writes and recovery after filesystem/controller/power failures;
- causal workload experiments, cost overhead and sustained-load benchmarks.

**Next acceptance target:** run the same vertical contracts against a dedicated disposable BA workload with finite delegated memory limits and real application instrumentation. The live Zyphon Flatpak-session cgroup is not a valid substitute: it is not delegated and exposes unbounded memory.high/max.


## Fork consolidation candidate — 2026-12-06

The deterministic vertical probe from upstream PR #74 is included in the consolidated fork branch `integration/ba-adaptive-cycle-v1`, together with the fork's Phase 5.3 temporal/provider convergence, the Phase 5.4 adaptive checkpoint, Phase 5.5 Shadow decision engine, and the K.BA durable feedback-ledger candidate from PR #41.

The probe demonstrates one internally connected BA Core path:
1. temporal provider evidence and qualified CPU/RAM budget;
2. cgroup-specific temporal gate and allostatic update;
3. local Homeostasis and spatial phenotype/signal evolution;
4. AdaptiveCheckpoint capture/save/load/restore while preserving the destination's current environment;
5. Shadow decision evaluation with a positive eligible fixture and abstention for an unregistered workload.

The K.BA durable feedback/restart/replanning suite is part of the same consolidated pull request and validates its own host/SQLite feedback subcycle. It is **not yet a direct adapter from `AdaptiveRemediationDecision` to the K.BA feedback ledger**; that cross-plane event contract remains a separate integration task, because a Shadow proposal is not itself evidence that an intervention or model task succeeded.

**Evidence class:** synthetic, deterministic and read-only. The probe declares synthetic providers, sample values and delegated-scope fixture. It does not collect live host telemetry, prove kernel delegation, run a real workload or apply a remediation. `cgroup_writes=0` is a property of this probe and does not claim that all other repository operations are read-only.

**Fork status:** source and workflow are in the consolidated branch; validation is pending exact final HEAD CI and independent review. No promotion to `main` is implied by upstream PR #74 evidence.
