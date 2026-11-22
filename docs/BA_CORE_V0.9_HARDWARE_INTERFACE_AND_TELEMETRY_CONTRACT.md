# BA Core 0.9 — Hardware Interface and Telemetry Contract

Copyright © 2026 K410Sh4. All rights reserved.  
SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

Third-party APIs, operating systems, drivers, firmware, hardware designs and libraries remain under their respective licenses and terms. This document defines original AILocal Universal contracts only; it does not claim ownership of biological mechanisms or third-party technology.

## 1. Objective

Prepare the next transition from synthetic body simulation to real, read-only hardware awareness.

The BA must be able to recognize the resources exposed by its current body:
- CPU packages, cores, threads, caches and NUMA domains;
- GPU/accelerators, engines, VRAM and supported performance counters;
- RAM capacity, pressure, bandwidth and locality;
- HDD, SSD and NVMe capacity, queueing, latency and throughput;
- PCIe/fabric/interconnect topology, link width/speed and transfer activity;
- operating system, kernel, drivers, runtime versions, power states and thermal constraints.

This is not a hardware-control implementation. It defines how the BA may observe a body without assuming that every sensor exists or that every reported value is trustworthy.

## 2. Biological principles

- **Specialized senses:** different receptors observe different phenomena at different rates and precision. CPU load, VRAM pressure, NVMe latency and thermal state are not interchangeable sensors.
- **Signal provenance:** a signal is meaningful only with its source, scope, unit, time base and calibration.
- **Unknown is not zero:** an unavailable measurement must never be silently converted to 0, 100%, idle, healthy or unlimited.
- **Sensor faults:** a sensor marked faulty, stale or unsupported must not drive adaptation as if it were a valid observation.
- **Multisensory integration:** combine independent signals only after normalizing units and time windows; retain the original observations for audit.
- **Energy-aware perception:** sampling has overhead. Adapt sampling rate to the importance and stability of the signal instead of polling every sensor at maximum frequency.
- **Plasticity before control:** observation → calibration → diagnosis → simulation → shadow proposal. Active changes require a separate future authorization gate.

## 3. Core telemetry contract

Proposed conceptual contract:

```rust
enum ObservationStatus {
    Measured,
    Estimated,
    Unsupported,
    PermissionDenied,
    Faulted,
    Stale,
    TemporarilyUnavailable,
}

struct SampleTime {
    clock_domain: String,
    monotonic_ticks: u128,
    resolution_ns: Option<u64>,
}

struct MetricObservation<T> {
    value: Option<T>,
    unit: String,
    status: ObservationStatus,
    provider_id: String,
    device_id: Option<String>,
    scope: String,
    sampled_at: Option<SampleTime>,
    confidence: Option<f32>,
    freshness_limit_ms: Option<u64>,
}
```

This is a contract sketch, not committed Rust API yet. The final implementation should use typed units/enums instead of free-form strings.

Rules:
1. `value=None` is valid for unsupported, denied, stale, faulted or unavailable sensors.
2. `Measured` requires a source and a valid sample time; `Estimated` must include method and confidence.
3. Device identity must survive enumeration order changes. Prefer vendor/device identifiers, stable OS identifiers and topology paths; do not identify a device by list index alone.
4. Every measurement declares scope: system, process, device, engine, memory domain, storage device or interconnect link.
5. Do not compare raw timestamps from different clock domains. Compute deltas only within the same provider clock unless an explicit synchronization mapping is supplied.
6. Counter deltas must handle wraparound, reset, device replacement and sample gaps.
7. Sensor faults, permission errors and missing readings remain visible in the resulting body profile.
8. A provider must expose the native update interval and expected overhead when known.

## 3.1. Implemented typed contract — BA Core 1.0

The first dependency-free Rust implementation now exists in `ba_core/src/hardware_telemetry.rs`, exported as `ba_core::hardware_telemetry`.

Implemented types:
- `MetricKind` and `MetricUnit`: explicit metric/unit pairing;
- `MetricScope`: system, process, device, compute engine, memory domain, storage device and interconnect link;
- `ObservationStatus`: measured, estimated, unsupported, permission denied, faulted, stale and temporarily unavailable;
- `SampleTime`: monotonic ticks with a named clock domain and optional resolution;
- `MetricObservation<T>`: value, provenance, scope, timestamp, confidence, freshness limit and estimation method;
- `TelemetryBatch`: provider consistency and duplicate observation validation;
- `ProviderCapabilities`: supported metrics/scopes, permission requirement, minimum interval and query-only guarantee;
- `BodyTelemetryProvider`: read-only snapshot trait with no mutation method.

Validation rejects missing required fields, mismatched units, invalid confidence, non-finite values, negative physical counters, fractions outside [0,1], duplicate observations, mixed provider identities and providers that do not expose a query-only adapter surface. Unknown sensor readings remain explicit statuses rather than fabricated numeric values.

This stage has no OS/vendor adapter, hardware probing, external dependency or device-control path. The contract is implemented; the first physical provider remains the next stage.

## 4. Adapter boundary

Proposed read-only trait:

```rust
trait BodyTelemetryProvider {
    fn provider_id(&self) -> ProviderId;
    fn capabilities(&self) -> ProviderCapabilities;
    fn snapshot(&self, request: &SnapshotRequest)
        -> Result<TelemetryBatch, ProviderError>;
}
```

The trait intentionally has no write/control method.

Each provider must declare:
- supported device classes and metric types;
- operating systems, driver/runtime versions and hardware families;
- required permissions;
- read-only guarantees and any management functions that are deliberately excluded;
- sample rate, latency, CPU overhead and known blind spots;
- license, redistribution and runtime dependency obligations.

Provider isolation:
- core BA remains independent of NVML, AMD SMI, Level Zero, Windows APIs or Linux-specific interfaces;
- adapters translate vendor/OS data into the stable contract;
- optional providers fail independently; one unavailable provider must not prevent CPU/RAM/storage awareness;
- no arbitrary shell execution, privileged daemon or kernel module is required for the initial stage.

## 5. Platform implementation candidates

### Linux

Start with documented read-only interfaces:
- `/proc` and `/sys` for OS-exposed inventory and counters;
- hwmon and thermal sysfs for temperatures, power, energy and fault indicators;
- block-device statistics and NVMe information exposed by the kernel/approved user-space interfaces.

The Linux hwmon ABI explicitly marks attributes as RO, WO or RW; only RO fields are permitted in the first adapter. Sensor labels can be ambiguous, attributes are optional, and a fault flag means the measurement should not be trusted. Thermal sysfs may expose writable controls as well as read-only state, so the adapter must use an explicit allowlist rather than recursively reading/writing everything.

### Windows

Candidate layers:
- direct low-overhead system APIs for processor and memory state;
- Performance Counters for coarse diagnostic sampling;
- ETW for event/profile traces when a controlled measurement session is required.

Windows Performance Counters are documented as unsuitable for collection more frequently than once per second. They must not be used as a high-frequency control loop. The adapter should select direct APIs or ETW where the measurement objective requires finer resolution.

### GPU vendors

- **NVIDIA NVML:** supports queries for GPU state, utilization, memory, temperature, power, clocks, topology, processes and events. The API also contains management operations; the AILocal adapter must compile against or expose only an explicit query allowlist.
- **AMD SMI:** user-space management/monitoring API. Current documentation describes Linux bare-metal and Linux VM guest support; platform coverage must be checked before selecting it.
- **Intel Level Zero Sysman:** exposes telemetry and device-management surfaces. Timestamps returned by different telemetry calls may have different bases; never subtract timestamps from unrelated calls. Management/control functions remain outside the first adapter.

No provider is mandatory. If the current driver or GPU does not expose a metric, report it as unavailable rather than inventing a value.

## 6. Computational body graph

The next model should separate resource nodes from transport edges.

**Nodes**
- compute: CPU, GPU and other supported accelerators;
- memory: RAM, VRAM and future coherent memory domains;
- storage: HDD, SATA SSD, NVMe SSD and other block devices;
- runtime: OS scheduler, driver, command queue and execution runtime.

**Edges**
- CPU↔RAM memory channels and NUMA locality;
- CPU↔GPU PCIe/fabric transfers;
- GPU↔VRAM memory paths;
- RAM↔storage I/O paths;
- inter-device links and shared buses.

Each node/edge carries its own measured or estimated capacity, latency, queue, utilization, power, temperature, reliability, source and confidence. A GPU is not evaluated in isolation: its path to data and the runtime submitting work are part of its effective body.

Storage remains persistent storage, not equivalent to RAM. RAM remains host memory, VRAM remains accelerator-local memory unless a documented shared/coherent mode exists. Caching and prefetch can reduce access cost but do not erase the physical hierarchy.

## 7. Hardware access and self-modification ladder

The phrase "alter through silicon" must be translated into explicit capability levels:

| Level | Capability | BA policy |
|---|---|---|
| H0 | Static inventory and OS-reported metadata | Allowed |
| H1 | Read-only telemetry through documented OS/driver APIs | First implementation target |
| H2 | Shadow placement proposals using CPU/GPU/memory/storage topology | Allowed after model validation; no execution change |
| H3 | Reversible software-level placement through supported OS/runtime APIs | Future gate, explicit authorization and rollback |
| H4 | Vendor-supported power/performance controls or firmware interfaces | Separate privileged adapter, disabled by default, provider permission required |
| H5 | Reconfigurable hardware such as supported FPGA fabrics | Research-only adapter; signed bitstreams and vendor toolchain |
| H6 | CPU/GPU microarchitecture or silicon redesign | Design-time hardware engineering (RTL, verification, synthesis, physical design and fabrication), not runtime self-modification by a normal application |

This keeps the path open for future programmable hardware without pretending an ordinary program can rewrite arbitrary silicon, firmware or microcode. The first practical capabilities are OS/runtime resource placement and documented telemetry. Firmware and silicon control must never be inferred from mere device visibility.

## 8. Pre-implementation validation matrix

Before writing OS/vendor adapters, validate the contract against these cases:

| Case | Expected behavior |
|---|---|
| GPU telemetry unavailable | CPU/RAM/storage awareness continues; GPU fields are Unsupported |
| Permission denied for power sensor | Preserve PermissionDenied; no zero substitution |
| Sensor reports fault | Mark Faulted and exclude from control-quality decisions |
| Stale sample | Mark Stale; never mix with fresh samples |
| Different clock domains | Preserve source timestamps; do not subtract them |
| Counter wraps or resets | Detect discontinuity; recalibrate instead of producing negative bandwidth |
| Device hot-plug/replacement | Detect identity change; restart per-device calibration |
| NVML/AMD SMI/Level Zero absent | Provider isolation; no failure of BA Core |
| Windows counter interval <1 s requested | Reject or route to a documented higher-resolution source |
| Linux sysfs exposes RW/WO fields | Read only explicit RO allowlist |
| CPU has high throughput but RAM/NUMA bottleneck | Attribute bottleneck to the path, not CPU capability |
| GPU has high throughput but PCIe bottleneck | Include transfer and queue costs in placement estimate |
| NVMe latency spike | Diagnose storage path; do not classify as RAM or CPU degradation |
| Thermal throttling | Use sustained throughput and thermal telemetry with confidence |
| Driver/runtime mismatch | Lower confidence and block active placement proposals |
| Partial or inconsistent telemetry | Preserve uncertainty; no global "healthy" classification |
| Sampling overhead increases | Reduce/adapt sampling rate before harming workload |
| Multiple tasks share a resource | Mark contention; defer to the multi-task model rather than assume independent capacity |

### Acceptance gates

- [x] Typed metric units and clock-domain semantics implemented.
- [x] Unknown, unsupported, faulted, stale and permission-denied states have unit tests.
- [x] Provider capability discovery is separate from current metric availability.
- [x] The initial provider trait has no write/control method.
- [ ] Read-only allowlists are verified for each OS/vendor API.
- [ ] Resource graph distinguishes compute, memory, storage and interconnect.
- [ ] Repeated sampling overhead is measured and bounded.
- [ ] Synthetic traces validate missing, noisy, delayed and conflicting sensors.
- [x] The initial Linux procfs adapter has no write path and does not require administrator/root access.
- [ ] The future hwmon/GPU adapters have reviewed read-only allowlists and platform-specific tests.
- [ ] No placement changes until a separate shadow-accuracy and rollback gate passes.

## 9. Recommended implementation order

1. [x] Implement typed observations, statuses, clock domains and provider capability contracts in a dependency-free Rust module.
2. [ ] Add replayable telemetry fixtures and property tests for missing/stale/faulted/wrapped counters.
3. [x] Implement the initial Linux procfs read-only adapter for aggregate CPU, RAM and block-device counters. The separate hwmon/thermal sysfs adapter remains pending and must use an explicit RO allowlist.
4. [x] Add a Linux hwmon thermal provider for an explicit allowlist of documented drivers; validate its CI and target-host behavior before trusting readings.
5. Add Windows system metrics and ETW as separate providers; respect the coarse sampling limit of Performance Counters.
6. Add NVIDIA NVML, AMD SMI and Intel Level Zero providers as optional feature-gated adapters, each with its own license and version matrix.
7. Connect the resulting body graph to the 0.8 simulator; compare predicted and observed bottlenecks in shadow mode.
8. Only after sustained evidence, design reversible placement controls as a separate permission boundary.

## 10. Official interface references reviewed

- Linux kernel hwmon sysfs interface: https://docs.kernel.org/hwmon/sysfs-interface.html
- Linux kernel thermal sysfs API: https://docs.kernel.org/driver-api/thermal/sysfs-api.html
- Windows Performance Counters: https://learn.microsoft.com/en-us/windows/win32/perfctrs/about-performance-counters
- NVIDIA NVML API: https://docs.nvidia.com/deploy/nvml-api/latest/index.html
- AMD SMI: https://rocm.docs.amd.com/projects/amdsmi/en/latest/index.html
- Intel Level Zero Sysman: https://oneapi-src.github.io/level-zero-spec/level-zero/1.21.26/sysman/PROG.html

These references document possible interfaces, not blanket permission to use every management function. The adapter must audit the exact API, OS/driver support, permissions and license before implementation.

---
