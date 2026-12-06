# K.BA Durable Feedback Ledger — Crash-Safe Design v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Status

**Contrato upstream auditado; port no fork em validação.** Este documento define a extensão v0.1 de recuperação de crash para o SQLite cognitivo K.BA e o protocolo Python/Rust. A implementação de referência está na [PR upstream #137](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/137), baseada na #131. O fork carrega um port seletivo na branch `feature/kba-durable-feedback-ledger-v0.1`; os resultados upstream são proveniência, não validação do fork. Revisão independente, CI do fork, execução no host-alvo e aceite de produção continuam sendo gates separados.

The scope is intentionally narrow: make one validated feedback operation recoverable across process crashes between host-side plasticity mutation and durable SQLite commit. It does not authenticate external validation evidence or establish autonomous learning quality.

**Implementation acceptance matrix:** [K.BA Durable Feedback Ledger v0.1 — Acceptance Matrix](KBA_DURABLE_FEEDBACK_LEDGER_ACCEPTANCE_MATRIX_V0.1.md). The matrix records the exact implementation HEAD, CI run, source locations, regressions, and promotion boundaries.

## Proveniência do port no fork — 2026-12-06

Fontes upstream inspecionadas:
- Especificação e matriz: PR #135, HEAD `3d82cbf4da6e367e73f4eb4a4b2b843e8fabf616`.
- Implementação de referência: PR #137, HEAD `35149c9caabffe8d98544bd0d60fd2fda6337648`.
- Regressão de reinício e replanejamento: PR #126, HEAD `eecffb2c5d8e86b86df7073838d4a172e51f46cf`.

O port preserva as APIs read-only do Execution Ledger e a configuração explícita `execution_ledger_path` que já existiam no cliente do fork. Não é merge da branch upstream nem importação integral da PR #131. Toda alegação de aceite para o fork deve apontar para o HEAD e workflows deste repositório.

## Audited baseline

The design is based on the current K.BA runtime source in PR #123 (HEAD
`940ea45fbd71855a01c37fb2a75aa910b7ee93d2`) and the evidence-driven persistence
regression in PR #126 (HEAD
`bc178836404c30554341328616f16e9e2d07512c`).

Current behavior:

1. `KbaRuntimeClient.record_feedback()` sends feedback to the Rust host.
2. `RuntimeHost` mutates its in-memory `AdaptiveCognitiveNetwork`.
3. The Python client exports the network and invokes `KbaMemoryStore.save_network()`.
4. `save_network()` atomically commits the cognitive snapshot and a metadata-only event in SQLite.

The snapshot/event transaction is atomic, but it begins after the host mutation. The pending recovery marker (`_pending_feedback_identity`) currently exists only in Python client memory. The Rust host deduplicates by
`(validation_ref, capability_id, component_id)`, using the feedback history retained in the network (up to 4,096 records).

PR #126 verifies a persistence failure followed by an exact retry in the same live client/host session, and then verifies restoration after the successful reconciliation. It does not terminate both processes in the mutation-to-SQLite-commit interval. A process crash in that interval can therefore discard the uncommitted host mutation without leaving a durable record that recovery is required.

## Design goals

- Persist the intent before dispatching a mutating feedback command to the Rust host.
- Recover pending operations after a process restart without applying plasticity twice.
- Atomically commit the resulting network snapshot, its event record, and the operation's terminal ledger state.
- Detect conflicting reuse of one feedback identity, including a changed outcome or learning rate.
- Preserve the existing SQLite database, namespace model, snapshot integrity checks, privacy filtering, and bounded diagnostic event history.
- Keep the existing Rust host and Python client responsibilities explicit.
- Fail closed when ledger integrity or recovery state cannot be established.

## Non-goals and evidence boundaries

This ledger does **not**:

- authenticate or dereference `validation_ref`; the caller/orchestrator still owns evidence validation and provenance;
- make a hash into a signature or tamper-proof audit chain;
- prove that a model produced a better answer or generalized to another workload;
- provide a distributed transaction across SQLite, the Rust process, hardware, or another machine;
- guarantee recovery from database corruption, storage-device loss, or arbitrary power failure beyond the durability guarantees of SQLite, the filesystem, and the host;
- solve state-sync crash consistency for `replace_state()` in this version;
- introduce a second memory database or replace NeuralDNA.

The intended guarantee is **durable intent + at-least-once dispatch + idempotent application + atomic local commit**, under a single-writer namespace contract. Do not describe this as universal distributed exactly-once execution.

## Data minimization and storage-protection boundary

V0.1 provides **content minimization**, not encryption or physical sanitization:

- The feedback ledger stores only typed replay fields; free-text notes, prompts, conversation bodies, and raw documents are excluded from its request payload and event summary.
- On POSIX, the database file is set to mode `0600`. This is a local filesystem permission, not encryption, host-wide access control, or protection from privileged processes and other code running as the same user.
- The store configures `PRAGMA foreign_keys=ON`, `PRAGMA secure_delete=ON`, `journal_mode=DELETE`, and `synchronous=FULL`. The current regression explicitly asserts `journal_mode` and `synchronous`; the other configured flags are not all separately asserted by that PRAGMA test.
- The v0.1 database is **not encrypted at rest**. No encryption/key-management layer is implemented by this contract.
- `secure_delete=ON` is not a guarantee of physical erasure on SSD/flash, copy-on-write filesystems, snapshots, backups, or storage-controller remapping.

Do not use “encrypted”, “cryptographically erased”, or “securely wiped” to describe this release. Any future encryption-at-rest requirement needs a separate design for key generation, custody, rotation, backup, migration, and recovery before implementation.

## Proposed SQLite schema v2

Keep `cognitive_snapshots` and `cognitive_events`. Add a dedicated table, for example
`cognitive_feedback_operations`, in the same database:

| Field | Purpose |
|---|---|
| `operation_id` | Stable UUID generated once and persisted before host dispatch |
| `namespace` | Existing cognitive-memory namespace |
| `validation_ref` | Caller-supplied evaluation reference; identity, not proof |
| `capability_id` | Typed capability target |
| `component_id` | Typed component target |
| `outcome` | Normalized feedback outcome |
| `learning_rate` | Exact numeric value used for the operation |
| `request_sha256` | Digest of canonical, semantically relevant request fields |
| `request_json` | Minimal replay payload; no notes or free-form content |
| `status` | `pending`, `committed`, or `rejected` |
| `result_json` | Normalized host result when committed |
| `error_code` | Stable rejection code when rejected |
| `created_at`, `updated_at`, `completed_at` | UTC audit timestamps |

Required constraints:

- Primary key or unique constraint on `operation_id`.
- Unique semantic identity on
  `(namespace, validation_ref, capability_id, component_id)`.
- Index pending operations by `(namespace, status, created_at, operation_id)`.
- Foreign-key or equivalent namespace consistency checks where applicable.
- Validate field types, lengths, outcome domain, and finite `learning_rate` before insert.
- The canonical request digest must include every field that changes plasticity, including outcome and learning rate. A repeated semantic identity with a different digest is a conflict, not a new operation.

The operation identifier is an audit/recovery handle. The existing Rust idempotency tuple remains the host-side compatibility key for v0.1. A future protocol revision may pass `operation_id` explicitly to the host, but that is not required to close the present process-crash gap if pending operations are replayed against the last committed snapshot.

### Retention

Keep the existing `MAX_EVENTS = 10_000` policy for diagnostic events. It must not delete feedback-operation identity records.

In v0.1, committed and rejected operation identities are retained as deduplication tombstones. Pending records are never automatically pruned. Do not claim an unbounded deduplication guarantee if an implementation later adds compaction or retention; such a policy must preserve tombstones or define an explicit replay horizon.

### Pending-operation cardinality

V0.1 intentionally permits **at most one pending feedback operation per namespace**. The store must reject a second distinct intent while one operation is unresolved, using a stable `pending_operation_exists` error. The exact same semantic identity and request digest may reopen/return the existing pending operation for retry.

This serializes learning mutations and avoids needing to define how several operations prepared against the same network version are ordered or rebased. Once the pending operation commits or is durably rejected, the next intent may be prepared. Multiple pending operations and ordered batch recovery are explicitly deferred to a future protocol version.

## Operation protocol

### 1. Prepare — durable before mutation

Add a transactional store operation such as
`prepare_feedback_operation(feedback, learning_rate)`:

1. Validate the feedback identity and finite learning rate.
2. Build a minimal canonical payload containing only the fields required to replay the evaluation. Strip `notes` and all free-form user content.
3. Compute the request digest.
4. Start `BEGIN IMMEDIATE`.
5. Look up the semantic identity.
   - If absent, insert a new `pending` operation with a stable `operation_id`.
   - If present with the same digest, return its current state.
   - If present with a different digest, reject with a stable identity-conflict error.
6. Commit the pending intent before sending any mutation command to the host.

An operation already marked `committed` must be returned from the ledger without redispatching feedback. A `rejected` operation must return its durable rejection; corrected evaluation evidence must use a new unique `validation_ref`.

### 2. Apply — idempotent host mutation

For a newly prepared or pending operation, send the stored normalized payload to the Rust host. Reuse the existing host idempotency identity
`(validation_ref, capability_id, component_id)`.

- A retry while the same host process is alive must be a no-op if the host already applied the identity.
- After a process crash, the old in-memory host state is gone. The new host restores the last committed snapshot, synchronizes the current operational state, and then replays the pending operation once.
- Transport errors and ambiguous timeouts leave the operation `pending`; they must not be converted into a permanent rejection.
- A deterministic host validation rejection may transition the operation to `rejected`.

### 3. Commit — one SQLite transaction

After successful host application, export the network and add a transactional store operation such as
`commit_feedback_operation(operation_id, network, result)`.

One `BEGIN IMMEDIATE` transaction must:

1. Read and validate the pending operation record, including its canonical request digest, namespace and endpoint fingerprints.
2. Validate and privacy-filter the exported network.
3. Require the exported network version to equal exactly `expected_network_version + 1`, using checked arithmetic and failing closed if the successor cannot be represented. The original expected version is never sufficient to commit, even if the same feedback identity appears in the exported history.
4. Verify that exactly one feedback-history entry matches the operation identity and exact outcome.
5. Upsert `cognitive_snapshots`.
6. Insert one metadata-only `cognitive_events` record linked to the operation identifier.
7. Change the operation from `pending` to `committed`, storing the normalized result and completion timestamp.
8. Commit all changes together.

If this transaction fails or the process terminates before commit, SQLite must expose the previous committed snapshot and the operation must remain `pending`. If it commits, both the new snapshot and terminal operation state must be visible. There must be no observable state in which the snapshot includes the feedback but the operation remains pending, or vice versa.

Use a deterministic event identifier derived from or linked to `operation_id` so a recovery attempt cannot create duplicate committed event rows.

### 4. Startup recovery

The host cannot replay feedback until it has a current operational state. Therefore:

1. Open and integrity-check the SQLite store.
2. Restore the last committed learning snapshot into the Rust host.
3. Apply the new operational state using the existing state-reconciliation contract.
4. Query the namespace's pending feedback operation. More than one pending row is a ledger invariant violation: fail closed and expose a recovery error without applying any operation.
5. If one pending operation exists, replay that single operation through the same prepare/apply/commit path.
6. Permit the normal post-startup mutation path only after recovery reaches a known state.

If recovery fails, preserve the pending row, expose a structured recovery-required error, and do not silently discard or skip the operation. Read-only planning policy during an already-running session with a pending operation must remain explicit; mutating feedback and state synchronization must not bypass the pending operation.

## Replay precondition and stale-evidence barrier

A durable pending intent must be bound to the exact learning state against which
its external evaluation was produced. A stable tuple of IDs alone is not enough:
the current host verifies that the capability/component exist and are connected,
but it does not prove that their definitions are unchanged since evaluation.

### Prepare-time binding

Before inserting a new pending intent:

1. Export the current host network through the read-only `export_network` command.
2. Validate that the referenced capability and component exist, are enabled, and
   that the component still supports the capability.
3. Persist `expected_network_version` from that exported network in the intent.
4. Persist deterministic digests of the capability and component definitions
   after canonical serialization. These digests are additional diagnostics and
   must not replace the version precondition in v0.1.
5. Only then commit the pending intent and dispatch the feedback mutation.

The export and prepare sequence must occur while the namespace's single-writer
lock is held. No state replacement or other feedback mutation may occur between
the version read and the intent commit.

### Recovery-time binding

After restoring the last committed snapshot and applying the current operational
state, export the current network before replaying each pending operation.

- If the operation identity and exact outcome are already present in the live
  host, treat it as the same-session post-mutation retry only when the current
  version is exactly `expected_network_version + 1`; export and atomically
  commit that state.
- Otherwise, replay is permitted only when the current network version equals
  `expected_network_version` and the endpoint definitions still match the
  stored digests.
- If the version is lower, higher, overflowed, or the endpoint digests differ,
  do not replay, do not mark the operation rejected or committed, and do not
  discard the intent. Preserve it as `pending`, expose a structured
  `recovery_conflict`, and require explicit operator/orchestrator reconciliation.

This exact-version policy is deliberately conservative. Changes to dynamic
resource estimates or metadata can increment the current network version even
when they would not change semantic identity. Such a case may require manual
reconciliation in v0.1. A later immutable semantic fingerprint can narrow this
false-positive boundary without weakening the stale-evidence barrier.

### Required stale-evidence regression

Add a process-level test that:

1. Commits a pending feedback intent against version N and records the endpoint
   digests.
2. Terminates the client/host before the operation is committed.
3. Changes a component or capability definition while preserving its typed ID,
   then starts a new host and synchronizes that current state.
4. Verifies recovery returns `recovery_conflict`, leaves the operation pending,
   and does not change route weights, observations, successes, or network
   plasticity.
5. Verifies an exact unchanged definition at version N can recover successfully.

The SQLite `INTEGER` columns that persist network versions use the
signed 64-bit range. Therefore `SQLITE_INTEGER_MAX = 2^63 - 1` is the v0.1
persistence ceiling, even if the Rust host represents versions as `u64`.
Prepare must fail before inserting a pending intent when
`expected_network_version >= SQLITE_INTEGER_MAX`, because no representable
successor exists. Client and store must use checked arithmetic and the same
SQLite boundary; a successor outside this range must never reach commit.

## Single-writer requirement

SQLite transaction serialization alone is insufficient to protect the cognitive snapshot from two independent host processes that each hold stale in-memory network state.

V0.1 must enforce one active writer per database namespace across processes, using a process-exclusive lock or a properly fenced database lease. The lock must be released automatically when its owning process exits; acquisition failure must fail closed. A stale owner must not be able to overwrite a snapshot after another owner takes over.

Do not advertise multi-process concurrent writers until there is a dedicated implementation and race/crash test proving the fencing behavior. Concurrent calls through one client remain serialized by the existing client lock.

## Crash-state matrix

| Termination point | Durable state after restart | Required recovery |
|---|---|---|
| Before intent commit | No operation; no host mutation dispatched | Caller may submit again |
| After intent commit, before host dispatch | Pending intent; old snapshot | Replay once |
| After host mutation response, before post-mutation export | Pending intent; old snapshot | Restore old snapshot, replay once |
| After post-mutation export returns, before SQLite transaction begins | Pending intent; old snapshot | Restore old snapshot, replay once |
| During atomic SQLite commit | Either old snapshot + pending, or new snapshot + committed | Follow the visible transaction outcome |
| After commit, before caller receives response | New snapshot + committed operation | Return stored result; do not redispatch |

## Failure-injection and regression requirements

The implementation PR must include deterministic tests for:

1. Schema v1 → v2 migration preserving existing snapshots, event hashes, namespace isolation, and permissions.
2. Intent is durable before the host receives `record_feedback`.
3. Crash after intent commit but before host dispatch; restart replays once.
4. Process termination after the Rust host returns from `record_feedback` but before the post-mutation `export_network` call; restart restores the previous snapshot, replays, and records exactly one observation and one learning update.
5. Process termination after the post-mutation `export_network` returns and before `commit_feedback_operation()` begins its SQLite transaction; the test must assert that the exported network contains the mutation and that the commit function has not started. Restart restores the previous snapshot, replays, and records exactly one observation and one learning update.
6. Process termination after snapshot/ledger commit but before the caller observes success; restart returns the stored result without another host mutation.
7. SQLite commit failure leaves the operation pending and the prior snapshot intact.
8. Exact retry is idempotent; conflicting outcome or learning rate is rejected.
9. A second distinct pending operation is rejected while the first remains unresolved; the first operation remains intact. After it reaches a terminal state, a new intent may be prepared.
10. A committed operation remains deduplicated even after its diagnostic event is pruned and its entry has fallen out of the Rust network's 4,096-record feedback history.
11. Concurrent writer acquisition fails closed; after lock ownership changes, a stale store object without the lock cannot write a newer snapshot.
12. Payload/hash corruption blocks replay and leaves the stored evidence untouched.
13. Free-text notes, prompts, conversation content, and raw documents never enter the ledger payload or event summary.
14. The opened SQLite connection reports `PRAGMA journal_mode=DELETE` and `PRAGMA synchronous=FULL` (numeric SQLite value `2`) under the configured store.
15. Startup executes `PRAGMA integrity_check` and refuses a structurally corrupt SQLite database before schema initialization or feedback replay.
16. More than one `pending` operation in a namespace is treated as a ledger invariant violation; recovery fails closed before applying any operation.
17. Repeating the same pending semantic identity and canonical request digest returns the same operation identifier; ambiguous transport failure preserves `pending`; deterministic host rejection persists `rejected` and retry returns that durable rejection without redispatch.
18. Feedback preparation rejects a network version at `SQLITE_INTEGER_MAX` before creating a pending intent, because its successor cannot be represented in SQLite `INTEGER`.
19. Invalid identity types/lengths, unsupported outcomes, and non-finite or out-of-range learning rates are rejected before any pending row is inserted.

Crash tests must use subprocess boundaries and deterministic synchronization/failpoints in test code. A same-process exception followed by a retry is not a substitute for terminating and restarting both the client and host.

## Acceptance criteria

The v0.1 implementation is acceptable only when:

- schema migration is backward compatible with existing v1 databases;
- pending intent is committed before the host mutation;
- snapshot + event + operation completion are atomic in one SQLite transaction;
- the SQLite store itself, not only the client, enforces the exact `expected_network_version + 1` commit precondition;
- process-crash tests cover every row in the crash-state matrix;
- repeated requests do not increment network version, observation counters, success counters, or weights more than once;
- completed operation identities outlive the bounded diagnostic event history and the 4,096-entry in-memory feedback window;
- pending recovery is fail-closed and observable;
- single-writer fencing is tested across independent processes;
- Rust/Python CI passes on the exact PR HEAD;
- the documentation continues to distinguish synthetic crash-injection tests from any physical-host evidence.
- privacy claims are limited to payload minimization, tested file permissions, and explicitly configured SQLite pragmas; no encryption-at-rest or physical-erasure guarantee is implied.

## Promotion boundary

This proposal does not authorize merging #123, #125, #126, #131, #132, or #133; changing `main`; activating production behavior; or broadening hardware actuation. The implementation should be a separate reviewable PR stacked on the integration chain that includes the K.BA runtime, BA Core bridge, and bounded physical executor. Promotion requires independent source review and exact-head CI before any merge decision.


## Deferred operational hardening beyond v0.1

The following work is not part of v0.1 acceptance and must be completed before claiming long-term, continuous, or production-grade operation:

1. **Growth benchmark:** measure `cognitive_feedback_operations` at 10,000, 100,000, and 1,000,000 operations; record database size, approximate bytes per operation/tombstone, open time, and `PRAGMA integrity_check` duration under reproducible cold/warm conditions.
2. **Retention/compaction:** design archival or compaction that preserves deduplication tombstones, or formally define a replay horizon and the corresponding guarantee. Do not prune `committed`/`rejected` identities without a safe replacement.
3. **Backup/restore:** document and test backup consistency, restore, post-restore integrity verification, disk-full behavior, permission failures, read errors, and logically corrupt database recovery.
4. **State-sync crash safety:** specify `replace_state()` in a separate protocol and crash matrix. Do not silently extend the feedback ledger guarantee to state synchronization.
5. **Validation-reference trust:** define who issues `validation_ref`, its uniqueness scope, immutability, retry semantics, lifecycle, and whether/how authenticity is established. The ledger currently treats it as caller-supplied identity, not authenticated evidence.

These items are long-term hardening work. They do not invalidate the bounded v0.1 software acceptance above, but they block claims of long-term operational robustness and production readiness.
