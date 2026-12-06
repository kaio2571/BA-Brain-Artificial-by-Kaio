# BA Adaptive Checkpoint — Phase 5.4

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Purpose

Phase 5.4 introduces a small, versioned persistence boundary for the BA's acquired adaptive state. It is not a process image, full-world serialization, database, or runtime daemon. It persists the state needed to continue local regulation and phenotypic adaptation while deliberately starting a new temporal execution epoch after restore.

The checkpoint is caller-owned and works offline. It does not schedule saves, choose a save cadence, discover a destination directory, or perform background work.

## Persisted state in format version 1

The checkpoint captures three explicit state groups:

### AllostasisSystem

Every AllostaticRegion is persisted, including:
- defended, reference and desired targets;
- lower/upper target bounds;
- persistence time constant and signed persistence memory;
- activation/deactivation thresholds and active flag;
- adaptation gain and maximum target-change rate;
- adaptation reserve and cost per unit;
- accumulated allostatic load, maintenance-load rate and recovery rate.

The adaptation reserve and allostatic load are state, not disposable diagnostics. They survive a checkpoint round trip.

### HomeostasisSystem

Every HomeostaticRegion is persisted, including:
- current state and defended target;
- lower/upper bounds;
- feedback gain and maximum adjustment rate;
- local energy reserve and energy cost per unit.

This avoids restoring allostatic state while silently discarding a separate local regulatory reserve.

### World unit phenotype and plasticity

Each unit is persisted by the pair (Region.id, Unit.id):
- phenotype vector;
- sensitivity vector;
- learning rate.

World region IDs are also recorded, including regions that currently contain no units. Restore requires an exact match of region IDs and unit identities.

## Deliberately excluded state

The checkpoint does **not** persist:
- BOOTTIME/MONOTONIC references, clock-domain epochs, process IDs or clock baselines;
- provider sequence counters, telemetry samples or freshness assessments;
- TemporalPressureRegulator persistence, pending hysteresis or TemporalStepClock;
- current sensor/environment observations, regional signal concentrations, connections or diffusion rate;
- arbitrary process memory, open handles, scheduler state, firmware state or host configuration.

The current World supplied to restore remains authoritative for environmental readings, signals, connections and diffusion settings. Only unit phenotype/plasticity values are applied to it.

After restore, the caller must create a fresh LinuxActiveClock, obtain a fresh BOOTTIME reference, and create a new TemporalAdaptiveCycle from the fresh active reference. Historical sequence guards and hysteresis are intentionally not carried across process epochs. The caller must requalify current telemetry before allowing adaptation.

## API shape

Capture, encode and save:

~~~rust
let checkpoint = AdaptiveCheckpoint::capture(
    &allostasis,
    &homeostasis,
    &world,
)?;
checkpoint.save_atomic(Path::new("state/ba-adaptive.bacp"))?;
~~~

Load, validate and restore into the current topology:

~~~rust
let checkpoint = AdaptiveCheckpoint::load(
    Path::new("state/ba-adaptive.bacp")
)?;
checkpoint.restore_into(
    &mut allostasis,
    &mut homeostasis,
    &mut world,
)?;

let active_clock = LinuxActiveClock::new()?;
let cycle = TemporalAdaptiveCycle::new(&active_clock.reference())?;
let freshness_reference = boottime_reference()?;
~~~

The snippets illustrate the call order; the caller owns error handling and must reacquire and qualify live provider telemetry before stepping the new cycle.

restore_into is all-or-nothing. It validates the checkpoint and destination systems, requires exact Allostasis region IDs, Homeostasis region IDs, World region IDs and (region_id, unit_id) pairs, applies values to staged clones, validates the staged result, and only then commits all three systems. A mismatch leaves every destination object unchanged.

## Binary format and validation

Version 1 is a bounded, little-endian binary format:

| Segment | Contents |
|---|---|
| Header | 8-byte magic BAADPT01, u16 format version, u16 reserved flags, u64 payload length |
| Payload | Allostasis regions, Homeostasis regions, World region IDs, unit phenotype/plasticity entries |
| Trailer | u64 FNV-1a checksum over header and payload |

Floating-point values are encoded as IEEE-754 f64 bit patterns. Decoding rejects:
- wrong magic, unsupported versions or nonzero reserved flags;
- inconsistent lengths, truncation, trailing payload or checksum mismatch;
- too many regions/units, duplicate identities, non-finite or out-of-range values;
- systems that fail their own domain validation.

Limits are 16 MiB per file, 4,096 regions per persisted regional system, and 100,000 units. These are defensive format limits, not estimates of the BA's eventual full-world scale. A future format that exceeds them must use a new compatible schema/version rather than silently truncating state.

The FNV-1a checksum detects accidental corruption; it is **not** cryptographic authentication and does not prevent deliberate modification. The checkpoint is not encrypted.

## Atomic file replacement

save_atomic:
1. encodes and validates the complete checkpoint before touching the destination;
2. creates a unique temporary file in the destination directory using exclusive creation;
3. requests mode 0600 on Unix;
4. writes all bytes and synchronizes the temporary file;
5. renames the temporary file over the destination;
6. synchronizes the parent directory on Unix;
7. removes the temporary file after any failure before a successful rename.

The same-directory rename is the atomic visibility boundary on supported Unix filesystems. Concurrent callers writing the same destination each publish a complete snapshot; the last successful rename wins, so callers must coordinate ordering when an older logical state must not overwrite a newer one. Readers opening the destination during replacement observe the prior or replacement file, not a partially written destination. A directory-sync error is reported even though the rename may already have taken place; callers should check the destination with load before retrying in that rare case. Atomic rename and fsync provide crash-consistency measures, not a guarantee against every storage device, filesystem, controller or power-loss failure.

The destination directory must already exist. No cgroup, scheduler, power, firmware or hardware settings are modified.

## Validation coverage

The module tests cover:
- deterministic binary encode/decode round trip;
- restoration of Allostasis and Homeostasis state, reserves and accumulated load;
- restoration of unit phenotype/plasticity values;
- preservation of the destination's current environment, signal state and connections;
- rejection of incompatible Allostasis, Homeostasis and World-region/unit topology (including empty regions) without partial mutation;
- checksum corruption, truncation, unsupported versions and non-finite adaptive values;
- atomic file save/load/replacement and Unix file mode 0600;
- deterministic failure injection after a partial write, after a complete write, after file sync and after rename; the prior complete checkpoint remains loadable for every pre-rename failure, while the new complete checkpoint is visible after rename; temporary files are cleaned after returned errors;
- concurrent writers replacing one destination while a reader repeatedly loads it; each read and the final destination must match one complete published snapshot, and successful writers must leave no temporary files;
- rejection of invalid source state before serialization.

The returned-error test exercises failure boundaries through normal error propagation. A separate subprocess test terminates a child process with `std::process::exit` at partial-write, complete-write, file-sync and post-rename boundaries. It verifies the destination is always the previous or new complete checkpoint, never a partial destination file. Pre-rename interruption intentionally leaves an orphaned temporary file, which the parent test inspects and removes. This does not simulate kernel panic, filesystem crash, controller failure or power loss.

The deterministic software tests are supplemented by a successful two-process save/restore execution on the target Arch Linux host, recorded below. Actual external kill/panic while a system call is in flight, filesystem/storage failure and power-loss recovery remain untested.

## Remaining physical validation

The two-process save/restore round trip has been completed on the target host; see the physical evidence below. Remaining work:
1. Add a fault-injection harness that interrupts checkpoint writing at defined boundaries.
2. Prove recovery sees either the previous complete checkpoint or the new complete checkpoint, never a partially decoded file.
3. Exercise filesystem/storage failure cases where possible and document the limits of the guarantees.
4. Integrate checkpoint capture/restore with the future runtime lifecycle only after explicit save cadence, ownership and shutdown policy are designed.

The current host probe validates separate-process restoration of model state. The deterministic software tests additionally cover returned-error injection, abrupt child-process termination at persistence boundaries, and concurrent replacement/read visibility. They do **not** validate power-loss recovery, kernel termination during an in-flight syscall, physical filesystem/controller failure, arbitrary runtime-memory restoration, or automatic runtime lifecycle management.


## Two-process host probe

The example adaptive_checkpoint_probe exercises a real file round trip across two separate process invocations. Run capture, let it exit, and only then run verify with the same path:

~~~bash
cargo run --manifest-path ba_core/Cargo.toml --release --example adaptive_checkpoint_probe -- capture /tmp/ba-adaptive-checkpoint-v1.bacp
~~~

~~~bash
cargo run --manifest-path ba_core/Cargo.toml --release --example adaptive_checkpoint_probe -- verify /tmp/ba-adaptive-checkpoint-v1.bacp
~~~

Capture writes the known source state. Verify starts with deliberately different adaptive values but matching Allostasis, Homeostasis, World-region and unit identities. It checks that all adaptive values/reserves and phenotype/plasticity are restored, while destination environmental readings, signal concentrations, connections and diffusion rate remain unchanged. The destination World reverses region order and includes an empty region, so the probe also checks identity-based restoration rather than vector-index restoration.

After restore, verify creates a new LinuxActiveClock, a new TemporalAdaptiveCycle and a fresh BOOTTIME reference. A successful run removes the checkpoint file. If verification fails, the file remains for inspection. The probe only writes the explicitly named local checkpoint file; no host power, scheduler, cgroup, namespace, firmware or hardware settings are changed.

This is a target-host integration probe, not a process image restore and not a power-loss fault-injection test. A successful run demonstrates persisted adaptive model values across process termination; it does not claim that arbitrary BA runtime memory, provider state or scheduler state has been serialized.


## CI evidence

The checkpoint implementation and two-process host probe passed BA Core workflow run [45176888485](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45176888485) at code commit 8609636a34df7e79454409bd8704f38c87236064, plus GPL policy run [45176888497](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45176888497). Rust 1.75.0 and stable each passed formatting, Clippy and cargo test --all-targets; each toolchain reported 249 library tests and 4 energy_benchmark example tests passing. The physical two-process execution was completed subsequently; its host output is recorded below.


**HEAD documental revalidado:** a reexecução da PR no commit documental `0258e0cb5ed3804592f2b775b14a19c11060a4a9` passou BA Core [run 45177032753](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45177032753) e License Policy [run 45177032862](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45177032862). Ambos os toolchains repetiram os resultados: 249 testes da biblioteca e 4 testes do energy benchmark, com rustfmt e Clippy aprovados.


## Physical two-process validation — completed on 2026-11-23

The target-host probe was run from worktree `/tmp/ba-adaptive-checkpoint-7487313`, at commit `7487313`. The worktree directory already existed and was confirmed to be at the expected revision; no replacement or deletion was performed.

The capture invocation completed under PID `32066` and wrote a 305-byte checkpoint to `/tmp/ba-adaptive-checkpoint-v1-748731.bacp` with Unix mode `0600`. A separate verify invocation completed under PID `32221`, demonstrating that the capture process had exited before restoration.

The second process started with deliberately different adaptive values and the same topology identities. It reported the expected captured values:
- Allostasis target `0.65`, adaptation reserve `0.43`, allostatic load `0.84`;
- Homeostasis state `0.42`, energy reserve `0.38`;
- Unit `(100,1001)`: phenotype `[0.9, 0.1]`, sensitivity `[0.7, 0.6]`, learning rate `0.18`.

The probe also confirmed:
- destination environmental observations were preserved;
- destination signal concentrations were preserved;
- destination connections and diffusion configuration were preserved;
- empty region identity `200` was preserved;
- a new `LinuxActiveClock`, `TemporalAdaptiveCycle` and BOOTTIME freshness reference were initialized in the restore process;
- the checkpoint file was removed after successful verification.

Final assessment: `adaptive_state_restored_environment_preserved_and_new_temporal_epoch_initialized` with `snapshot_cleanup=removed`.

This is host-level evidence that the selected adaptive model state survives termination of one process and is restored by a later process while current environment/signal state remains authoritative. It does not demonstrate arbitrary process-memory restoration, recovery from power loss, or crash interruption during the write itself.

## Fork consolidation candidate — 2026-12-06

Provenance reviewed:
- Upstream Phase 5.4 implementation: PR #71.
- Deterministic persistence-boundary, abrupt child-process termination and concurrent save/read coverage: upstream PRs #82–#84.
- Post-rename directory-sync result classification: upstream PR #95.
- Fork candidate: `kaio2571/BA-Brain-Artificial-by-Kaio`, branch `integration/ba-adaptive-cycle-v1`, included in the consolidated adaptive-cycle pull request.

The fork port uses the upstream #84 checkpoint implementation as the base and adds the #95 distinction `CheckpointError::CommittedButDurabilityUnconfirmed`. A failure to synchronize the parent directory after a successful rename means the replacement is already visible; callers must not interpret that error as proof that the old checkpoint remains active.

The consolidated code includes:
- transactional restore into staged clones of Allostasis, Homeostasis and World;
- versioned little-endian snapshot with size/count validation and FNV-1a corruption detection;
- same-directory exclusive temporary file, Unix mode 0600, file sync, atomic rename and parent-directory sync;
- injected errors at partial write, complete write, file sync and post-rename boundaries;
- actual child-process termination at four write/rename boundaries;
- eight concurrent writers with a concurrent reader, checking that each published destination is a complete valid checkpoint;
- injected parent-directory-sync failure, returning `CommittedButDurabilityUnconfirmed` while the new file remains visible and loadable.

**Validation status for the fork:** pending the exact final PR HEAD and its own Rust 1.75/stable CI. Upstream CI and Zyphon observations are provenance only and are not evidence that this fork candidate was executed on the host.

**Limitations:** the format checksum is not cryptographic authentication; it does not encrypt data. Child-process termination tests do not simulate kernel panic, power loss, controller failure or filesystem corruption. Concurrent rename semantics are last-successful-rename-wins; they do not provide logical version arbitration or cross-process sequencing beyond unique temporary names and atomic visibility.
