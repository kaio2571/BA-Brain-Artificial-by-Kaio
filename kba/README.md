# K.BA Runtime 0.5 — standalone operational foundation

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

This directory contains the independently buildable Rust operational runtime
and bounded local JSONL host used by the Brain Artificial (BA) project.

## Build and validate

```bash
cd kba
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
cargo build --release --bin kba-runtime-host
```

The host speaks protocol v2 over stdin/stdout. Each request is one bounded JSONL
record; stdout is reserved for protocol responses. Python callers may use
`kba_bridge.KbaRuntimeClient` to supervise the local process and correlate
requests and responses.

## Python persistence boundary

`kba_bridge.KbaMemoryStore` stores versioned cognitive-network snapshots and
metadata-only event records in a local SQLite database. Writes use transactions,
snapshot/event payload hashes are checked on read, and the default local path
uses private directory/file permissions on POSIX systems. Free-text feedback
notes and conversational/document payload fields are rejected or removed before
persistence.

This store persists the K.BA cognitive network and validated feedback metadata.
It is **not** the NeuralDNA execution-reliability ledger, a BA Core telemetry
database, or a synchronized multi-device memory system. Its per-record hashes
are integrity checks, not signatures or a cryptographically chained event log.

### Feedback idempotency and recovery

The stable feedback identity is the tuple
`(validation_ref, capability_id, component_id)`. The caller/orchestrator must
reuse the same `validation_ref` when retrying one evaluation. Repeating the
same outcome is a no-op and returns `already_applied=true`; reusing that identity
for a different outcome is rejected. The idempotency window is bounded by the
recent 4096 feedback records retained in the cognitive network. References must
be unique for each evaluation of a given capability/component route.
New feedback references are limited to 256 UTF-8 bytes and optional notes to
1,024 bytes, bounding retained feedback metadata and the 4,096-record history.

If the Rust host applies feedback but the subsequent SQLite write fails, the
Python client retains the pending identity, rejects other feedback/state
mutations, and permits a retry of that same evaluation. The host then reports
the prior application without changing weights or counters, and the client
persists the current snapshot with a `feedback_reconciled` event. The snapshot
and event are committed in one SQLite transaction. A process restart before a
successful commit loses the unpersisted in-memory mutation; the caller can
safely retry the same reference against the last committed snapshot.

A failed `network_synced` snapshot write has a parallel recovery rule. The client
retains a digest of the exact serialized state, blocks different state updates
and feedback, and allows only that same state to be retried. The retry writes a
`network_reconciled` event and clears the pending state marker only after the
SQLite transaction commits.

### Semantic identity for learning carry-over

Learning is carried across a fresh state only when the complete definitions of
the connection's endpoint capabilities and components are unchanged, not merely
when their IDs match. A changed component/capability definition invalidates
feedback history and learned weights/counters for routes touching that node.
Unchanged routes continue to retain their learned state. Reusing an ID for a
different semantic implementation therefore does not inherit prior route evidence.

## Deliberate integration boundary

This extraction includes only the standalone Rust runtime, local host, Python
process client and cognitive-memory store. It excludes adapters and ACCA/NAPA
flow modules that depend on the larger application packages not present in the
current `main`. It also does not yet consume BA Core `SelfModelSnapshot`
objects, import physical telemetry, control hardware, or demonstrate the
complete Evidence-Driven Adaptation cycle.

Those connections require a separate typed integration and host-level
validation. Resource budgets in this runtime remain logical reservations, not
kernel quotas or hardware enforcement.

## Governed adaptive middleware candidate (PR #10)

The feature branch `feat/adaptive-middleware-governed-v0.1` adds a first governed execution path:

- `Guardian` evaluates typed action proposals and returns Permit, Deny or RequireHuman. Irreversible actions are denied; privileged actions require human review. Mutations require fresh evidence plus an injected trusted `EvidenceAuthority`; `Guardian::new` has no authority and fails closed for mutations.
- `DecisionJournal` is a separate append-only event stream in the Execution Ledger's protected SQLite database. It has its own table, sequence and hash chain; the schema migration is v1 → v2.
- `ExecutionLeaseManager` supports finite TTL, renewal and cooperative cancellation. An expired lease signals its `ExecutionControl`, but its reservation remains held until the owner drops the lease handle.
- `CognitiveRuntime::execute_governed_with_ledger` writes proposal/decision events, blocks deny/approval-required actions before adapter invocation, uses finite leases, and records lease and execution observations.

This candidate is **not yet integrated into `main`**. See [K.BA Adaptive Middleware v0.1](../docs/KBA_ADAPTIVE_MIDDLEWARE_V0.1.md) and [PR #10](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/10).

The Host JSONL query surface remains read-only. This PR defines the `EvidenceAuthority` injection contract but does not ship a production cryptographic verifier or key-management service; the fixture verifier exists only in tests. Leases remain process-local logical reservations, not kernel quotas or physical resource enforcement. This change does not collect hardware sensors or write to cgroups, kernel, firmware or hardware.


## Rust Execution Ledger — schema v3

O Rust Execution Ledger é distinto do `kba_bridge.KbaMemoryStore` Python descrito acima. O schema v3 adiciona `developmental_snapshots`, um arquivo append-only para payloads BA opacos, com schema/domain/artifact identifiers, digest SHA-256, hash-chain, referência opcional ao snapshot pai e faixa de sequências Journal. A gravação do snapshot e dos eventos `DomainSnapshotCommitted` correlacionados ocorre em uma transação SQLite; migrações v1/v2→v3 preservam as tabelas operacionais existentes.

O Ledger valida envelope, limites, integridade e correlação, mas não interpreta a semântica dos bytes. Essa validação pertence ao BA Core/Bridge. A API de snapshots não é exposta pelo Host JSONL; as consultas do host continuam read-only. A implementação P2 que serializa identity, DevelopmentalMemory, Connectome e phenotype no Bridge está em PR #17; CI passou no commit de código `76d8e4f`, revisão/merge pendentes. O restore read-only, reconciliação global e crash injection continuam pendentes.
