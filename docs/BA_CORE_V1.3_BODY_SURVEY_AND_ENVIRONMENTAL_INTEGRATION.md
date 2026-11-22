# BA Core 1.3 — Body Survey and Environmental Integration

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

## Purpose

Unify independent hardware observations into a single survey snapshot without erasing the identity, confidence, time base or failure state of each provider.

The biological analogy is a distributed sensory system: receptors specialize, each signal retains its origin, and central coordination integrates evidence without pretending every receptor is always available. This coordinator does not become a global biological controller.

## Implementation

Module: `ba_core/src/body_survey.rs`  
Public API: `ba_core::body_survey::BodySurvey`

- `BodySurvey::collect` calls read-only providers sequentially.
- Each provider's capability declaration is validated before its snapshot is accepted.
- Provider identity must match the capability declaration and returned batch.
- Every observation must belong to a declared metric and scope.
- Each batch is validated for units, values, timestamps, provenance and duplicate observations.
- A provider failure is converted into a per-provider status; valid batches from other providers remain available.
- Duplicate provider identities are rejected rather than silently merged.
- Provider timestamps and clock domains are preserved; the survey timestamp is only a collection marker.
- Observations remain grouped by provider and can also be iterated as a flattened read-only view.

## Provider status model

| Status | Meaning |
|---|---|
| Available | Valid batch received |
| Unsupported | Provider does not expose this interface/sensor |
| PermissionDenied | Access was denied |
| TemporarilyUnavailable | Sensor/provider unavailable for this sample |
| Faulted | Provider or sensor reported a fault |
| InvalidResponse | Capability, identity, schema or observation validation failed |

A provider marked Available does not mean the hardware is healthy; it means only that a valid telemetry batch was received. No aggregate health score is produced.

## Integration boundaries

Current Linux providers:
- `LinuxProcTelemetryProvider`: aggregate CPU utilization, RAM capacity/estimated used memory, block-device read/write throughput.
- `LinuxHwmonTelemetryProvider`: allowlisted device temperatures.

The survey preserves separate provider batches. It does not fuse overlapping measurements, infer device equivalence, convert clock domains, calculate bottleneck rankings, choose execution devices or change resource placement.

## Deterministic tests

- multiple successful providers retain their provenance;
- permission-denied provider does not erase successful CPU data;
- capability identity mismatch is rejected;
- malformed batch is isolated;
- undeclared metric/scope is rejected;
- duplicate provider identity is rejected;
- unsupported provider creates no fabricated observation.

These tests validate the aggregator's state and trust boundaries, not physical hardware behavior.

## Automated validation

Validated code HEAD: `b27b4245a69e2c47cb46067a7f3904d0f6c1fef4`.
- BA Core workflow #239: success — rustfmt, Clippy and 101 Rust tests passed.
- Tests workflow #1218: success — Python suite and K.BA Rust runtime passed.

These checks validate the provider orchestration and test fixtures. They do not validate physical sensor accuracy, sampling overhead or runtime integration on the target machine.

## Next stage

1. Add a topology resolver mapping provider device IDs to CPU packages/cores, NUMA nodes, GPUs, VRAM, storage and interconnect edges.
2. Correlate CPU, RAM, storage and thermal observations using their own sampling intervals and freshness.
3. Feed the body graph into the asymmetric simulator in shadow mode.
4. Compare predicted bottlenecks with observed workload latency and quality.
5. Only after sustained accuracy, design reversible placement proposals. No scheduler or hardware mutation is part of this module.

## Validation status

CI must be recorded against the exact code HEAD before this stage is considered validated. Real hardware validation remains a separate gate.

---
