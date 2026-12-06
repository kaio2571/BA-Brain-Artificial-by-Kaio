# BA Phase 5.5 — Adaptive Remediation Runtime v1
## Design Gate and Shadow-Mode Architecture

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## 1. Status and architectural placement

**Status: design contract established; initial pure Shadow Mode decision engine implemented in the PR branch. No actuator implementation is authorized by this document.**

### 1.1 Initial implementation snapshot — 2026-11-23

The first executable Phase 5.5 slice is in `ba_core::adaptive_remediation`:

- a caller-owned, in-memory workload profile registry with owner binding and strictly increasing declaration versions; the evaluator accepts the registry and target identity, resolves the profile internally, and treats absent entries as `Unknown`;
- explicit workload categories, with `Unknown` always abstaining and `InteractiveCritical` excluded from the initial memory strategy;
- caller-supplied cgroup target identity bound to the telemetry device identifier and required to match the BOOTTIME clock's boot epoch;
- qualified cgroup current/high/max and memory PSI evidence, preserving provider, scope, sample clock and sequence;
- sequence-qualified cgroup budget and conservative temporal freshness checks;
- application p99 latency, throughput and error evidence with clock-domain, freshness, cross-source skew, measurement-window coverage and replay-floor checks;
- a bounded, typed `memory.high` increase hypothesis for eligible `BackgroundPreemptible` and `BatchRestartSafe` profiles;
- explicit hard-headroom, throughput, p99 latency and error guardrails;
- deterministic shadow records preserving application measurements, per-source temporal assessments, evidence references, risks, policy version, `execution_mode=Shadow` and `action_applied=false`;
- the candidate's `maximum_duration_ms` is only a shadow evaluation horizon; it is not a lease, kernel TTL, automatic rollback or enforced expiry.

The evaluator has no filesystem, process, scheduler or cgroup-write dependency. Its operation enum contains only typed shadow operations; it cannot carry arbitrary shell commands or file paths. The first candidate is a hypothesis that a higher `memory.high` may reduce reclaim throttling; it also records the risks of higher memory use, lower hard-limit headroom and ancestor pressure. No performance benefit is inferred from this shadow result.

**Software validation:** code commit `ed053f36172e93a22c010573978d51d75b839a04` passed the BA Core workflow on Rust 1.75.0 and stable: rustfmt, Clippy, 264 library tests and 4 example tests on each toolchain. License Policy passed on the code commit. The tests cover mandatory registry resolution, owner/version controls, Unknown and InteractiveCritical abstention, boot-epoch binding, target identity mismatch, application throughput/p99 guardrails, measurement-window coverage, replay/freshness, hard-headroom constraints and evidence retention.

**Important limits of this slice:** target identity and delegated-scope attributes are caller-supplied declarations, not independently verified kernel attestations. The current Linux provider identifier `cgroup:self` is not itself a stable cgroup inode/device identity. A trusted target-identity resolver, real workload instrumentation, host runtime-cost measurements, a zero-write integration harness and independent review are still required. The tests are deterministic software fixtures, not physical-host or causal intervention evidence. This snapshot does not complete Phase 5.5 and does not unblock Phase 5.6/5.7.

Phase 5.5 follows Phase 5.3 temporal resource regulation and Phase 5.4 adaptive checkpointing. The checkpoint's target-host, two-process restore probe completed successfully on 2026-11-23. Phase 5.3 still has a finite delegated-cgroup host validation item; this remains a prerequisite for later closed-loop cgroup actuation.

Phase 5.5 builds the first caller-owned Adaptive Remediation Runtime in **Shadow Mode**. It consumes existing evidence and proposes typed, bounded strategies, but it cannot write cgroup files, kill/freeze processes, change scheduler policy, or alter host configuration.

Reuse rather than duplicate:
- hardware_telemetry and the Linux read-only providers;
- SelfModelSnapshot / SelfModelComposition;
- MetabolicBudgetPolicy and cgroup-scoped advisory budget contracts;
- TemporalAdaptiveCycle, sequence guards, freshness and clock-domain rules;
- AllostasisSystem / HomeostasisSystem;
- AdaptiveCheckpoint for acquired adaptive model state;
- VERITAS evidence and decision-audit contracts as they become available.

The BA substrate remains the adaptive/developmental system. The operational runtime may coordinate it, but resource actuation is a distinct, policy-controlled boundary. K.BA (or the repository's designated operating runtime) owns process supervision, scheduling and delegated resource access; it must not become a second homeostatic controller.

## 2. Core research question

Can BA identify a resource-specific performance imbalance, compare bounded responses, abstain when evidence or authority is insufficient, and predict which response is least harmful to the workload—before it is allowed to alter the host?

The first deliverable answers only the decision-quality part of that question. Shadow Mode records recommendations and counterfactual predictions; it does not claim that a recommendation improved the application, because no intervention was applied.

## 3. Closed-loop model and phase boundaries

The intended long-term loop is:

~~~text
OBSERVE
  -> QUALIFY EVIDENCE
  -> BUILD WORKLOAD / RESOURCE STATE
  -> DIAGNOSE THE IMBALANCE
  -> GENERATE RESOURCE-SPECIFIC CANDIDATES
  -> CHECK POLICY, AUTHORITY AND RESOURCE ENVELOPE
  -> RECORD DECISION (SHADOW MODE)
  -> OBSERVE NATURAL OUTCOME
  -> UPDATE MODEL / VERITAS EVIDENCE
~~~

In later phases, an authorized candidate may enter an execution path:

~~~text
DECISION
  -> ACTUATION HELPER
  -> VERIFY KERNEL-REPORTED STATE
  -> OBSERVE APPLICATION RESPONSE
  -> COMMIT OR REVERSE
  -> INDEPENDENT GUARDIAN RECONCILIATION
~~~

The first diagram is the Phase 5.5 deliverable. The second is a future capability and must not be enabled by this phase.

### Phase sequence

| Phase | Scope | Exit gate |
|---|---|---|
| 5.4 | Adaptive Checkpoint v1 | Software CI and target-host two-process restore; physical write-interruption testing remains hardening work |
| **5.5** | Adaptive Remediation Runtime — Shadow Mode | Typed decisions, evidence provenance, abstention, deterministic audit records and zero writes |
| 5.6 | Guardian, leases, durable intervention journal and restricted Actuation Helper | Demonstrated supervisor independence, safe reconciliation and compare-before-restore |
| 5.7 | Memory closed-loop in a delegated test cgroup | Finite cgroup validation, memory.high experiment, application SLO protection and rollback |
| 5.8 | Responsiveness and recovery benchmark | Reproducible comparisons with variance and overhead accounting |
| 5.9 | CPU and I/O strategies | Resource-specific semantics and per-device / scheduler validation |
| 6.0 | Thermal, energy and GPU adaptation | Reliable hardware-specific telemetry, controllable interfaces and safe failure semantics |

Phase 5.5 may proceed while Phase 5.4 write-interruption hardening and Phase 5.3 finite-cgroup validation continue. Neither can be silently marked complete. Phase 5.7 actuation is blocked until finite delegated-cgroup validation and the Phase 5.6 safety boundary pass.

## 4. Phase 5.5 components

### 4.1 Evidence Intake

Consumes already validated telemetry and application-performance observations. It must preserve:
- provider identity and provenance;
- resource metric, unit, scope, device and cgroup identity;
- clock domain, timestamp, resolution and sequence;
- freshness / stale / unknown / unavailable state;
- observation quality and confidence;
- whether the value is measured, estimated or inferred.

System-wide CPU pressure must not be described as BA-process CPU usage. System memory availability, process RSS, cgroup hierarchical memory accounting and device-level measurements remain distinct. A missing metric stays unknown; it never becomes numeric zero.

PSI is evidence of time lost to resource contention, not a direct substitute for application latency or throughput. Linux interfaces expose some/full stall information, rolling averages and cumulative stall time. Cgroup v2 exposes per-cgroup cpu.pressure, memory.pressure and io.pressure when supported. Phase 5.5 must preserve system and cgroup PSI as different scopes.

PSI trigger support and restrictions are kernel-version and interface dependent. The runtime must probe the running kernel and degrade to read-only sampling when a trigger cannot be registered. A proposed 10 ms Guardian heartbeat is an experimental target only; it is not the PSI sampling interval, not a hard real-time guarantee and not a default polling cadence.

### 4.2 Workload Profile Registry

Each target cgroup receives an explicit owner/operator profile:

| Profile | Meaning | Phase 5.5 treatment |
|---|---|---|
| InteractiveCritical | Latency-sensitive or user-facing workload | Strong performance protection; propose only low-risk options |
| BackgroundPreemptible | Owner-declared background work that tolerates bounded slowdown | May evaluate throttling/reclaim candidates |
| BatchRestartSafe | Owner-declared checkpointed or restartable batch work | May evaluate a wider candidate set, still under strict policy |
| Unknown | No trustworthy owner declaration or evidence | Abstain from interventions; observe only |

Profiles are declarations with provenance and scope, not guesses based on executable name, command line, RSS, CPU use or heuristics. Unknown is the default. Process names are not authority. The profile must be bound to the exact cgroup workload identity and have an explicit owner/policy source.

Phase 5.5 may emit diagnostic classifications with confidence, but those classifications cannot promote an unknown workload into an intervention-eligible profile.

### 4.3 Imbalance Diagnosis

The Decision Engine distinguishes at least:
- capacity exhaustion / hard-bound proximity;
- pressure-driven reclaim or throttling;
- CPU contention versus an application CPU-bound workload;
- I/O congestion versus workload-generated I/O demand;
- thermal throttling, only when sensor semantics and device mapping are known;
- unknown, contradictory or insufficient evidence.

A diagnosis requires matching scope and fresh evidence. It states the resources involved, time interval, confidence, supporting evidence IDs and alternative explanations. High usage alone does not imply harmful pressure.

### 4.4 Strategy Generator and Decision Engine

The engine generates a small set of typed, resource-specific candidates; it does not apply a universal remediation ladder. Candidate generation may include:
- no action / continue observing;
- adjust workload-declared concurrency or batch admission (only when the workload exposes a cooperative interface);
- bounded memory.high candidate for a delegated test cgroup;
- later resource-specific CPU or I/O candidates when their own telemetry and policy contracts exist.

The engine evaluates candidates against hard constraints first, then ranks the remaining candidates using a documented multi-objective policy:
- application p95/p99 latency and deadline misses;
- throughput and useful work completed;
- error rate and integrity;
- PSI stall time and memory/cpu/io counters;
- expected recovery time;
- collateral impact on siblings and the host;
- BA runtime and Guardian overhead;
- reversibility and confidence of the expected result.

No single weighted score may override a hard safety constraint. Where candidates lie on a Pareto frontier or their ranking is not robust to uncertainty, the engine records the ambiguity and abstains rather than inventing certainty.

Every candidate contains a typed operation, target identity, preconditions, bounded magnitude, maximum duration proposal, predicted effects, known collateral effects, evidence references and reversibility class. Arbitrary shell strings and unconstrained file paths are not representable in the candidate type.

### 4.5 Safety Gate

The Safety Gate is a pure validation boundary in Phase 5.5. It can return:
- EligibleForShadowEvaluation;
- RejectedByPolicy;
- InsufficientEvidence;
- UnsupportedKernelCapability;
- UnknownWorkloadProfile;
- OutsideDelegatedScope;
- ResourceReserveWouldBeViolated;
- ConflictingOrStaleState.

Even EligibleForShadowEvaluation is **not** an authorization to execute. Shadow Mode has no executor. A future execution authorization must be a separate capability bound to a policy version, target identity, one operation, one bounded value and one expiry.

The runtime may explore and record novel strategies in Shadow Mode. The Safety Gate constrains only the transition from a proposal to an authorized external action; it must not erase the history of rejected or experimental hypotheses.

### 4.6 Shadow Recorder and VERITAS

Each decision record contains:
- decision ID and run ID;
- target cgroup identity and workload profile provenance;
- evidence IDs, provider provenance, scopes, clock domains and freshness results;
- diagnosis and confidence;
- all candidates considered, ranking and rejection reasons;
- policy ID/version and constraint results;
- predicted benefit, expected harm and uncertainty;
- explicit execution_mode=Shadow;
- explicit action_applied=false;
- later natural outcome observations, clearly marked as non-causal.

A Shadow record must never claim an intervention occurred or that an application improved because of the recommendation. The record is an auditable prediction, not a successful action.

VERITAS should explain why the engine selected, rejected or abstained from each candidate. It retains evidence links and distinguishes observed facts, model estimates and hypotheses.

## 5. Linux resource semantics and strategy restrictions

The following semantics are taken from current Linux cgroup v2 and PSI documentation. Runtime capability discovery remains mandatory because kernel configuration, controllers, filesystems, schedulers and permissions vary.

| Interface | Actual behavior | Phase policy |
|---|---|---|
| memory.high | Soft throttle boundary; crossing it causes throttling and heavy reclaim pressure. It does not itself invoke the OOM killer, and usage may temporarily exceed it. | First memory-control candidate in Phase 5.7; Shadow-only in 5.5 |
| memory.max | Hard memory limit; if reclaim cannot bring usage down, an OOM killer is invoked in the cgroup. | No automatic writes in initial remediation releases |
| memory.reclaim | Requests proactive reclaim; kernel can over- or under-reclaim, and may return EAGAIN when less than requested is reclaimed. | Excluded from initial automatic policy |
| memory.low | Best-effort reclaim protection, constrained by ancestors and subject to overcommit. | Possible later Guardian reserve after measured budget |
| memory.min | Hard reclaim protection; overcommitting protected memory can cause OOM when unprotected reclaimable memory is exhausted. | No automatic configuration |
| cgroup.freeze | Stops tasks in the cgroup and descendants until explicitly unfrozen; transition completion is asynchronous and observable through cgroup.events. | No automatic use in initial remediation releases |
| cpu.weight | Relative distribution among active sibling cgroups; applies to fair-class scheduling and applicable sched_ext callbacks. It is not an absolute cap. | Later CPU strategy only |
| cpu.max | CPU bandwidth cap per period for fair-class scheduling and applicable sched_ext callbacks. | Later CPU strategy only |
| io.weight | Relative I/O-time weighting; availability/behavior depends on the active I/O cost model or BFQ support and device. | Later I/O strategy only |
| io.max | Per-device BPS/IOPS limits; requests are delayed when limits are reached. | Later I/O strategy only |

### Initial memory strategy

memory.high is the first candidate because it is designed as a throttling / reclaim boundary for external management, not an OOM hard limit. However, lowering it can materially increase direct reclaim and application latency. The Decision Engine must treat it as a deliberate pressure trade-off, not as a harmless memory cap.

A candidate is unavailable unless all of these are known:
- exact delegated non-root cgroup identity;
- controller and file availability;
- current and ancestor-effective memory bounds;
- current memory.current, memory.high, memory.max, swap state and memory.events / memory.events.local;
- cgroup-scoped memory.pressure with sequence/freshness qualification;
- workload profile declared by the owner;
- application latency/throughput/error observations or a reasoned declaration that this workload exposes no such metric;
- operator-supplied action envelope and host/BA/Guardian reserves.

Phase 5.5 only records the candidate. Phase 5.7 may execute a tightly bounded memory.high change in a dedicated test cgroup after Guardian and rollback are proven. No global ancestor, root cgroup or unrelated application cgroup is in scope.

## 6. BA Guardian and independent rollback — future Phase 5.6

The main BA runtime must not be responsible for undoing an action if that same runtime is stopped, crashed or frozen. Phase 5.6 introduces an independently supervised Guardian outside every target workload cgroup.

The Guardian is a small operational safety component, not another homeostatic brain:
- separate process and cgroup from managed workloads;
- minimal, measured memory/CPU footprint;
- bounded, explicit access only to the delegated subtree;
- durable intervention journal;
- lease expiry and reconciliation;
- compare-before-restore behavior;
- status and recovery reporting back to BA and VERITAS.

A user-space lease is not a kernel TTL. If the Guardian itself stops, cgroup settings do not automatically revert. The Guardian must be independently supervised and reconcile its durable journal after restart. Reboot changes the boot identity and destroys the old process/cgroup instance; old leases are classified as expired/stale and must never be applied to a new object merely because the same path reappears.

### Lease and rollback contract

A future intervention record includes:
- globally unique action ID and journal sequence;
- boot ID, time-namespace identity, cgroup2 mount identity and cgroup inode/device identity;
- diagnostic path (never sufficient by itself as identity);
- controller file and exact previous value;
- exact BA-applied value;
- policy/authorization ID and target profile;
- creation time and BOOTTIME-based expiry;
- state transition (Prepared, Applied, Verified, Reverting, Reverted, Conflict, Expired, NeedsOperator);
- helper/Guardian acknowledgement and error evidence.

Journal intent is durably recorded before mutation. After a write, the actual kernel-reported value is read back and recorded. On expiry, failure or restart, rollback is permitted only if the target identity still matches and the current value still equals the value BA applied. If an administrator or another controller changed the value, the Guardian records a conflict and does not overwrite that newer value.

A setting rollback does not reverse the effects already experienced by an application. Restoring memory.high cannot undo latency spikes; a proactive reclaim request cannot reconstruct discarded cache state; thawing a cgroup cannot recover missed deadlines. VERITAS classifies rollback as configuration-restored, partially recovered or not reversible.

The proposed lease clock is BOOTTIME-based so expiry can include host suspend, qualified by boot and time-namespace identity. This is a future dedicated Guardian contract; the Phase 5.3 /proc/uptime freshness adapter and its process-scoped domains must not be silently repurposed as a durable cross-process lease clock.

### Actuation Helper boundary

The future helper must not accept arbitrary commands or caller-supplied paths. It receives typed, allowlisted operations and validates:
- caller identity and authorization;
- exact delegated cgroup scope;
- target cgroup identity at time of mutation;
- permitted controller file and value range;
- policy and lease bounds;
- precondition state and previous value.

It uses a pre-opened delegated root and descriptor-relative resolution that cannot escape the delegated subtree. It must not provide general root shell, arbitrary file writes, process killing, module loading or firmware control.

## 7. BA Guardian resource reservation

Protect only the measured minimum supervisor footprint. Do not lock all BA memory or reserve large amounts speculatively.

- Begin with a separately measured Guardian cgroup and explicit CPU/RAM budget.
- Evaluate memory.low as a best-effort protection only after observing its effective ancestor boundary and overcommit behavior.
- Do not use memory.min by default; hard protection can move OOM risk to unprotected workloads.
- Consider mlock/mlockall only for a small, measured critical region after memory accounting and RLIMIT_MEMLOCK/capability behavior have been tested.
- Record the reservation as part of BA's host budget. Guardian overhead is part of the cost of the safety system.

The Guardian must not share the target cgroup's freezer or memory pressure boundary.

## 8. Monitoring and cadence

A 10 ms heartbeat is a **benchmark hypothesis**, not a design guarantee. General-purpose Linux scheduling is not a hard real-time guarantee. The heartbeat must be measured under CPU, memory and I/O stress; its CPU time, wakeups, memory and p99/p999 scheduling delay must be recorded.

PSI is not polled or updated at a fixed 10 ms cadence. PSI exports some/full, avg10/avg60/avg300 and cumulative stall time; triggers use configured windows and poll/epoll notifications, with exact constraints dependent on kernel version, interface and privileges. The runtime must read the running kernel's supported behavior and must not hard-code the historical 50 ms–1 s trigger cadence as universal. When a trigger is unsupported, unavailable or not authorized, use a measured read-only sampling cadence or mark the source unavailable.

Cadence policy is explicit and separate for:
- Guardian liveness checks;
- procfs/cgroup telemetry sampling;
- PSI trigger windows or fallback polling;
- decision evaluation;
- application latency/throughput measurement;
- intervention lease duration (future Phase 5.6).

No catch-up loop is permitted after stalls. If evidence is stale, incomparable, sequence-replayed or outside policy windows, the decision engine abstains.

## 9. Validation plan

### Phase 5.5 software and shadow validation

1. Reuse the existing telemetry and temporal sequence contracts.
2. Test mixed provider scopes and reject accidental system/process/cgroup attribution.
3. Test stale, missing, duplicated, replayed, incomparable and low-confidence evidence.
4. Test each workload profile; Unknown must always abstain from intervention candidates.
5. Test every resource-specific candidate precondition and policy rejection.
6. Test deterministic ranking for fixed evidence/policy and explicit abstention when rankings are uncertain.
7. Test that Shadow output contains typed candidates, evidence IDs, reasons and predictions but cannot reach any write API.
8. Add a test harness that records attempted host writes; expected count is exactly zero.
9. Benchmark runtime CPU, RSS, allocations, wakeups and evaluation latency under load.
10. Test 10 ms as an experimental heartbeat target under pressure; report distributions and misses rather than asserting hard real-time success.

### Later closed-loop memory test (Phase 5.7)

Run only inside a disposable delegated cgroup / VM with finite limits and a reproducible load generator. Keep host-wide configuration unchanged. First validate the same finite cgroup behavior read-only, then apply only the allowlisted memory.high operation with the Phase 5.6 Guardian active.

Measure:
- application p50/p95/p99/p999 latency, throughput, errors and deadlines;
- memory.current, memory.high, memory.max, swap, memory.events/local and cgroup memory PSI;
- system-wide memory PSI separately;
- page faults/refaults/reclaim and OOM events;
- intervention latency, lease expiry, rollback completion and conflicts;
- BA/Guardian CPU, RSS, I/O, wakeups and energy where reliable attribution exists;
- workload survival and state integrity.

A successful result requires improvement against the predeclared objective without violating application correctness or SLO guardrails. Zero target-workload OOM kills is a desired acceptance outcome for the successful scenario, not a universal guarantee for arbitrary host workloads.

### Baselines and comparison methodology

Compare independent, reproducible trials:
1. Linux baseline without an additional regulator;
2. systemd-oomd with configuration/version recorded (dry-run is a decision trace, not an equivalent actuation result);
3. earlyoom with configuration/version recorded (earlyoom --dryrun is a decision trace);
4. BA Shadow Mode;
5. BA intervention mode after authorization and rollback gates pass.

Do not let multiple active killers or regulators compete in one trial. Use the same workload, cgroup limits, swap setup, kernel, device and host conditions for each run; randomize trial order where practical and repeat enough times to report variance. systemd-oomd may terminate an eligible cgroup with SIGKILL; earlyoom uses memory/swap thresholds and process selection. Their outcomes are protection/termination policies, not equivalent adaptive memory actuators.

## 10. Acceptance criteria for Phase 5.5

- [ ] No host writes or actuator dependency exists in Shadow Mode.
- [ ] All evidence retains provider, scope, clock, sequence and freshness provenance.
- [ ] Unknown workload profile causes abstention.
- [ ] Strategy candidates are typed, bounded and resource-specific.
- [ ] Safety constraints cannot be overridden by candidate ranking.
- [ ] A record explains chosen, rejected and abstained strategies.
- [ ] Natural outcomes are never mislabeled as causal intervention results.
- [ ] Runtime cost and scheduling behavior are measured on the target host.
- [ ] Shadow Mode remains caller-owned until cadence, restart and supervision policy is validated.
- [ ] Existing Phase 5.3/5.4 APIs remain the single owners of temporal and adaptive state.
- [ ] Independent review confirms the Shadow path has no write-capable file descriptor or generic command execution path.

Phase 5.5 is not complete when the Decision Engine merely emits a plausible recommendation. It is complete when the engine can reliably abstain, preserve evidence, remain within its resource budget and prove that it did not actuate the host.

## 11. Explicit non-goals

Phase 5.5 does not:
- install, enable or configure system services;
- create a privileged daemon or helper;
- write to cgroup control files or alter systemd units;
- freeze, kill, signal, migrate or restart real applications;
- set memory.max, memory.min, memory.reclaim, cpu.max or io.max;
- modify governors, swap, firmware, BIOS, GPU state or device power;
- promise 10 ms real-time response;
- claim that high utilization alone is harmful;
- claim causal improvement from Shadow Mode;
- guarantee recovery from power loss or hardware failure.

## 12. Technical references

Re-check these sources against the target kernel and distribution at implementation time:

- Linux cgroup v2 authoritative documentation: https://www.kernel.org/doc/html/latest/admin-guide/cgroup-v2.html
- Linux PSI documentation: https://www.kernel.org/doc/html/latest/accounting/psi.html
- systemd-oomd documentation: https://www.freedesktop.org/software/systemd/man/latest/systemd-oomd.service.html
- earlyoom upstream project and behavior: https://github.com/rfjakob/earlyoom
- TMO paper, ASPLOS 2022: https://www.cs.cmu.edu/~dskarlat/publications/tmo_asplos22.pdf
- Meta Engineering overview of TMO: https://engineering.fb.com/2022/06/20/data-infrastructure/transparent-memory-offloading-more-memory-at-a-fraction-of-the-cost-and-power/

TMO is a useful precedent for pressure-informed memory offloading, not a drop-in design for BA. The reported 20–32% fleet memory savings belong to Meta's TMO deployment and are not a BA performance prediction.

## 5.5.1 Linux cgroup identity discovery — read-only implementation

The first host-facing adapter is the Linux-only module linux_cgroup_identity. It discovers the current process's unified cgroup v2 membership and correlates:

- /proc/self/cgroup for the unified membership path (0::...);
- /proc/self/mountinfo for the cgroup2 mount ID, device number, mount root and mount point;
- /proc/sys/kernel/random/boot_id for the current boot epoch;
- /proc/self/ns/time for the time-namespace identity;
- a read-only opened directory descriptor, its metadata (device and inode), /proc/self/fdinfo/<fd> mount ID and /proc/self/fd/<fd> resolved path.

The adapter rejects duplicate or missing unified membership, ambiguous matching mounts, path traversal components, membership outside the selected mount root, non-cgroup2 mounts, mismatched descriptor mount IDs, device mismatches, deleted descriptor targets, and descriptor/path mismatches. Procfs mount-field octal escapes are decoded before path mapping.

The collector's output includes a stable-for-this-boot target key derived from boot ID, opened descriptor mount ID, device major/minor and inode. The canonical path is retained for diagnostics only. The collector does not use the path alone as an identity.

**Delegation is intentionally not inferred.** target.delegated_non_root is always false in the collected snapshot. A cgroup2 mount or a non-root path does not establish that the operator delegated authority to BA. A separate explicit scope declaration and later runtime verification are required before any future actuation phase.

This first adapter opens only the resolved directory read-only. It does not open cgroup control files, write procfs/sysfs/cgroupfs, invoke commands, change scheduler settings, signal tasks or create a service. The resulting identity is evidence for Shadow Mode, not an execution capability.

**Boundary still pending:** this implementation performs canonical-path and opened-descriptor cross-checks, but does not yet provide an openat2-pinned descriptor lifecycle or a durable identity lease. A later privileged helper must re-resolve and revalidate the same device/inode/mount/boot identity at the instant of an authorized operation; the path and this snapshot are insufficient as standalone actuation authorization.

### 5.5.1 validation

Unit tests cover boot-ID normalization, strict time-namespace parsing, unified membership parsing, duplicate/missing membership, procfs mount escapes, cgroup2 mount selection, ambiguous mount roots, membership-to-mount mapping, mount-ID parsing from fdinfo, Linux device-number decoding and fail-closed behavior when procfs is unavailable.

A read-only executable probe is provided at ba_core/examples/linux_cgroup_identity_probe.rs. Run it from the repository root with `cargo run --release --manifest-path ba_core/Cargo.toml --example linux_cgroup_identity_probe`. It reports membership, mount ID, device, inode, boot/time-namespace identity and the derived target key; it prints delegated_non_root=false and execution_authority=none. The process exits with code 2 when the host layout is unsupported or evidence cannot be reconciled.

These tests validate parsers and invariants using synthetic fixtures. They do **not** constitute a physical target-host identity capture. The next host validation must run the collector on the intended Linux machine, record the returned identity metadata and verify it against independently inspected procfs/fd metadata. No physical host write is part of that validation.



## 5.5.2 Linux cgroup v2 memory telemetry — read-only implementation

The next adapter, linux_cgroup_telemetry, consumes the identity snapshot from Phase 5.5.1 while its read-only cgroup directory descriptor remains open. It does not resolve a second caller-supplied path. The identity layer exposes only a fixed allowlist of memory files and bounds each read to 64 KiB:

- memory.current, memory.high and memory.max;
- memory.swap.current and memory.swap.max;
- memory.events and memory.events.local;
- memory.stat;
- memory.pressure.

The provider emits Cgroup-scoped observations bound to the identity-derived telemetry_device_id. Missing, inaccessible, malformed and unsupported files remain distinct statuses; they are never converted to numeric zero. The textual value max becomes an explicit Unbounded state, never an invented byte count. Integer byte counters above 2^53 are retained exactly in the detailed snapshot but withheld from the f64 observation contract to prevent silent precision loss.

The detailed snapshot preserves memory.events, memory.events.local and memory.stat as validated key/counter maps, including future kernel keys that follow the expected format. PSI retains some/full independently, including avg10, avg60, avg300 and cumulative total stall microseconds. The shared MetricObservation interface receives avg10 as a normalized fraction for the existing CgroupMemoryPressureSome/Full metrics; the complete PSI records remain available in the detailed snapshot for policy and analysis.

Reads are sequential, not an atomic kernel transaction. The shared BOOTTIME sample and identity bind the collection attempt, but a consumer must not assume all counters were sampled at one indivisible kernel instant. No sampling cadence or hard real-time guarantee is asserted.

The provider and probe are query-only. They do not change cgroup settings, invoke commands, signal processes or write host files. The detailed data is evidence for Shadow Mode only; it does not prove delegated ownership and does not create an actuation capability.

### 5.5.2 validation

Parser tests cover finite/unbounded limits, unsigned counters, duplicate/malformed key-value records, forward-compatible counter keys, both PSI classes and all three PSI windows, range validation, and preservation of target identity and explicit Unbounded status in the shared telemetry batch.

A read-only physical probe is provided at ba_core/examples/linux_cgroup_telemetry_probe.rs. Run it from the repository root with:

    cargo run --release --manifest-path ba_core/Cargo.toml --example linux_cgroup_telemetry_probe

The probe prints each file's status separately from its value, selected event/stat counters, full PSI windows and validation of the resulting telemetry batch. Unsupported controller files or denied reads are reported as statuses rather than treated as zero. It exits with code 2 if identity/collection cannot start and code 3 if the normalized batch fails validation.

### 5.5.1 physical identity capture — Zyphon

On 2026-11-23, the identity probe was successfully executed on Zyphon at commit 1fdd322281e8411900f4f52b4c3c470f353a753b. The collector reported a unified cgroup v2 membership under user.slice/.../app.slice/flatpak-session-helper.service, mount root /, mount point /sys/fs/cgroup, opened mount ID 38, device 0:33 and inode 7323. The derived telemetry key included the boot ID and those mount/device/inode fields.

This is a successful physical identity capture for the process running the probe. It is not evidence that the target is delegated: delegated_non_root=false and execution_authority=none were reported. The probe's host_writes=0 line describes its intentionally absent write path; it is not a system-wide syscall audit. The captured cgroup is the probe's Flatpak-session service cgroup, not a pre-approved BA workload target.

Independent shell-side comparison with /proc/self/cgroup, mountinfo/findmnt and stat remains useful corroboration. The next physical validation is the 5.5.2 telemetry probe; its per-file availability is still unverified on Zyphon.


### 5.5.2 CI evidence

At code commit 67098e8ea34f13d41f4c91baf348aaacf50526fb, GitHub Actions BA Core run 45188644890 passed on Rust stable and Rust 1.75.0: formatting, Clippy and tests all succeeded. Each toolchain executed 281 library tests and 4 example tests with zero failures. License Policy run 45188644926 also passed.

This CI result validates the implementation against the repository's automated checks. It does not replace the pending 5.5.2 physical telemetry probe on Zyphon or the independent host-side comparison of identity metadata.


### 5.5.2 physical telemetry capture — Zyphon

On 2026-11-23, linux_cgroup_telemetry_probe completed successfully on Zyphon at commit ab9586cd647ff8bfb482603ae3894b32da682b05. Its identity key exactly matched the earlier 5.5.1 capture: boot ID f266f8d8-ca76-4e19-9858-521ba83e2a8f, time namespace time:[4026531834], cgroup2 mount ID 38, device 0:33 and inode 7323.

All nine requested cgroup v2 files were reported Measured: memory.current, memory.high, memory.max, memory.swap.current, memory.swap.max, memory.events, memory.events.local, memory.stat and memory.pressure. The normalized telemetry batch passed validation.

Observed values at this capture:
- memory.current = 771084288 bytes (~735.4 MiB).
- memory.high, memory.max and memory.swap.max were Unbounded; memory.swap.current = 0.
- memory.events and memory.events.local both reported high=0, low=0, max=0, oom=0, oom_kill=0 and oom_group_kill=0; sock_throttled=6.
- memory.pressure reported some/full avg10, avg60 and avg300 at 0.0 percent; cumulative totals were 208077 us (some) and 198209 us (full).
- memory.stat was successfully parsed and retained as a key/value map. The file counter was 712200192 bytes and anon was 12636160 bytes at capture.

Interpretation constraints:
- This cgroup has no finite memory.high, memory.max or swap.max boundary. The current-use value is not a free-memory measure and cannot produce finite limit headroom.
- The cgroup path is user.slice/.../app.slice/flatpak-session-helper.service. This identifies the service cgroup containing the probe process; it does not establish that the entire cgroup usage belongs to the terminal process alone.
- Zero event counters are the values observed at this capture, not a guarantee that events cannot occur later.
- Zero PSI averages do not erase the non-zero cumulative stall totals. These values alone do not indicate active pressure or causality.
- The observed sock_throttled counter is preserved as an event but its source semantics must be verified against the running kernel before it is interpreted as a memory intervention signal.
- delegated_non_root=false, execution_authority=none and host_writes=0 remained explicit. The latter describes the probe's deliberately absent write path; it is not a system-wide syscall audit.

The 5.5.2 physical validation passes for read-only identity-bound telemetry and normalized batch integrity. It does not validate workload safety, delegated authority, causal improvement or an actuation target. In particular, this Flatpak-session cgroup is not registered or approved as a BA-managed workload.

### 5.5.2 CI and physical acceptance status

CI passed on Rust stable and Rust 1.75.0 at code commit 67098e8ea34f13d41f4c91baf348aaacf50526fb (281 library tests and 4 example tests per toolchain; formatting, Clippy and tests passed; License Policy passed). The physical telemetry capture subsequently passed on Zyphon at ab9586cd647ff8bfb482603ae3894b32da682b05.


## 5.5.3 temporal target binding — first integration correction

The physical capture and API audit exposed a mismatch hidden by earlier unit fixtures. The Linux BOOTTIME sample domain is encoded as:

    linux-clock-boottime@<boot-id>:time-<time-namespace-id>:<process-epoch-token>

The process token is intentionally present because the provider sequence counter is process-local and restarts with the process. Therefore the full ClockDomain epoch is not equal to the bare kernel boot ID.

The Shadow evaluator previously compared target.boot_id directly with TemporalReference.domain.epoch. That comparison would reject a legitimate live Linux BOOTTIME reference even when its boot ID and time namespace were correct.

The evaluator now checks, independently:
- source is linux-clock-boottime;
- epoch begins with the exact target boot ID;
- encoded time-namespace numeric ID matches target.time_namespace_id;
- process epoch token is present.

The process token remains part of clock-domain equality and replay qualification; it is not discarded or treated as a boot ID. New tests cover valid qualified domains, boot mismatch, time-namespace mismatch and wrong clock source. Existing freshness and sequence checks remain in force.

CI at commit 19cb2120e6a772c820e81aff7f9f7d6b04268840 passed on Rust stable and Rust 1.75.0: formatting, Clippy and tests succeeded; each toolchain ran 283 library tests and 4 example tests with zero failures. License Policy also passed.

This correction fixes identity comparison only. It does not grant delegated scope, manufacture a profile declaration, or make the Zyphon Flatpak-session cgroup eligible for remediation. The captured target remains delegated_non_root=false with unbounded memory.high and memory.max; Shadow must abstain for this environment.


## 5.5.3 Linux cgroup-to-Shadow evidence pipeline — read-only implementation

The Linux-specific adapter in linux_cgroup_shadow now provides a caller-owned evidence context that connects the physical cgroup telemetry provider to the existing SelfModelComposition and advisory CgroupMemoryBudget.

The capture pipeline:
1. collects a detailed cgroup memory snapshot while retaining the identity-bound read-only directory descriptor;
2. obtains the current Linux BOOTTIME reference;
3. validates the target boot ID and time-namespace identity against the qualified clock epoch;
4. composes the normalized cgroup telemetry batch without inventing system/process observations;
5. derives a temporal advisory memory budget using caller-supplied freshness policy;
6. validates sequence progression transactionally for current, memory.high, memory.max and cgroup PSI-some streams;
7. commits the caller-owned sequence guard only after all required sequence checks succeed.

A failed identity or sequence check leaves the caller's sequence guard unchanged. The context retains the full detailed snapshot, composition, advisory budget and temporal reference. The evaluate_shadow wrapper passes those inputs into the existing pure Shadow Decision Engine, but requires the caller to supply an owner-declared workload profile, real application-performance evidence and explicit remediation policy. It does not fabricate those inputs.

### Unbounded limit semantics

An Unbounded sample can be temporally fresh while still providing no finite memory headroom. The budget now retains that distinction: freshness and sequence qualification may pass, but an unbounded memory.max causes HardLimitUnavailableOrUnbounded abstention, while unbounded memory.high causes NoFiniteSoftPressureEvidence. Neither is converted into zero, a very large number or an assumed safe allocation.

Tests cover finite and unbounded budget composition, transactional sequence replay rejection, target clock mismatch without guard mutation, undelegated target abstention, and Shadow abstention for fresh but unbounded memory limits even in a synthetic test where an operator declaration is explicitly supplied. That synthetic declaration is test data only; no delegation was asserted on Zyphon.

### 5.5.3 physical evidence pipeline probe

A physical probe is provided at ba_core/examples/linux_cgroup_shadow_evidence_probe.rs. Run it from the repository root with:

    cargo run --release --manifest-path ba_core/Cargo.toml --example linux_cgroup_shadow_evidence_probe

The probe collects live cgroup telemetry, composes SelfModel evidence, derives the advisory budget and reports temporal freshness, sequence qualification and unbounded status. It deliberately does not invoke the Shadow Decision Engine because no owner-declared workload profile or real application-performance instrumentation is supplied by the probe. It makes no host writes and does not authorize actuation.

### 5.5.3 CI evidence

At code commit 18504e429fb188c5abc44ade886777a1f82ee9d2, BA Core run 45194044880 passed on Rust stable and Rust 1.75.0. Formatting, Clippy and tests passed; each toolchain ran 291 library tests and 4 example tests with zero failures. License Policy run 45194044902 also passed.

The remaining Phase 5.5.3 host gate is execution of linux_cgroup_shadow_evidence_probe on Zyphon. The physical 5.5.1/5.5.2 evidence already shows that the current Flatpak-session cgroup is undelegated and has unbounded memory limits; the expected pipeline result is therefore fresh/sequence-qualified telemetry with no finite headroom, not eligibility for remediation.


### 5.5.3 physical validation — Zyphon pipeline execution

On 2026-11-23, linux_cgroup_shadow_evidence_probe was executed successfully on Zyphon at commit 698771a1abd2d325856cf13cb3d79a4f6cac0602.

The live run reported:
- provider: linux-cgroup2-memory-readonly-v1;
- boot ID: f266f8d8-ca76-4e19-9858-521ba83e2a8f;
- time namespace: time:[4026531834];
- telemetry identity: cgroup2:f266f8d8-ca76-4e19-9858-521ba83e2a8f:38:0:33:7323;
- path: /sys/fs/cgroup/user.slice/user-1000.slice/user@1000.service/app.slice/flatpak-session-helper.service;
- delegated_non_root=false;
- composition_sources=1 and composition_observations=7;
- memory.current=770924544 bytes (approximately 735 MiB);
- memory_hard_limit=Unbounded and memory_soft_pressure_threshold=Unbounded;
- temporal_all_fresh=true and temporal_sequence_qualified=true;
- hard_limit_unbounded=true and soft_threshold_unbounded=true;
- workload_profile_registered=false and application_performance_supplied=false;
- shadow_engine_invoked=false, execution_authority=none and host_writes=0.

The result proves the host adapter can gather current evidence, preserve the actual cgroup identity, compose the typed telemetry subset and derive a fresh, sequence-qualified budget without fabricating finite headroom. One provider snapshot is represented as one SelfModel source with seven normalized f64 observations (memory current/high/max, swap current/max, PSI some/full). The detailed snapshot separately retains memory.events, memory.events.local, memory.stat and PSI windows/cumulative totals; these structured maps and PSI fields are not collapsed or discarded by conversion to the seven-signal SelfModel batch.

The cgroup remains the Flatpak session service cgroup, not a dedicated BA workload. Its memory.high and memory.max are unbounded and delegated_non_root is false. Therefore the correct result is a successful evidence pipeline and a deliberate non-invocation of Shadow, not a remediable workload. host_writes=0 describes the probe's lack of any write path; it is not a system-wide syscall audit.

**Physical gate 5.5.3 is complete for read-only evidence capture, SelfModel composition, advisory budget derivation, temporal qualification and sequence validation on Zyphon.** Owner-authenticated workload profile persistence, real application-performance instrumentation, a controlled delegated cgroup fixture and the later Guardian/lease/actuator safety gates remain unimplemented or unvalidated. This result does not authorize host changes.


## 5.5.4 workload-bound application performance evidence

The application-performance input is now explicitly bound to the workload declaration rather than being accepted based only on a provider string and temporal sample.

Each WorkloadProfileDeclaration pins an application_provider_id. Each ApplicationPerformanceSnapshot carries:
- workload_owner_id;
- workload_declaration_version;
- target_telemetry_device_id;
- provider_id and its sample/sequence;
- p99 latency, throughput, error fraction and measurement-window duration.

Before admitting application evidence, the Shadow evaluator requires exact matches for provider ID, owner ID, declaration version and cgroup telemetry identity against the resolved workload declaration. Mismatches abstain with distinct reasons: ApplicationProviderMismatch, ApplicationWorkloadOwnerMismatch, ApplicationWorkloadDeclarationVersionMismatch and ApplicationWorkloadTargetMismatch. The evidence reference ID also includes those binding attributes, preserving them in the decision audit trail.

Tests cover each mismatch independently. The existing positive Shadow fixture still generates only a bounded shadow candidate when all owner/provider/target/version bindings and the resource, temporal and application guardrails agree. No action is applied.

**Trust boundary:** these fields establish an explicit provenance contract and prevent accidental cross-workload attribution inside the evaluator. They are still caller-supplied claims; a provider ID string and owner ID are not cryptographic authentication, OS credential verification or proof that the metrics are truthful. The in-memory profile registry is not durable or authenticated. No system component should treat this phase as permission to act.

Next required trust stage: durable, versioned workload declarations backed by a separately defined owner-authority mechanism; a trusted application instrumentation adapter that derives the cgroup identity from the instrumented process rather than accepting an arbitrary target string; and replay-state persistence with atomic recovery semantics. Only after that is a controlled delegated-cgroup fixture meaningful for end-to-end Shadow testing.

### 5.5.4 CI evidence

At commit 771c70e4d1bb13786156843dba860e3338cfa117, BA Core run 45195578626 passed on Rust stable and Rust 1.75.0. Formatting, Clippy and tests passed; each toolchain ran 295 library tests and 4 example tests with zero failures. License Policy run 45195578612 passed.


## Fork consolidation candidate — 2026-12-06

This design was selectively ported from upstream Phase 5.5 PR #72 into `kaio2571/BA-Brain-Artificial-by-Kaio`, branch `integration/ba-adaptive-cycle-v1`, alongside the Phase 5.4 checkpoint and first vertical-cycle probe.

The port retains the defining Phase 5.5 boundary:
- caller-owned decision engine;
- explicit owner-declared workload profiles, with `Unknown` as the default;
- cgroup identity and telemetry provenance checks;
- freshness, sequence, boot/time-namespace and application-performance gates;
- typed bounded memory strategy candidates;
- `execution_mode=Shadow` and `action_applied=false`;
- no cgroup, scheduler, process, filesystem, firmware or hardware actuator in this module.

The caller-provided identity and delegated-scope declaration remain declarations, not kernel attestations. The current workload registry remains in-memory and is not authenticated or durable. The evaluator can produce an eligible Shadow candidate; it cannot authorize applying it.

**Fork validation status:** pending the exact final PR HEAD and its own CI/review. The upstream PR's synthetic tests and CI are historical provenance, not fork acceptance evidence.

**Not included or authorized by this port:** Phase 5.6 Guardian, durable intervention journal/leases, Actuation Helper, Phase 5.7 memory.high closed-loop actuation, CPU/I/O actuation, global scheduler changes, GPU control or autonomous promotion.
