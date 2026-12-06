# BA Evidence-Driven Adaptation — K.BA Persistent Learning Cycle v0.1

> Port seletivo no fork `kaio2571/BA-Brain-Artificial-by-Kaio`, baseado no upstream PR #126. A validação sintética upstream é preservada como proveniência; a validação do fork será registrada em seu próprio SHA e workflows.

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Objective

Demonstrate that feedback carrying a validation reference can change a K.BA
route, that the resulting cognitive network is persisted by the existing
SQLite memory store, and that a new K.BA host process restores the prior route
evidence before planning a comparable request.

This is a narrow synthetic vertical slice, not the complete BA
Evidence-Driven Adaptation v1 milestone.

## Existing components reused

- K.BA Rust JSONL host: state replacement, planning, feedback recording,
  network restoration and network export.
- `AdaptiveCognitiveNetwork::record_evaluated_feedback`: rejects empty
  validation references, updates the typed capability/component support edge,
  increments its observation/success counters and appends structured feedback.
- `KbaRuntimeClient`: sends feedback to the Rust host and exports the network
  after a successful feedback call.
- `KbaMemoryStore`: stores versioned network snapshots and metadata-only
  events in SQLite, verifies payload hashes on load, and strips free-form
  feedback notes before persistence.
- PR #125 resource bridge: separately validates that BA Core cgroup evidence
  can cap K.BA RAM admission and change the selected executable fallback.

No second memory store or duplicate sensor implementation is added.

## Test sequence

1. Start the real `kba-runtime-host` process with a fixed 200-byte RAM planning
   snapshot and two eligible routes.
2. Confirm that the initially higher-priority 180-byte route is selected over
   the 80-byte route.
3. Submit feedback with an empty validation reference and verify that the host
   rejects it and the SQLite memory receives no feedback event.
4. Create a deterministic synthetic validation record, hash its canonical
   representation, and submit the resulting non-empty reference with
   successful feedback for the compact route.
5. Verify that the route weight moves from 0.5 to 1.0 and that the next
   comparable plan selects the compact route.
6. Close the host and memory store. Start a second host process, restore the
   persisted network before synchronizing a fresh operational state, and
   verify that the same request class selects the compact route after restart.
7. Reopen SQLite and verify that the feedback reference and route evidence
   survive, while free-form notes are absent.

The Rust host and SQLite store are real processes/storage in the CI test; the
resource snapshot, evaluation outputs and validation reference are synthetic
fixtures.

## Evidence boundary

- This proves persistence and reuse of a validated test signal in K.BA routing
  under a controlled deterministic scenario.
- It does not prove real model quality improvement, physical hardware behavior,
  autonomous validation of arbitrary references, or generalization to unseen
  workloads.
- The host currently requires a non-empty `validation_ref`; it does not
  dereference or cryptographically verify an external record. The
  orchestration layer remains responsible for validating evidence before
  feedback submission.
- Per-event SQLite hashes are integrity checks, not signatures or a
  tamper-proof cryptographic chain.
- PR #125 separately verifies the BA Core cgroup → K.BA RAM admission → planner
  → controlled execution path using synthetic telemetry and a no-op executor.
  This test verifies the subsequent feedback → persistent memory → restore →
  replanning path. The two gates together are not yet a physical-host
  Evidence-Driven Adaptation demonstration.

## 2026-11-26 — Durable Feedback Ledger integration

In the upstream repository this regression is a dependent test follow-on to PR #137, which adds the
crash-safe feedback ledger on top of the bounded physical-executor chain in
upstream PR #131. The fork port preserves the K.BA host, SQLite cognitive store and
namespace; no second memory database is introduced.

The failure-injection seam in this test targets
`KbaMemoryStore.commit_feedback_operation()`, not the legacy
`save_network()` path. It simulates an SQLite completion failure after the
Rust host has applied the feedback. The exact retry is then recognized as
already applied, completes the pending ledger operation, and records
`feedback_reconciled` rather than a second `feedback_applied` event.

The crash/restart proof is provided separately by the ledger regression suite
in PR #137, which uses subprocess termination and explicit `SIGKILL` of the
Rust host before dispatch, after host mutation, during the SQLite transaction,
and after commit before the caller receives its response. The test in this
document remains the evidence-driven feedback → persistence → restart →
replanning vertical slice; it is not a substitute for the dedicated crash
matrix.

The combined PR workflow runs the K.BA Rust checks, SQLite ledger/crash
regressions, this evidence-driven replanning test and License Policy against
the exact retargeted source context.

## Promotion gate

Do not promote this test fixture or its feedback policy into the operational
runtime until actual adapters supply independently validated execution
outcomes, evidence provenance is checked by the orchestrator, and a host-level
test confirms safe behavior under real resource pressure.


## 2026-11-26 — Revalidated base and explicit crash boundary

This follow-on now targets PR #137 at exact base SHA
`63b501679e0a120d4134ea6015841d728d02176b`. The ledger regression suite
distinguishes two separate process-termination points:

1. After the Rust host returns from `record_feedback`, before the
   post-mutation `export_network` call.
2. After the post-mutation `export_network` returns, before
   `commit_feedback_operation()` begins its SQLite transaction. The test
   asserts that the two expected exports occurred, that the second exported
   network contains version 8 and one feedback-history entry, and that the
   process is terminated before the commit method is entered.

Both cases restart the client and Rust host, restore the previous committed
snapshot, replay the pending intent, and assert one resulting observation and
one learning update.

The same ledger test suite now reads the effective SQLite connection PRAGMAs
and asserts `journal_mode=DELETE` and `synchronous=FULL` (SQLite numeric
value 2). This is a separate store-configuration assertion, not inferred from
the code text.

The combined workflow on the refreshed #137 base is required before this
integration is considered current. Its CI fixtures remain synthetic; no
physical-host learning claim is added.


## 2026-11-26 — Exact successor-version recovery guard

The current #137 base is now `2a7bd2e944301bf9d1ad3961cf7653434b312bf0`.
Both the K.BA client and the SQLite store require the post-feedback network
version to equal exactly `expected_network_version + 1`. A network that
contains the feedback identity but still has the original version is treated
as `recovery_conflict`; the pending ledger row and last committed snapshot
remain unchanged.

The ledger regression suite includes a direct-store test for this inconsistent
state in addition to the client-level fail-closed test. This follow-on must be
re-run against the refreshed base before the combined persistence/replanning
chain is current.


## 2026-11-26 — Revalidação sobre o Ledger v0.1 auditado

A base desta regressão é agora PR #137 no HEAD exato
`35149c9caabffe8d98544bd0d60fd2fda6337648`.

O ledger nessa base também:
- executa `PRAGMA integrity_check` ao abrir o banco;
- recusa preparação quando `expected_network_version` não tem sucessor dentro do SQLite INTEGER assinado;
- rejeita startup recovery com mais de uma operação pending antes de aplicar qualquer uma;
- mantém pending em erro de transporte e persiste rejeição determinística;
- valida tipo/tamanho de identidade, outcome e learning rate finito;
- preserva a mesma operation_id em retry da mesma intenção pending.

A regressão combinada #126 deve passar no HEAD exato desta branch, com base #137
`35149c...`, antes da cadeia ser considerada revalidada. As evidências seguem
sintéticas: não atribuem melhoria adaptativa causal nem equivalem aos Gates
físicos A/B/C.
