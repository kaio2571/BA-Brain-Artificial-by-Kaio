# Cgroup Memory Budget Contract — Phase 5.2 extension

## Purpose

Define an evidence-qualified, advisory interpretation of cgroup-v2 memory telemetry. This contract is separate from system-wide RAM headroom and does not attribute system or cgroup-wide memory to the BA process.

## Inputs

For one explicit cgroup device identity, the contract consumes:

- `CgroupMemoryCurrent`: current memory charged to the cgroup.
- `CgroupMemoryLimit`: effective finite `memory.max`, or explicit `Unbounded`.
- `CgroupMemoryHigh`: effective finite `memory.high`, or explicit `Unbounded`.

The three observations must refer to the same cgroup identity. Numeric values are combined only when provider identity, monotonic clock domain, and sample tick match exactly. The implementation does not compare monotonic clocks across providers.

## Two independent thresholds

### Hard limit — `memory.max`

When finite, remaining advisory headroom is:

`max(memory.max - memory.current - memory_reserve_bytes, 0)`

The result is capped by `max_evolution_memory_bytes`. If current usage exceeds the hard limit, headroom is zero and the overage is reported separately.

When the effective limit is `Unbounded`, the result remains `Unbounded`. It is never converted into free memory, capacity, or an unlimited numeric budget.

### Soft pressure threshold — `memory.high`

When finite, the same conservative headroom calculation is reported separately as distance to the soft pressure threshold. It is not a hard allocation cap and must not be substituted for `memory.max`.

If current usage is already above `memory.high`, headroom is zero and the threshold overage is reported. A missing or unavailable high threshold does not invalidate an independently valid hard-limit result.

## Epistemic and safety rules

- Missing observations remain `Unavailable(MissingObservation)`.
- `Unsupported`, `PermissionDenied`, `Faulted`, `Stale`, and `TemporarilyUnavailable` remain explicit unavailable reasons.
- Estimated values require positive confidence meeting the policy threshold. Confidence zero never releases headroom.
- Provider or sample-time mismatch fails closed.
- Invalid, fractional, negative, non-finite, or non-exactly-representable byte values fail closed.
- The telemetry contract currently stores numeric values as `f64`; this implementation rejects values above 2^53 bytes because integer byte precision is no longer guaranteed.
- No system-wide RAM observations are added to cgroup values. No System + Process + Cgroup double counting is performed.
- Enforcement remains `AdvisoryOnly`; no cgroup files are written and no scheduler action is taken.

## Explicit non-goals

This contract does not calculate a global system RAM budget, infer BA-specific memory consumption from `memory.current`, treat `memory.high` as a hard cap, infer hidden constraints outside the visible cgroup hierarchy, or enable automatic adaptation.

## Validation targets

Tests must cover finite hard/soft thresholds, unbounded limits, missing and unavailable observations, confidence zero, stale samples, provider/sample provenance mismatch, threshold overage, device identity mismatch, and independent failure of the soft threshold.


## Executed validation record — 2026-11-22

- The finite arithmetic test `finite_gibibyte_limits_apply_reserve_and_evolution_cap` passed on the earlier implementation revision `74854caa523e59015bed28c4dd73712fc8b4610b`.
- The target-host run with 152 unit tests and 2 `energy_benchmark` example tests passed on the earlier revision, before the provider-to-budget filesystem-fixture test was added. It is historical evidence, not a claim about a local run on the current HEAD.
- The current PR #59 HEAD `a659babed4ff1e13c4eb396e691385300d96e31f` adds a filesystem-fixture integration test that exercises the Linux cgroup provider, ancestor limit resolution, `SelfModelComposition`, and the advisory budget.
- GitHub Actions on that exact HEAD passed: [BA Core](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/44965278757) and [Tests](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/44965278677). The BA Core workflow ran formatting, Clippy with `-D warnings`, and all-target Rust tests.
- The subsequent PR #60 head `0c677125dc04bb60f07d4ce672948384e2bc6620` also passed BA Core and Tests CI, including the resource-feedback integration: [BA Core](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45032816561) and [Tests](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45032816658).

### Remaining validation boundary

The target host exposes no finite cgroup memory limits in its visible hierarchy. Therefore the real-host probe validates measured `memory.current` and explicit `Unbounded` hard/soft limit states, while finite arithmetic and provider-to-budget composition are validated by deterministic filesystem/unit tests and CI. A constrained-cgroup end-to-end run remains pending. The budget remains advisory and is not connected to scheduler admission or automatic adaptation.
