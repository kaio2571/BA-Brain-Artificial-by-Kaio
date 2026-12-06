# BA — Adaptive Cycle Consolidation v1

**Target repository:** `kaio2571/BA-Brain-Artificial-by-Kaio`  
**Integration branch:** `integration/ba-adaptive-cycle-v1`  
**Base:** durable feedback candidate from PR #41, followed by Phase 5.4/5.5 and vertical integration  
**Status:** candidate branch; not merged; exact-head review and validation are required.

## 1. Purpose

Consolidate the existing adaptive mechanisms into one reproducible, caller-owned v1 cycle without duplicating the temporal controller, changing host settings or enabling automatic actuation.

This increment brings together:
- Phase 5.3 temporal/provider evidence and Allostasis already present in the fork;
- K.BA durable feedback and post-restart re-planning from the fork's PR #41;
- Phase 5.4 AdaptiveCheckpoint, with persistence-boundary, abrupt-process and concurrent read/write tests;
- Phase 5.5 AdaptiveRemediationDecisionEngine in Shadow Mode;
- the deterministic vertical integration probe from upstream PR #74.

## 2. Integrated flow

```text
Linux/provider evidence
        |
        v
TemporalEvidence + sequence/freshness qualification
        |
        v
Self-Model: independent CPU/RAM advisory budgets
        |
        +----> task cgroup hard/pressure gate (never overridden by global headroom)
        |
        v
TemporalAdaptiveCycle
        |
        v
Allostasis + local Homeostasis + World phenotype/signal evolution
        |
        v
AdaptiveCheckpoint (acquired state only; current environment is re-read)
        |
        v
AdaptiveRemediationDecisionEngine
        |
        v
Shadow candidate OR explicit abstention
        |
        v
K.BA durable feedback/restart/replanning subcycle
```

The first six stages are exercised together by the deterministic BA Core vertical probe. The K.BA feedback ledger is exercised by a separate host/SQLite regression in the same consolidated branch. It is not yet a direct adapter that treats a Shadow proposal as successful intervention feedback.

## 3. Contracts preserved

### Temporal and environmental evidence
- provider clocks and epochs remain independent;
- freshness uses BOOTTIME semantics; active control delta uses MONOTONIC;
- exact provider/metric/scope/device/sample joins are required;
- stale, future, missing, replayed, mismatched or unqualified evidence stays unknown/rejected;
- CPU and RAM budgets remain independent dimensions;
- the task cgroup hard/pressure gate cannot be overridden by global headroom.

### Checkpoint
- persists Allostasis, Homeostasis, region identity, phenotype, sensitivity and learning rate;
- does not persist clocks, epochs, telemetry, sequences, scheduler or current environmental conditions;
- restoration validates identities and topology and stages all changes before commit;
- atomic replacement distinguishes pre-rename failure from committed-but-directory-durability-unconfirmed;
- format checksum detects accidental corruption; it is not authentication or encryption.

### Shadow decision
- owner declaration is not kernel attestation;
- unregistered workload is Unknown and abstains;
- candidate is typed and bounded;
- output remains `execution_mode=Shadow`, `action_applied=false`;
- no host/cgroup/scheduler/filesystem actuation is exposed by the evaluator.

### K.BA durable feedback
- intent is persisted before host mutation;
- single-writer lock is namespace-scoped;
- replay checks network version and capability/component fingerprints;
- snapshot, metadata-only event and terminal operation state commit atomically;
- restart/replanning regression demonstrates that validated synthetic feedback changes the next plan;
- guarantee is local durable intent + at-least-once dispatch + idempotent apply + SQLite atomic commit, not distributed exactly-once.

## 4. Source provenance

| Upstream source | Contribution | Fork treatment |
|---|---|---|
| #138 | Provider temporal evidence converged into Allostasis | Already present in fork; reused, not reimported |
| #71 | AdaptiveCheckpoint v1 | Selectively ported |
| #82–#84 | Fault injection, abrupt process termination and concurrent readers/writers | Consolidated into checkpoint module |
| #95 | Post-rename durability uncertainty classification | Added to checkpoint module |
| #72 | Phase 5.5 Shadow remediation and read-only cgroup evidence | Selectively ported |
| #74 | Deterministic vertical-cycle probe and limits | Ported |
| #135/#137/#126 | Durable feedback contract, implementation and restart/replanning regression | Ported selectively in PR #41, included in this consolidation |

The upstream repository's CI/host reports are provenance. Only the fork's own exact-head workflows can approve this branch.

## 5. Validation matrix

| Requirement | Evidence in this branch | Class | Current acceptance |
|---|---|---|---|
| Temporal provider evidence → Allostasis | Existing temporal convergence APIs and prior fork CI/host evidence | Software + prior host read-only snapshot | Reuse; no duplicate implementation |
| Adaptive checkpoint encode/decode/restore | Rust unit tests and two-process probe | Software + process integration | Pending fork CI |
| Checkpoint persistence fault boundaries | injected partial/full write, file sync, rename, directory-sync ambiguity | Deterministic fault injection | Pending fork CI |
| Abrupt checkpoint writer termination | child-process exit at four save stages | Process-level integration | Pending fork CI |
| Concurrent checkpoint saves/read | eight writers and one reader | Concurrency test | Pending fork CI |
| Phase 5.5 safety | Shadow decision tests and cgroup identity/telemetry parser tests | Software tests | Pending fork CI |
| Complete BA Core vertical slice | `adaptive_vertical_cycle_probe` | Synthetic deterministic probe | Pending fork CI |
| Durable K.BA feedback and restart/replan | Rust 1.75 host + SQLite crash/replan suites | Software/process integration | Prior PR #41 HEAD passed; rerun required on this unified PR HEAD |
| Zyphon finite-cgroup adaptation | Not included | Physical host | NOT RUN |
| Causal intervention benefit | Not included; no actuator | Real workload experiment | NOT RUN |
| Independent source review | Not yet available | Independent verifier | PENDING |

## 6. Explicit exclusions

This increment does not:
- create a daemon or autonomous polling cadence;
- modify cgroups, scheduler, firmware, power settings or hardware;
- execute a remediation candidate;
- provide Guardian/leases/compare-before-restore/rollback (Phase 5.6);
- implement controlled memory.high actuation (Phase 5.7);
- provide GPU/thermal/energy actuation;
- integrate Ollama or model download/selection;
- claim causal workload improvement or production/commercial readiness.

## 7. Remaining gates after software integration

1. Independent review of checkpoint serialization, replay invariants, cgroup identity and Shadow safety.
2. Repeated live-provider read-only runs on Zyphon with finite delegated cgroup bounds and explicit workload instrumentation.
3. Measured runtime overhead (CPU, RSS, I/O, wakeups and energy where attributable).
4. Durable owner/profile registry and a separately specified Bridge contract from accepted task outcomes to K.BA feedback; do not convert Shadow eligibility into success feedback.
5. Phase 5.6 Guardian/journal/lease/compare-before-restore design and validation before any actuator.
6. Only then a narrow Phase 5.7 closed-loop experiment in a disposable delegated cgroup with bounded memory.high and verified independent rollback.

## 8. Exit rule

The v1 software cycle may be called **integrated in Shadow Mode** only when all fork workflows pass on one exact HEAD, the checkpoint and vertical probes execute, the durable K.BA restart/replanning regression passes on that same HEAD, and an independent reviewer marks the source review PASS.

It must not be called autonomous, physically adaptive, causal, production-ready or market-ready until the later gates above are passed.


## 9. Exact-HEAD fork CI — 2026-12-06

Software validation completed successfully on code/test HEAD `0f3dd0eae4629d1c72f917a6717524fd3c674423`.

- Adaptive Cycle v1 on Rust 1.75/stable: passed formatting, Clippy, all BA Core targets, vertical probe, checkpoint capture/verify in separate processes and GPL validation.
- BA Core Rust 1.75/stable: passed.
- BA Core ↔ K.BA Bridge Rust 1.75: passed K.BA, BA Core and Bridge formatting/Clippy/tests plus EnvironmentalSeries help-only and runner safety contracts.
- K.BA Runtime and durable feedback: passed Rust 1.75/stable and Python/SQLite crash recovery; crash suite reported 42 passed.
- Evidence-driven K.BA post-restart re-planning: passed.
- RAPL collectors and GPL-only policy: passed.

Run IDs and detailed scope are maintained in [BA_ADAPTIVE_CYCLE_VALIDATION_RECORD_2026-12-06.md](BA_ADAPTIVE_CYCLE_VALIDATION_RECORD_2026-12-06.md).

The PR remains Draft pending independent source review. Consolidated Zyphon validation, causal workload benefit, measured overhead, Guardian/lease rollback and market/product acceptance are not established. This v1 remains caller-owned and Shadow-only; no host actuation is enabled.
