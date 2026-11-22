# BA Core 1.1 — Linux procfs Read-only Telemetry Provider

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

## Purpose

Provide the BA with its first operating-system-backed observations while preserving a strict read-only boundary. The provider reads Linux procfs counters and translates them into the typed contracts from BA Core 1.0.

This is not a scheduler, optimizer, hardware controller or complete hardware inventory. It is the first sensor adapter.

## Implemented source files

- `/proc/stat`: aggregate CPU time counters.
- `/proc/meminfo`: physical RAM capacity and kernel-reported memory availability.
- `/proc/diskstats`: per-block-device cumulative read/write sector counters.

No shell commands are invoked. No writes are performed. No root privileges are requested. The implementation uses only Rust standard-library facilities.

## Observation semantics

| Metric | Source | First snapshot | Subsequent snapshots |
|---|---|---|---|
| CPU utilization | Aggregate `cpu` line in `/proc/stat` | TemporarilyUnavailable (baseline only) | Measured counter delta |
| RAM capacity | `MemTotal` in `/proc/meminfo` | Measured | Measured |
| RAM used | `MemTotal - MemAvailable` | Estimated, confidence uncalibrated | Estimated, confidence uncalibrated |
| Storage read bandwidth | Read sectors in `/proc/diskstats` | TemporarilyUnavailable (baseline only) | Measured counter delta |
| Storage write bandwidth | Written sectors in `/proc/diskstats` | TemporarilyUnavailable (baseline only) | Measured counter delta |

The kernel documents `MemAvailable` as an estimate of memory available to start applications without swapping. Therefore the derived used-memory value is explicitly estimated and its numeric confidence is set to 0.0 (not calibrated); it must not be treated as ground truth or drive high-impact decisions alone.

CPU utilization is calculated from deltas of aggregate CPU counters. Idle and iowait are treated as non-busy time for this initial estimate. Linux documents iowait as unreliable in some circumstances; the result is therefore a host-level indicator, not a precise per-process measurement.

Linux block statistics count sectors in standard 512-byte units. The adapter converts counter deltas to bytes/second using the monotonic interval between snapshots. It does not sum whole disks and partitions, avoiding double counting. A future topology layer may classify whole devices, partitions, device-mapper volumes and NVMe namespaces.

## Safety and recovery behavior

- First sample establishes baselines; it never fabricates zero throughput or utilization.
- Counter decrease/reset invalidates that rate sample and establishes a new baseline.
- Missing or malformed sources affect only their corresponding metrics where possible; other observations continue.
- Permission denial, unavailable files and malformed content map to distinct observation states.
- Missing `MemAvailable` does not suppress `MemTotal`; capacity remains measurable while used-memory becomes unavailable.
- Device counters are keyed by kernel block-device name; replacement/re-enumeration with counter reset causes recalibration.
- Sampling timestamps use a provider-local monotonic clock domain. Resolution is left unspecified rather than assuming nanosecond physical clock resolution.
- A mutex protects counter baselines across concurrent snapshot calls.

## Automated validation

Validated code HEAD: `7fb39c63518b36a4c5688e23d5f79ad18b35bac9`.
- BA Core workflow #193: success — rustfmt, Clippy and 86 Rust tests passed.
- Tests workflow #1172: success — Python suite and K.BA Rust runtime passed.

These checks validate deterministic fixtures and compilation/linting, not live hardware accuracy or sampling overhead. The provider still requires controlled validation on the project's Arch Linux host.

## Known limitations

- Aggregate CPU only; per-core, per-process and CPU frequency observations are not yet implemented.
- RAM capacity and estimated used memory only; NUMA topology, memory channels, bandwidth and pressure events remain future work.
- Storage bandwidth only; queue depth, latency, SMART/NVMe health, temperature and wear are not included.
- No GPU/VRAM provider yet. GPU telemetry requires vendor/driver-specific query adapters.
- No hwmon or thermal sysfs reads in this first provider.
- Disk names are current kernel names, not durable hardware identities.
- Counter sampling overhead and ideal polling interval have not yet been benchmarked.
- This provider does not determine whether CPU, GPU, RAM or storage should receive work. It supplies observations for the body graph and simulator.

## Deterministic fixture tests

The provider accepts an alternate filesystem root for tests. Fixtures validate:
1. first-sample baselining and explicit unavailable states;
2. CPU utilization and per-device storage rates after a second sample;
3. CPU and disk counter resets;
4. malformed or incomplete CPU/memory records;
5. separate whole-disk and partition counters without aggregation.

These are parser and state-machine tests. They are not measurements of a physical host.

## Next steps

1. Run CI and property tests on the provider and typed contracts.
2. Validate the adapter on the project's Arch Linux target without elevated privileges.
3. Compare observed CPU and storage rates against independent system tools over controlled workloads.
4. Add read-only hwmon/thermal sensors with strict RO allowlists and explicit sensor-fault handling.
5. Add NUMA and per-core CPU topology, then GPU vendor providers.
6. Feed telemetry into the body graph and 0.8 simulator in shadow mode. Do not move execution until prediction error, overhead, safety and rollback are validated.

## Official references

- Linux procfs documentation: https://docs.kernel.org/filesystems/proc.html
- Linux `/proc/stat` format: https://man7.org/linux/man-pages/man5/proc_stat.5.html
- Linux `/proc/diskstats` and block statistics: https://docs.kernel.org/admin-guide/iostats.html
- Linux block statistics: https://docs.kernel.org/block/stat.html
- Linux hwmon sysfs interface (future thermal/sensor provider): https://docs.kernel.org/hwmon/sysfs-interface.html

The Linux kernel documents that hwmon attributes can be RO, WO or RW, and that sensor fault flags indicate readings that should not be trusted. A future adapter must use an explicit read-only allowlist and must never recursively access every sysfs attribute.

---
