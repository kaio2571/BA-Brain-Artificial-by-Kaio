> **Importação documental no fork (2026-12-06):** especificação proveniente da upstream [PR #73](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/73), HEAD `1e3778c74d15c38ac16056dfbfad6b5ac1bfda66`. Este documento define a arquitetura e os modos operacionais do BACKBONE; não representa implementação de supervisor, hypervisor, kernel, instalador ou ambiente nativo.

# BA BACKBONE — Platform Architecture and Operating Modes

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Document version:** 0.1.0  
**Status:** Proposed architectural baseline — not an implementation claim  
**Baseline:** `main` at `a48c38292626304a2587ad3a1e07b7cf6b2a398c`  
**Scope:** platform sustenance, authority, execution environments, boot continuity and hardware-facing services.

> The BA BACKBONE is the platform-sustenance and platform-authority architecture of the Brain Artificial project. It is not synonymous with a bootloader, hypervisor, kernel or conventional operating system. Those are possible mechanisms used to realize its responsibilities under different operating modes.

## 1. Purpose and architectural decision

The BACKBONE owns the architectural responsibility for establishing, describing, protecting and maintaining the computational platform on which the Brain Artificial organism operates.

Its long-term responsibilities include:

- boot and platform initialization;
- hardware discovery and capability description;
- resource accounting and, where authority exists, resource arbitration;
- isolation and execution-domain management;
- lifecycle management of operating environments;
- platform integrity, trust and policy enforcement;
- power, thermal and device-service coordination;
- fault containment, recovery and continuity;
- controlled interfaces to BA Core and K.BA.

The BACKBONE is a **platform architecture**, not a claim that a single privileged executable already exists. It may be implemented by several components, domains and services. The selected implementation must preserve the contracts in this document.

### 1.1 Core decision

The project will preserve three official operating modes:

1. **Sovereign BACKBONE:** BACKBONE owns the machine-level execution authority and runs conventional operating systems as subordinate domains.
2. **Hosted BACKBONE:** a conventional host operating system owns the hardware; BACKBONE operates within explicitly granted capabilities and adapts to the host's limits.
3. **Native BA platform:** BACKBONE sustains a BA-specific operating environment and may omit a general-purpose external operating system when the required kernel, drivers and services are available.

The modes are complementary deployment profiles, not competing product identities. The hosted mode enables development and operation on existing computers while the sovereign and native modes mature.

### 1.2 Architectural invariants

- **Authority is demonstrated, not presumed.** A telemetry provider, process identity or architectural label does not grant write authority.
- **Observation is separate from decision, authorization and execution.**
- **The organism is not the platform supervisor.** BA metabolic and cognitive modules may request or recommend resource changes; the BACKBONE or host authority boundary enforces only authorized operations.
- **The host is not silently subordinated.** In hosted mode, the host OS remains authoritative.
- **No mode assumes universal device support.** Hardware, firmware, IOMMU, drivers, APIs, permissions and vendor interfaces determine actual capabilities.
- **Failure containment and recovery are explicit.** A recovery component must not depend solely on the workload it is expected to recover.
- **Changes are bounded and reversible wherever technically possible.**
- **No implicit modification of firmware, kernel, scheduler, cgroups, storage, device configuration or hardware is permitted.**
- **A branch, PR, simulation, design document or CI pass is not evidence that a platform capability is integrated or physically validated.**

## 2. System identity and boundaries

The following terms are distinct and must not be conflated.

| Term | Architectural meaning | Does not mean |
|---|---|---|
| Physical computer / substrate | CPU, RAM, GPU, storage, controllers, buses, power and sensors | A BA-owned resource by default |
| Firmware | UEFI and platform firmware interfaces used during initialization and supported runtime services | A complete BACKBONE |
| **BA BACKBONE** | Platform sustenance, authority, isolation, hardware-facing services and continuity | A single bootloader, hypervisor or OS |
| Platform Supervisor | A mechanism with actual low-level authority to arbitrate execution domains and machine resources | Present in every hosted deployment |
| Operating Environment | Host OS, guest OS or BA-native execution environment | The BA organism |
| K.BA | Operational runtime and application/execution coordination layer | Platform authority or organism identity |
| **Brain Artificial (BA)** | The adaptive computational organism: body model, metabolism, regulation, memory, cognition, plasticity and evolution | The BACKBONE or a conventional AI assistant |
| **Neural Backbone** | Internal communication and coordination fabric between BA organs | BA BACKBONE or a machine hypervisor |

### 2.1 Responsibility hierarchy

The logical hierarchy is:

```text
Physical platform
    |
Firmware and boot trust boundary
    |
BA BACKBONE responsibilities
    |-- Platform authority (when the mode provides it)
    |-- Platform control plane
    |-- Hardware/device service domains
    |-- Execution substrate and environment adapters
    |-- Integrity, fault containment and recovery
    |
Operating environment(s)
    |-- Conventional host or guest OS
    |-- BA-native operating environment
    |
K.BA operational runtime and BA Core services
    |
Brain Artificial organism
    |-- Body / Self-Model / Metabolism
    |-- Homeostasis / Allostasis
    |-- Memory / Cognition / Plasticity / Evolution
    |-- Neural Backbone
```

This is a responsibility hierarchy, not necessarily a literal stack of independently booted kernels. In a native design, some BACKBONE and kernel responsibilities may be integrated into one trusted substrate. The implementation must avoid duplicated schedulers, contradictory memory ownership or competing sources of resource authority.

## 3. Official operating modes

### 3.1 Mode 1 — Sovereign BACKBONE with subordinate conventional operating systems

**Intent:** establish a machine-level authority layer before conventional operating environments start.

Conceptual boot and runtime shape:

```text
UEFI / firmware
      |
BA Bootstrap
      |
BA BACKBONE Platform Supervisor
      |
      +---- Hardware service / control domain(s)
      |
      +---- Conventional OS guest domain(s)
      |
      +---- BA execution domain / organism services
```

The Platform Supervisor may be implemented using a Type 1 hypervisor or an equivalent low-level domain-isolation mechanism. It must control or mediate the resources it claims to own, including CPU scheduling domains, guest memory mappings, interrupts and device assignment.

A privileged management or hardware-service domain may still be needed for drivers, storage, network and control-plane operations. Xen is a useful reference: its hypervisor runs directly on hardware, while a privileged domain such as dom0 provides management tools and many device drivers. dom0 is itself a domain above the hypervisor, not a layer below it. This is a reference architecture, not a decision to adopt Xen wholesale.

**Required properties:**

- isolated execution domains with explicit resource assignments;
- memory and DMA isolation to the extent supported by CPU, IOMMU and platform firmware;
- explicit interrupt and device ownership;
- bounded control interfaces between the supervisor and management domains;
- ability to stop, restart or replace an OS domain without necessarily stopping the supervisor;
- recovery of guest domains without trusting the failed guest;
- hardware-service failure semantics and fallback behavior;
- measured resource and supervisory overhead.

**Important limits:**

- A hypervisor does not automatically provide all device drivers, thermal policy or management services.
- A privileged driver/control domain can remain a dependency for device I/O and management; its failure may degrade the system even if the hypervisor remains running.
- A VM pause is not equivalent to suspending an arbitrary process inside the guest.
- vCPU and guest-memory allocation are platform-level operations; thread scheduling inside a guest remains the guest OS's responsibility unless a deliberate cooperative interface is provided.
- Device passthrough and DMA protection depend on hardware support and correct IOMMU configuration.
- This mode does not guarantee survival of supervisor, CPU, memory-controller, power-supply or other critical hardware failure.

**Acceptance direction:** first demonstrate domain isolation and recovery in QEMU/OVMF with virtual devices. Do not begin with arbitrary physical-device passthrough or host-disk writes.

### 3.2 Mode 2 — Hosted BACKBONE under a conventional operating system

**Intent:** run BA on existing machines without replacing their boot path or taking control of the whole platform.

Conceptual shape:

```text
UEFI / firmware
      |
Conventional host operating system
      |
BA BACKBONE hosted services
      |
      +---- Host capability and telemetry adapters
      +---- BA-owned workload boundaries
      +---- K.BA runtime
      +---- BA Core / organism services
```

The host OS remains authoritative for physical memory, global process scheduling, device drivers, firmware interfaces and system-wide power/thermal control. The BACKBONE operates only through documented host interfaces and explicitly granted permissions.

Possible host capabilities include process-level limits, job objects or cgroup subtrees, per-workload storage/I/O controls, supported GPU APIs and telemetry providers. Availability and semantics are operating-system-, kernel-, driver- and device-specific. These are adapters, not a portable guarantee of equivalent low-level authority.

For Linux cgroup v2, delegation is a scoped grant over a subtree. The delegatee may manage the delegated hierarchy within parent-imposed limits; it does not become owner of the whole cgroup tree or global machine. The current Zyphon capture of a Flatpak session cgroup is telemetry evidence only: it is not proof of BA workload ownership or delegation.

**Required properties:**

- detect host OS, kernel, permissions, controllers, APIs and device capabilities;
- expose an explicit capability matrix rather than assuming uniform access;
- distinguish read-only telemetry from writable controls;
- confine writes to BA-owned processes or a specifically delegated subtree;
- preserve host-imposed parent limits and administrator policy;
- use host-native authorization and never infer privilege from process names or PIDs;
- abstain when ownership, finite bounds, freshness or capability are unknown;
- allow useful operation with observation-only permissions.

**Hosted-mode principle:** lack of authority is an operating condition to adapt to, not an error to bypass. The BA must reduce its operating envelope, change strategy or remain observational when the host does not grant a capability.

### 3.3 Mode 3 — BACKBONE with a BA-native operating environment

**Intent:** establish a native platform optimized around the operational and developmental needs of the BA.

Conceptual shape:

```text
UEFI / firmware
      |
BA Boot and Trust Chain
      |
BA BACKBONE native substrate
      |
BA Native Operating Environment
      |
K.BA / BA services and device abstractions
      |
Brain Artificial organism
```

The term “native substrate” intentionally leaves open whether the final implementation uses:
- a microkernel with isolated service processes;
- a modular or monolithic kernel with carefully separated privileged subsystems;
- a hypervisor plus a BA control/service domain;
- a hybrid architecture that combines these approaches.

This mode may integrate Platform Supervisor and kernel responsibilities if one coherent trust and resource-ownership model is demonstrated. It must not assume that a separate hypervisor above a separate BA kernel is automatically better.

**Required properties:**

- a versioned boot-information ABI and kernel entry contract;
- memory management, scheduling, interrupt handling and process/thread lifecycle;
- device discovery and a staged driver/service architecture;
- filesystem, storage, networking and time services;
- security identities, capability/permission model and update verification;
- power and thermal coordination using supported platform interfaces;
- health monitoring, recovery environment and last-known-good boot;
- resource APIs mapped to BA metabolism without exposing unsafe raw hardware authority;
- progressive driver coverage and explicit unsupported-device behavior.

A BA-native environment is not complete merely because a kernel boots. It becomes operational only when the required devices, storage, networking, security, recovery and BA runtime contracts work on declared hardware targets.

## 4. Mode comparison and capability semantics

| Dimension | Mode 1 — Sovereign | Mode 2 — Hosted | Mode 3 — Native |
|---|---|---|---|
| Physical hardware authority | BACKBONE supervisor, within hardware support | Host OS / firmware | BA native substrate |
| Conventional OS role | Guest/subordinate | Host/authority | Optional guest or absent |
| BACKBONE privilege | Platform-level | Granted host permissions | Platform-level/native |
| Global CPU and memory arbitration | Possible through supervisor | Not owned; only scoped controls | Possible through native substrate |
| Device drivers | Service/control domains and assigned devices | Host drivers and APIs | BA services/drivers |
| Failure isolation | Domain-level if implemented | Process/container boundaries and host protections | Kernel/service/domain boundaries |
| Compatibility | Depends on guest and device support | Usually highest on supported host APIs | Initially narrower |
| Independence from external OS | High | Low | High |
| Implementation complexity | High | Lowest initial barrier | Very high |
| Current maturity | Not implemented as supervisor | Partial observation/adapters | Not implemented |

These are qualitative architectural characteristics, not measured performance claims. The same computer may support different modes at different points in its lifecycle, but changing modes requires a controlled boot/deployment transition, not an unreviewed live switch.

## 5. BACKBONE internal responsibility model

The following responsibilities define the architecture. They may map to modules, services or isolated domains depending on the selected implementation.

| Responsibility | Primary duties | Authority boundary |
|---|---|---|
| **BA Boot Infrastructure** | Boot selection, image discovery, boot metadata and recovery entry | Firmware/boot configuration writes require separate authorization |
| **Root of Trust & Integrity** | Verify manifests, signatures, versions and boot policy | Verification cannot authorize its own signing keys |
| **Platform Supervisor** | Domain lifecycle, CPU/memory/interrupt isolation and low-level arbitration | Exists only in sovereign/native deployments |
| **Platform Control Plane** | Configuration, lifecycle orchestration, capability catalog and policy distribution | Requests mechanisms to act; does not bypass the supervisor |
| **Hardware Service Domains** | Drivers, storage/network services, device assignment and device-specific control | Least privilege and explicit device ownership |
| **Execution Substrate** | Processes, VMs, sandboxes, scheduling classes and workload boundaries | Limited to the authority exposed by the selected mode |
| **Host Environment Adapter** | Map host OS facilities to normalized capabilities | Must never imply host-global authority |
| **Resource Authority** | Evaluate grants, bounds, reservations and conflict rules | Enforces only scoped, revocable grants |
| **Power & Thermal Coordinator** | Consume sensors and coordinate supported power/thermal interfaces | No blind firmware/register writes; respect platform OSPM ownership |
| **Integrity Supervisor** | Runtime integrity checks, policy and component health | Cannot use self-attestation as sole trust proof |
| **Fault Containment** | Detect, isolate and classify failed domains/services | Containment boundary must be provided by OS, hypervisor or hardware |
| **Recovery & Continuity** | Recovery images, last-known-good selection, rollback and restart | Recovery has an independent execution boundary where required |
| **Operating Environment Manager** | Start, stop, update and monitor host/guest/native environments | Operations are mode- and capability-specific |
| **Platform Security** | Identity, authentication, authorization, key and update lifecycle | Keys and privilege escalation remain outside ordinary plugins |
| **Platform Observability** | Structured health, resource, action and recovery evidence | Observation is not an authority grant |

### 5.1 Three cooperating planes

1. **Mechanism plane:** kernel, hypervisor, firmware interfaces, drivers, host controls and hardware mechanisms.
2. **Control plane:** policy, capability discovery, configuration, domain lifecycle and resource plans.
3. **Evidence plane:** provenance, clock identity, measurements, authorization receipts, action results and recovery records.

A decision engine may propose a resource action. The control plane validates it against policy and authority. The mechanism plane performs only the authorized operation. The evidence plane records what was requested, accepted, applied, observed and reversed.

No one plane may silently impersonate another.

## 6. Authority model

Authority is capability-scoped, target-bound, time-bounded and revocable. The BACKBONE must expose the actual available level to the BA organism.

| Level | Name | Meaning | Example |
|---|---|---|---|
| A0 | Observe | Read accessible telemetry and platform metadata | procfs, sysfs, cgroup read-only snapshots |
| A1 | Advise | Produce plans and predictions without changing resources | Shadow remediation candidate |
| A2 | BA-owned execution | Manage BA-owned user-space work under host rules | Pause/restart a BA-owned child process |
| A3 | Delegated resource control | Modify only an explicitly delegated workload subtree | Change a permitted setting in a BA-owned cgroup |
| A4 | Platform-domain authority | Manage isolated guest/native domains through a supervisor | Adjust guest vCPU/memory assignment |
| A5 | Firmware/device servicing | Perform narrowly defined firmware/device configuration operations | Signed firmware update or boot-entry change |

A5 is not a default extension of A4. It requires a separate platform-specific authorization and recovery design. Physical alteration of silicon is not a software capability and is not implied by this model. FPGA or other reconfigurable logic is a distinct, device-specific operation requiring signed bitstreams, resource limits and recovery.

Every grant should carry at least:

- issuer and authorization method;
- principal/workload identity and exact target identity;
- allowed operation set and resource/device scope;
- upper and lower bounds, reserve and duration;
- issue time, expiry, revocation generation and anti-replay nonce;
- required preconditions and evidence freshness;
- rollback/recovery plan;
- policy version and an auditable grant identifier.

A requested level is not an effective level. The authority resolver must return **Granted**, **Denied**, **Expired**, **Revoked**, **Unsupported**, **Unverifiable** or **InsufficientScope**. Unknown defaults to no write authority.

## 7. Resource and hardware contracts

The BACKBONE supplies platform facts and capability-limited mechanisms. The BA organism supplies workload intent, metabolic priorities and adaptation policies. Neither is allowed to fabricate unavailable capabilities.

| Resource | Observations | Possible controls by mode | Important limits |
|---|---|---|---|
| CPU | Topology, load, frequency, thermal state, scheduler counters | Hosted: process/job/cgroup limits; sovereign/native: domain/vCPU policy | Guest process scheduling remains guest-owned |
| RAM | Capacity, usage, pressure, limits, reclaim events | Hosted: delegated limits; sovereign/native: domain memory and allocation policy | Never equate host free memory with guest/domain headroom |
| GPU/accelerators | Device, VRAM, queues, utilization, temperature | Supported vendor APIs, device partitioning or passthrough | Device-specific; not universally partitionable |
| Storage | Capacity, health, latency, queue and I/O pressure | Filesystem quotas, cgroup I/O controls, virtual block policy | Physical media identity and destructive writes need separate confirmation |
| Network | Link, latency, throughput, errors and queues | Namespace/QoS/virtual-switch policy when granted | Host networking remains authoritative in hosted mode |
| Energy | Supported power counters and platform telemetry | OS power APIs, domain budgets or supported device controls | Package counters may overlap and must not be summed blindly |
| Thermal | Zones, sensors, throttling and supported cooling controls | OSPM/driver/supervisor policy when supported | Firmware/platform ownership and safety limits take precedence |
| Programmable logic | Device identity, resource availability, image compatibility | Load a validated FPGA configuration when explicitly supported | Not equivalent to rewriting CPU/GPU silicon |

### 7.1 Power and thermal policy

ACPI is a platform interface for OS-directed configuration and power management, including thermal and reliability functions. Therefore:

- in hosted mode, the host OS remains the system-level ACPI/OSPM authority;
- in sovereign/native mode, the BACKBONE's OS/service domain must implement or delegate the applicable OSPM responsibilities;
- the BACKBONE must not independently race the host OS or firmware for the same power/thermal controls;
- unsupported sensors or controls are reported as unavailable, not guessed.

### 7.2 Resource reserves and adaptation

The resource policy must distinguish:
- hardware capacity;
- host-visible capacity;
- domain allocation;
- workload limit;
- currently available headroom;
- BA-reserved capacity;
- BACKBONE/supervisor reserve;
- uncertainty and measurement age.

Critical platform and recovery reserves must not be consumed by ordinary BA workloads. Resource changes should use hysteresis, bounded increments, maximum rates, cooldowns and recovery ramps. A policy score cannot override hard safety constraints.

## 8. Boot, trust and continuity lifecycle

The intended platform lifecycle is:

1. **Firmware entry:** identify firmware mode and available boot interfaces.
2. **BA Setup / recovery environment:** inspect platform and installation state; avoid destructive action during discovery.
3. **BA Bootstrap:** locate configuration, verify manifest and image, validate target hardware support, construct boot information.
4. **Supervisor or native substrate load:** load the selected platform mechanism and establish required memory/device ownership.
5. **UEFI transition:** obtain the final memory map and call `ExitBootServices()` only when the loader is ready to take responsibility for continued platform operation.
6. **Runtime domains/services:** initialize control, hardware service, recovery and operating-environment domains.
7. **BA runtime start:** launch K.BA and BA Core through versioned contracts.
8. **Health and continuity:** monitor, checkpoint, recover and verify according to policy.

**UEFI boundary correction:** a successful `ExitBootServices()` terminates UEFI Boot Services and makes the loader responsible for continued system operation. It does not, by itself, create a hypervisor, isolate domains or prove that a BACKBONE supervisor exists. UEFI Runtime Services are a separate interface and may remain available subject to the specification's runtime rules and platform implementation.

### 8.1 Installation and updates

- Setup discovery remains read-only until explicit target authorization and revalidation exist.
- No host physical disk is used for destructive automated tests.
- Install candidates to a new versioned location or slot.
- Verify size, digest, signature, schema and hardware compatibility before changing boot selection.
- Preserve the last-known-good path until a successful boot and health confirmation.
- Boot-selection changes require an explicit authority and recoverable fallback.
- Rollback compares current target state to the recorded transaction; it must not blindly overwrite unrelated changes.

### 8.2 Recovery independence

A workload must not be the sole authority responsible for recovering itself after it crashes or is frozen.

- In hosted mode, a separate host service or OS service manager may supervise BA-owned workloads, but it has no authority beyond the host grants.
- In sovereign mode, a supervisor or independent management domain must control guest recovery without relying on the failed guest.
- In native mode, a minimal recovery environment, verified boot slot and watchdog path are required.
- A user-space lease is not a kernel-enforced TTL. If the process enforcing a lease stops, kernel settings do not automatically revert unless an independent mechanism performs reconciliation.
- Hardware, power or supervisor failure may require firmware watchdog, external management hardware or operator recovery; software cannot guarantee survival of its own total substrate failure.

## 9. Contracts with the organism and runtime

### 9.1 BA Core ↔ BACKBONE

BA Core consumes normalized, versioned platform capabilities and evidence. It may request resource plans, but it does not gain privilege by constructing a request.

Minimum contract families:

- `PlatformIdentity`: platform, boot epoch, mode, supervisor/host identity and trust state;
- `PlatformCapability`: resource/device, feature, scope, source, version and support status;
- `ResourceObservation`: value, unit, scope, provider, timestamp/clock domain, freshness, confidence and provenance;
- `AuthorityGrant`: principal, target, operation set, scope, bounds, expiry, revocation and policy version;
- `ResourceActionProposal`: typed action, target, preconditions, bounded magnitude, duration, predicted effect and rollback plan;
- `ActionReceipt`: accepted/rejected/applied/partially-applied/failed, actual state, provider evidence and correlation ID;
- `RecoveryRecord`: checkpoint, journal, rollback decision and observed restoration outcome.

Contracts must be schema-versioned and deterministic to replay. Units, clock domains, ownership and authority must be explicit. No arbitrary shell command, raw path or unbounded numeric control is accepted as a resource action.

### 9.2 K.BA ↔ BACKBONE

K.BA is the operational runtime interface used to schedule and coordinate BA tasks, services, adapters and external tools. It requests execution capacity from the BACKBONE or hosted adapter, but it does not own platform authority.

Its responsibilities include:
- workload lifecycle and deadlines;
- task cancellation and graceful shutdown;
- process/service placement within granted execution boundaries;
- communicating resource demand and priority;
- preserving runtime state through BA Core checkpoint contracts;
- reporting application performance and workload identity.

### 9.3 Neural Backbone ↔ platform

Neural Backbone coordinates internal organs of the organism. It consumes the resources made available by K.BA/BA Core and the platform. It does not call privileged hardware interfaces directly.

The dependency direction is:

```text
BA organs <-> Neural Backbone <-> BA Core / K.BA
                                 |
                         Platform capability API
                                 |
                   BACKBONE or host authority adapter
                                 |
                           OS / supervisor
                                 |
                              hardware
```

## 10. Architecture alternatives — decisions deliberately open

A hypervisor, microkernel and kernel organization are not interchangeable categories.

- **Hypervisor** describes a mechanism for isolating and controlling virtual machines/domains.
- **Microkernel** describes a kernel architecture that minimizes privileged mechanisms and places more services in isolated user-space components.
- **Modular/monolithic kernel** describes how operating-system services and drivers are organized within the kernel boundary.
- **Hybrid architecture** may combine a hypervisor with a microkernel, modular kernel or service domains.

| Candidate/reference | Useful properties to investigate | Costs and open questions |
|---|---|---|
| Type 1 hypervisor (Xen as a reference) | Hardware-level domain isolation, vCPU and memory control, guest lifecycle | Driver/control domain, platform support, IOMMU, operational complexity |
| Microkernel (seL4 as a reference) | Small privileged core, capability-based interfaces, isolated services | Driver/service ecosystem, porting effort, verified configuration scope |
| Host-kernel virtualization (KVM as a reference for hosted development) | Reuse of host kernel facilities and hardware virtualization | Depends on host kernel and privileges; does not itself provide BACKBONE bare-metal sovereignty |
| Modular/monolithic native kernel | Direct OS integration, broad driver model and simpler service integration | Larger trusted computing base and failure coupling |
| Hybrid | Can separate platform supervision from native service/runtime domains | More contracts, cross-domain complexity and duplicated mechanisms if poorly designed |

**No candidate is selected by this document.** Selection requires an ADR supported by a prototype, threat model, workload requirements, hardware compatibility matrix, operational cost and recovery analysis.

## 11. Fault model and security requirements

The platform design must account for at least:

- BA workload crash, hang, memory pressure or runaway resource use;
- host OS service failure in hosted mode;
- guest OS crash or device-driver failure in sovereign mode;
- hardware-service/control-domain failure;
- stale or replaced device/media identity;
- corrupted or interrupted installation/update;
- telemetry loss, clock-domain mismatch, sequence replay and forged workload attribution;
- authority expiry or revocation during an operation;
- supervisor panic or control-plane failure;
- firmware, power or physical hardware failure.

Security and safety requirements:

1. Least privilege for each process/domain/service.
2. Explicit trust roots and signing-key lifecycle; component signatures do not prove benign behavior.
3. No self-authorization or self-approval by a plugin or target workload.
4. IOMMU and DMA protections where hardware supports them; absence is reported as a reduced isolation mode.
5. No bypass of Secure Boot or external security controls.
6. Secure update and recovery with last-known-good preservation.
7. Write-ahead intent/journal and post-action verification for privileged changes.
8. Compare-before-restore rollback to avoid overwriting legitimate external changes.
9. Denial and abstention are valid operational outcomes.
10. Recovery must be tested under injected failures, not inferred from successful normal shutdown.

## 12. Validation strategy and gates

### Gate P0 — Architecture baseline

- [x] Define BACKBONE as platform architecture rather than a single binary type.
- [x] Preserve hosted, sovereign and native modes.
- [x] Separate platform supervisor, control plane, hardware services and organism.
- [x] Define authority and evidence boundaries.
- [ ] Review and ratify open ADRs.

### Gate P1 — Hosted capability substrate

- [x] BA Core provides read-only Linux telemetry and cgroup evidence adapters in development branches.
- [x] Zyphon validated cgroup identity, detailed memory/PSI telemetry and cgroup-to-Shadow evidence composition; the observed target is a Flatpak-session service cgroup, not a delegated BA workload.
- [ ] Persist authenticated workload declarations and anti-replay state.
- [ ] Add genuine application instrumentation tied to the process/cgroup identity.
- [ ] Provision an explicitly delegated BA-owned test subtree with finite limits.
- [ ] Establish read-only and scoped writable host capability APIs separately.
- [ ] Add lifecycle service for BA-owned workloads.

### Gate P2 — BACKBONE UEFI foundation

PR #43 integrou UEFI Foundation, BA Setup, Hosted inventory H0.1 e Platform Discovery H0.2. PR #44 integrou H0.3/H0.4. PR #45 integrou H0.5 e o mapa arquitetural mestre. PR #46 integrou o contrato H0.4.1. PR #47 integrou H0.6 no squash `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`.

Estado atual:
- **H0.1:** Linux PCI/USB inventory read-only para o modo Hosted.
- **H0.2:** CPUID do logical processor corrente e presença de GUIDs UEFI ACPI/SMBIOS.
- **H0.3:** parsers ACPI RSDP/SDT/RSDT/XSDT e SMBIOS 2.x/3.x sobre slices.
- **H0.4:** range coverage no UEFI Memory Map; não cria mapping ou dereference.
- **H0.5:** parsers bounded MADT/SRAT/SLIT/MCFG sobre buffers fornecidos; não lê tabelas físicas nem acessa PCI config space.
- **H0.4.1 — integrado:** contrato de mapping read-only/lifecycle com request page-aligned, revisão do mapa e lease RAII. Não cria mapping físico; provider real e page tables continuam pendentes.
- **H0.6 — integrado pela PR #47:** descoberta PCI read-only por root bridge UEFI. Até 8 root bridges; 32 resource descriptors e 8 bus windows/root; até 512 funções e 32.768 config reads/root. Lê apenas DWORDs 0x00/0x08/0x0C/0x18; valida bus windows de bridges e resolve parent quando inequívoco. Code/test SHA `45b62e6f13b2beb7eb89faa4f614f011868a3974`: 160 testes, Clippy default/QEMU, PE/COFF e OVMF smoke com marcador após leitura PCI; squash `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`. UEFI pós-merge [PASS](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743791744); License Policy [PASS](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743791702).

Próximos:
- projetar o provider físico de mapping somente depois de definir Bootstrap, ownership do mapa e handoff de páginas;
- implementar o provider físico somente no contexto de Bootstrap/kernel que possua o mapa e a vida útil das páginas;
- reconciliar topologia ACPI com CPUID, SMBIOS e inventário de dispositivos sem extrapolar observações;
- ampliar a evidência PCIe sem writes: capacidades padrão/estendidas, BAR/resource topology por APIs explicitamente read-only, deduplicação de root bridges e escopo de identidade; manter BAR sizing, MMIO, DMA, interrupts e driver binding em gates separados;
- projetar installer em disco virtual descartável, Bootstrap e boot-information ABI versionada;
- implementar `ExitBootServices()` com retry limitado, Boot Manager e Recovery;
- validar end-to-end em QEMU/OVMF antes de qualquer validação física.

### Gate P3 — Supervisor proof of concept

- choose one architecture prototype only after ADR review;
- boot a minimal supervisor in QEMU/OVMF;
- create at least two isolated execution domains;
- validate memory and interrupt isolation, device-service boundaries and failure containment;
- crash/restart a guest without crashing the supervisor;
- measure supervisor and service-domain overhead;
- test rollback and recovery from corrupted guest images.

### Gate P4 — Native BA operating environment

- freeze kernel/service ABI and boot-info contracts;
- implement process/thread, memory, storage, network, time and device services;
- integrate trusted update, recovery and hardware capability discovery;
- run BA Core/K.BA services through versioned interfaces;
- establish declared hardware support tiers and graceful fallback.

### Gate P5 — Integrated organism and progressive authority

- connect metabolism and allostasis to real platform capability and resource evidence;
- preserve Shadow-first operation;
- pass Guardian, journal, leases, authorization and rollback gates before any closed-loop resource actuation;
- expand authority one resource class at a time, beginning with an isolated delegated test workload;
- compare hosted, sovereign and native modes with the same workload and measurement protocol.

## 13. Open Architecture Decision Records (ADRs)

| ADR | Decision required | Must compare | No premature assumption |
|---|---|---|---|
| BB-ADR-001 | Supervisor architecture | Type 1 hypervisor, microkernel, hybrid, kernel-integrated design | No immediate Xen/seL4/custom-kernel commitment |
| BB-ADR-002 | Control-domain model | Privileged domain, distributed hardware services, minimal supervisor APIs | No assumption drivers live inside the supervisor |
| BB-ADR-003 | Boot and trust chain | UEFI loader, Secure Boot, measured boot, keys, recovery | `ExitBootServices()` is not a hypervisor |
| BB-ADR-004 | Native kernel strategy | Adopt, adapt, or develop; modularity and driver model | No kernel rewrite solely for identity |
| BB-ADR-005 | Device assignment and DMA | IOMMU, interrupt remapping, passthrough and mediated devices | No arbitrary DMA trust |
| BB-ADR-006 | Power/thermal ownership | ACPI/OSPM, host APIs, firmware and vendor interfaces | No competing control of platform thermal state |
| BB-ADR-007 | Resource API and authority tokens | Scope, lifetime, revocation, journal and replay | No ambient root authority |
| BB-ADR-008 | Recovery independence | Guardian placement, watchdog, A/B image and external recovery | No self-recovery promise from a failed component |
| BB-ADR-009 | Supported hardware matrix | x86_64/UEFI initially, later ARM64 and device families | No universal hardware claim |
| BB-ADR-010 | BACKBONE ↔ BA Core/K.BA ABI | Schema, versioning, time, identity and ownership | No shared mutable global state |

## 14. Relationship to existing repository work

This architecture is additive and must not erase or silently rebase existing development lines.

- **PR #63 — UEFI Foundation:** the first implementation track for firmware entry, Setup, device discovery and eventually Bootstrap. Its UEFI-specific document remains the detailed implementation specification. This document supplies the higher-level platform architecture.
- **PR #70 — Phase 5.3:** temporal resource regulation in BA Core; currently an open Draft branch.
- **PR #71 — Phase 5.4:** adaptive checkpoint; currently stacked on #70.
- **PR #72 — Phase 5.5:** Shadow remediation, cgroup evidence pipeline and workload-bound application-performance provenance; currently stacked on #71.
- **PR #14 — historical unified integration:** must be decomposed by contracts and ownership; it is not a candidate for monolithic merge.
- **PRs #67/#68 — architectural documentation:** remain separate pending review and reconciliation. This document does not replace the master map, implementation status or roadmap.

No source code, workflow, boot configuration, physical disk or host setting is changed by this document.

## 15. Exit criteria for this architecture baseline

This document can be considered ratified when:

1. the project owner accepts the three modes and terminology;
2. the BACKBONE/BA Core/K.BA/Neural Backbone responsibility boundaries are reviewed;
3. the authority model is accepted;
4. the ADR register is assigned an order and decision owners;
5. the UEFI foundation document references this architecture without claiming unimplemented capabilities;
6. implementation status and roadmap are reconciled on a non-conflicting documentation branch.

A later implementation milestone can be declared complete only from code, test and validation evidence at an exact commit. This architecture document alone does not complete any runtime, supervisor, installer, kernel, driver or actuation gate.

## 16. Technical references

The following primary references inform the boundaries above:

- [UEFI Specification 2.10 — Boot Services and ExitBootServices()](https://uefi.org/specs/UEFI/2.10/07_Services_Boot_Services.html): Boot Services termination and OS-loader responsibility.
- [UEFI Specification 2.10 — Runtime Services](https://uefi.org/specs/UEFI/2.10/08_Services_Runtime_Services.html): separate runtime-service availability and restrictions.
- [Xen Project User Handbook — Introduction](https://handbook.xenproject.org/users/introduction.html): Type 1 hypervisor, domains and dom0 role.
- [Xen Project — Admin Guide Introduction](https://github.com/xen-project/xen/blob/master/docs/admin-guide/introduction.rst): minimal hypervisor responsibilities and hardware/control-domain split.
- [seL4 Documentation — The seL4 microkernel](https://docs.sel4.systems/projects/sel4/): microkernel model, service frameworks and verified-configuration scope.
- [Linux Kernel — Control Group v2](https://docs.kernel.org/admin-guide/cgroup-v2.html): delegation, hierarchical limits and controller interfaces.
- [Linux Kernel — KVM API](https://docs.kernel.org/virt/kvm/api.html): host-kernel virtualization interface and capability model.
- [UEFI Forum — ACPI Specifications](https://uefi.org/specifications): ACPI specification releases.
- [UEFI Forum — ACPI FAQ](https://uefi.org/faq): OS-directed configuration, power and thermal management.

References are architectural evidence, not blanket guarantees that a given computer exposes every mechanism. Implementation must record supported platform, firmware, kernel, driver and device versions.


---

## Implementation status — fork baseline (2026-12-07)

The platform architecture above remains the normative responsibility model; this status note records only the implementation evidence in the fork. PR #43 integrated the UEFI foundation, Hosted H0.1 and Platform Discovery H0.2. PR #44 integrated H0.3/H0.4 into `main` at merge `db43b999bdbfcfe008428cc8949694cfc10d3010`.

- **H0.1:** read-only Linux PCI/USB inventory adapter in BA Core.
- **H0.2:** CPUID snapshot for the logical processor running BA Setup and UEFI Configuration Table GUID presence inventory.
- **H0.3:** bounded ACPI/SMBIOS parsers over caller-supplied byte slices.
- **H0.4:** UEFI Memory Map interval coverage contract for minimum firmware entry-point ranges.
- **Validation:** PR #44 code/test SHA `e24a7523e6251b8d33f21e630e5593b6dd0eeb81` passed 6/6 PR workflows, including 94 UEFI crate tests and QEMU/OVMF; final documentation HEAD and merge SHA each passed six workflows.

**Implementation status after PR #47:** UEFI Foundation, H0.1–H0.6 and the H0.4.1 mapping-contract layer were integrated into `main` through squash merge `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`; later commits updated documentation only. H0.5 parsers remain limited to caller-supplied slices. H0.6 reads only the enumerated PCI Configuration DWORD offsets through EFI Root Bridge I/O, subject to explicit per-root bounds; it does not write configuration or access BAR/MMIO/I/O/DMA/interrupts/drivers. Code/test SHA `45b62e6f13b2beb7eb89faa4f614f011868a3974` passed 160 tests, rustfmt, Clippy default/QEMU, UEFI PE/COFF and OVMF smoke with a successful PCI-read marker. A concrete physical mapper, live firmware-table reads, BAR/resource allocation, driver control, installer, Bootstrap, `ExitBootServices()`, Boot Manager, Recovery, Platform Supervisor, hypervisor, IOMMU/DMA enforcement and Native environment remain unimplemented. No physical BACKBONE cold boot has been validated on Zyphon. No independent review submission is claimed for PR #47; the owner-authorized autonomous integration is not independent technical approval.

This status note does not change the authority boundaries defined above: Hosted remains host-controlled; Sovereign and Native remain target modes, not implemented capabilities. See [BA_IMPLEMENTATION_STATUS.md](BA_IMPLEMENTATION_STATUS.md) and [BA_CLAIMS_LEDGER.md](BA_CLAIMS_LEDGER.md) for canonical maturity and exact claims.
