# BA Core — Execution Cost Shadow Bridge

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Purpose

`execution_cost_shadow` is the first read-only consumer boundary between the historical execution-cost catalogue and the existing synthetic placement assessments.

It deliberately runs in **observation-only shadow mode**. It can attach an exact historical reference summary to a set of candidate placement assessments, but it cannot influence those assessments.

## Inputs and exact evidence identity

The bridge receives:

- a validated `CostProfileCatalog`;
- the complete `HostFingerprint`;
- the complete `WorkloadSpec`;
- the exact 40-character source revision;
- placement assessments previously produced by `body_simulation`.

A profile is attached only when host, workload and source revision all match. A missing match is returned as `NoExactMatch` with no fallback. The bridge does not interpolate workload sizes, substitute a different mechanism, or transfer evidence across hosts or source revisions.

The embedded initial matrix was measured from source revision:

`1c5d0a7e341182674413c0e55e5273fb4ef04f95`

That historical revision is not the current shadow-bridge revision. A caller requesting evidence for the current source revision should therefore expect `NoExactMatch` until a new measurement profile is collected for that exact revision. This is intentional: stale evidence must not silently appear current.

## Energy attribution boundary

The placement simulator exposes synthetic per-device energy (`PlacementAssessment.energy_mj`). The RAPL catalogue records whole-host CPU package energy and a nested-core domain.

Those scopes are not interchangeable:

- package energy is not attributable to one simulated CPU placement;
- nested-core energy remains a separate subset of package energy and is never added to package;
- these RAPL profiles contain no GPU-board, VRAM, PCIe or per-device energy measurement.

Accordingly, the bridge exposes the package and nested-core summaries separately and marks the scope boundary as `WholeHostRaplNotDeviceAttributed`. It does not calculate an energy error, calibrate `energy_mj_per_work_unit`, compare CPU against GPU energy, rank candidates, or modify candidate output.

## Non-interference contract

For every successful call:

1. Input host, workload and source revision are retained in the report.
2. Placement assessments are copied without recalculation or reordering.
3. Exact evidence is attached only if all lookup dimensions match.
4. No exact match remains an explicit empty reference.
5. The policy is always `ObservationOnly`.

The bridge never schedules work, allocates memory, changes telemetry state, modifies simulation inputs, or actuates hardware.

## Validation coverage

Unit tests cover:

- exact profile attachment;
- no fallback for source-revision mismatch;
- no fallback for host or workload mismatch;
- exact resolution of all five embedded profiles;
- preservation of placement assessments;
- rejection of malformed revision identities, duplicate devices and invalid energy values;
- separation of package and nested-core summaries.

## Next evidence required before adaptive placement

The shadow bridge is not a scheduler and does not establish that synthetic placement energy predictions are accurate. Moving beyond reference visibility requires measurements with matching attribution scope:

1. repeat workload measurements under a current source revision and exact workload identity;
2. collect CPU package evidence for the actual host execution path;
3. collect device-specific GPU energy and synchronized host/device transfer observations before evaluating CPU/GPU energy trade-offs;
4. compare predicted and observed values over repeated runs, preserving uncertainty and measurement provenance;
5. keep recommendations non-actuating until the shadow results demonstrate repeatable calibration.

Historical whole-package measurements must not be converted into per-device constants merely to make the model produce a ranking.

## Compiled source-revision binding

The BA Core build script embeds the current Git commit as `BA_BUILD_SOURCE_REVISION` only when all relevant BA Core files are clean and Git metadata is available.

The build script tracks the Git HEAD, index, packed refs, active branch ref, package manifest, build script, source directory and benchmark examples so Cargo can refresh the embedded identity when relevant inputs change.

If the BA Core source tree is modified or contains untracked source files, or Git metadata cannot be resolved, the build embeds `unknown`. In that case `compiled_source_revision()` returns `None`, and `evaluate_compiled_execution_cost_shadow` returns `BuildRevisionUnavailable` rather than claiming an exact source identity.

Two APIs now have deliberately different trust boundaries:

- `evaluate_compiled_execution_cost_shadow` is the preferred path for the running binary. It obtains the revision embedded during its own build.
- `evaluate_execution_cost_shadow` accepts an explicitly selected revision for retrospective or externally attested queries. Its revision is caller-supplied and is not independently proven to match the binary.

The embedded commit is a reproducible source identifier, not a cryptographic attestation, binary signature, or supply-chain proof. Build identity must not be presented as stronger than the Git and cleanliness checks that produced it.

