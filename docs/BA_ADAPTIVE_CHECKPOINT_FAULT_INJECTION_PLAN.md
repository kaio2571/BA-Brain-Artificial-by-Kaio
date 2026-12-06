# BA Adaptive Checkpoint — Fault-Injection and Recovery Test Plan

Status: proposed test plan; not implementation evidence.
Target: `ba_core/src/adaptive_checkpoint.rs` on the Adaptive Checkpoint v1 branch.
Base revision: `8340f88e57aa3d58b98f8dbe02eef88f6cb5c64c`.

## 1. Purpose and invariants

Validate the persistence boundary of `AdaptiveCheckpoint::save_atomic` under deterministic failures. The tests must distinguish atomic visibility from confirmed durability.

Required invariants:

1. Before successful rename, the previous destination remains byte-for-byte unchanged.
2. A pre-rename failure leaves no temporary file after cleanup (unless cleanup itself is deliberately faulted; then the residue is reported and safely identifiable).
3. After rename succeeds, the destination must decode as either the complete old checkpoint or the complete new checkpoint, never a truncated/mixed encoding.
4. A directory-sync failure after rename must not be reported as if the old destination were certainly preserved.
5. A failed save must never mutate the in-memory BA systems supplied to checkpoint capture/restore.
6. Temporary-file name collisions, including after `fork()`, must fail safely or retry with a bounded collision-resistant strategy; they must never truncate or overwrite another writer's file.

The existing checksum is a corruption detector, not an authenticity guarantee.

## 2. Deterministic fault points

Introduce a private persistence-operation seam (or equivalent test-only adapter), keeping the public production API small. Inject one failure at each boundary:

| ID | Injection point | Expected externally observable result |
|---|---|---|
| F0 | Temporary file create | Old destination unchanged; no destination mutation |
| F1 | Partial write / write_all | Old destination unchanged; temporary file cleanup attempted |
| F2 | Temporary file sync_all | Old destination unchanged; temporary file cleanup attempted |
| F3 | Rename | Old destination unchanged; temporary file cleanup attempted |
| F4 | Parent-directory open | New destination may already be visible; durability unconfirmed |
| F5 | Parent-directory sync | New destination may already be visible; durability unconfirmed |

Fault injection must be deterministic and must not rely on disk-full conditions, timing races, or global mutable test state shared across parallel tests.

## 3. Result contract

The current single `Io(&'static str)` error does not communicate whether rename already committed the new file. Evaluate a typed outcome that preserves compatibility where practical:

- `NotCommitted(error)`: rename did not complete; previous destination is expected to remain.
- `CommittedDurabilityUnconfirmed(error)`: rename completed, but parent-directory durability could not be confirmed.
- `CommittedDurable`: file sync, rename, and required directory sync completed.

Do not call `CommittedDurabilityUnconfirmed` a rollback. Do not automatically retry it: retrying can replace a valid new checkpoint and obscure the first outcome. The caller should inspect/load the destination and record the durability uncertainty.

If public API compatibility prevents changing the return type now, add a precise error variant or a companion detailed method, and document the state transition.

## 4. Test matrix

For every injected failure, begin with a valid old checkpoint and prepare a distinct valid new checkpoint.

- Assert old bytes remain identical for F0–F3.
- For F4–F5, assert the destination is a complete decodable old-or-new checkpoint; with rename confirmed successful, expect the new checkpoint to be visible.
- Assert no mixed bytes, invalid checksum, or truncated file.
- Assert temporary-file cleanup and residue behavior.
- Run concurrent writers targeting the same destination; verify each visible result is a complete checkpoint and document last-writer-wins semantics.
- Exercise temporary-name collision and process-fork inheritance where supported by the host OS.
- Run the suite repeatedly and under the repository's supported Rust toolchains.

## 5. Crash and durability tiers

These are separate evidence classes and must not be conflated:

A. In-process deterministic fault injection: validates error handling and cleanup.
B. Subprocess termination (SIGKILL) at controlled phase barriers: validates process-crash recovery, not power-loss durability.
C. Filesystem/VM crash or power-cut simulation: validates persistence ordering under the tested filesystem and mount configuration. This requires an isolated disposable test image/VM; never run against the user's working filesystem or campaign data.

A successful A or B test does not prove C.

## 6. Temporary-file naming and fork behavior

The current name includes process ID and a process-local atomic sequence. `create_new(true)` prevents overwrite on collision, which is the essential safety property. However, a forked child inherits the atomic sequence and can collide with a parent's candidate name. Test this explicitly; the expected immediate outcome is safe failure, not overwrite.

The Linux clock epoch currently combines the current PID with a cached wall-clock nonce. This separates parent and child in the ordinary case, but descendants inherit the same nonce. A reused PID within that descendant tree could theoretically recreate the same PID/nonce pair. The existing unit tests compare synthetic PIDs; they do not execute `fork()` or prove PID-reuse resistance. Consider adding a process-instance discriminator such as Linux `/proc/self/stat` start-time (with robust parsing of the parenthesized command field), or a per-process nonce that is refreshed after detecting PID change. Preserve fork-safety if any synchronization primitive is introduced; a mutex inherited while locked can deadlock in the child.

Do not weaken exclusive creation. Do not assume PID alone is globally unique.

## 7. Acceptance criteria

- All deterministic fault-point tests pass.
- Old/new checkpoint integrity assertions pass.
- No temporary-file collision can overwrite an existing file; collision behavior is bounded and tested.
- Process epochs distinguish fork descendants and do not collapse on PID reuse within the tested model.
- The result contract explicitly communicates post-rename uncertainty.
- Subprocess crash tests pass on the supported Linux host.
- Any power-loss claim is limited to the exact tested filesystem/VM configuration.
- CI success is reported separately from host and filesystem durability evidence.

## 8. Safety and scope

This plan is documentation only. It does not change runtime behavior, invoke privileged operations, alter global host settings, or touch existing measurement campaigns. Implementation requires a separate reviewed patch and CI. Filesystem crash tests require explicit approval and an isolated disposable environment.


## Consolidation status

This plan remains a boundary map, not proof of every listed failure mode. The consolidated fork candidate implements:
- partial/complete write, file sync and rename injection;
- process termination after partial write, complete write, file sync and rename;
- concurrent atomic writers and a concurrent reader;
- post-rename directory-sync uncertainty classification.

Still not established:
- power-loss or kernel-crash durability;
- filesystem/controller failure while a kernel filesystem operation is in flight;
- cross-process logical version arbitration (last successful rename wins);
- platform coverage outside the Linux/POSIX contracts actually tested;
- a physical failure campaign on Zyphon for each persistence boundary.

Fork target: `kaio2571/BA-Brain-Artificial-by-Kaio`, branch `integration/ba-adaptive-cycle-v1`. The branch's own workflow evidence must be consulted by exact HEAD; upstream runs do not validate the fork.
