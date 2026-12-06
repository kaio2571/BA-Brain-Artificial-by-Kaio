> **Importação seletiva no fork (2026-12-06):** especificação upstream associada à [PR #104](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/104), HEAD `be3548b471a03c955ed1c95224da4e03551e4e25`. Esta é a arquitetura HCIS — coordenação de inventário, compatibilidade e recuperação — e não implementação de instalador/driver. O documento é complementar à arquitetura BACKBONE v0.1; requisitos e estados executáveis continuam condicionados às evidências do fork.

# BA — Hardware Compatibility and Initialization System (HCIS)

**Document type:** architectural specification and implementation plan  
**Version:** 0.1.0  
**Snapshot:** 2026-11-24  
**Status:** specified / proposed; no functional HCIS implementation is claimed  
**Owner boundary:** BA BACKBONE Platform Control Plane, Hardware Service Domains and Operating Environment Manager, with distribution workflows coordinated by AILocal Universal  
**Related architecture:** [BA BACKBONE Platform Architecture](BA_BACKBONE_PLATFORM_ARCHITECTURE.md)  
**Related map:** [BA Architecture Master Map](BA_ARCHITECTURE_MASTER_MAP.md)

---

## 0. Purpose and evidence rule

The Hardware Compatibility and Initialization System (HCIS) coordinates hardware discovery, compatibility resolution, preparation, initialization validation and recovery across the BA operating modes.

Its purpose is to let the BA deployment adapt to the machine actually found, rather than require every computer to have identical hardware, operating system or driver set.

The HCIS is **not** a universal driver, a replacement for operating-system driver frameworks, a privileged device controller, or a second implementation of the BACKBONE Hardware Service Domains.

This document specifies architecture and staged work. It does not assert that HCIS, a complete installer, a universal offline driver library, or the sovereign/native boot paths already exist.

### 0.1 Required capability states

Every capability must be classified as one of:

- integrated and validated on the audited main commit;
- implemented on a branch or pull request;
- specified but not implemented;
- experimental / partially demonstrated;
- dependent on CI, emulation or physical-host validation;
- blocked or deferred with a named reason.

A detected device is not a supported device. A downloaded or installed driver is not a validated driver. A successful boot or visible display does not prove full device functionality or acceleration.

---

## 1. Architectural placement and ownership

HCIS is a logical coordination capability. It belongs primarily to the BACKBONE Platform Control Plane and coordinates with:

- **Hardware Service Domains:** execute or host complex device drivers and protocols where the active mode provides such domains;
- **Operating Environment Manager:** prepares and manages the host, guest or native BA operating environment and its compatible component set;
- **Boot & Trust Infrastructure:** verifies boot artifacts and supplies only the pre-boot services actually exposed by firmware;
- **Integrity Supervisor and Recovery & Continuity:** validate component provenance, contain failures and restore a known-good configuration;
- **AILocal Universal:** owns the user-facing distribution and installation workflow, package selection experience and operator confirmations;
- **BA Core / K.BA:** consume qualified platform inventory and capability evidence through versioned contracts; they do not acquire hardware authority merely by receiving observations.

### 1.1 HCIS is not a driver domain

HCIS resolves and coordinates; it does not need to execute every driver itself.

In hosted mode, the host operating system remains the physical hardware authority and owns driver loading, binding, permissions and device lifecycle. HCIS may query supported interfaces and, with explicit authorization, request the host package manager or documented driver-management interface to perform an operation.

In sovereign mode, device access is determined by the BACKBONE supervisor, domain assignment, IOMMU/DMA isolation and the selected Hardware Service Domain. HCIS cannot assume that a device is detachable from the host or safe to pass through.

In native mode, the BA Operating Environment must provide or reuse a compatible driver stack. A driver built for Linux or Windows is not automatically usable by a different kernel or ABI.

### 1.2 Deployment Manager boundary

“BA Deployment Manager” is retained as a proposed distribution/deployment role, not as a synonym for HCIS.

- AILocal Universal owns the user-facing installation and distribution workflow.
- BACKBONE Operating Environment Manager owns selection, preparation, lifecycle and rollback of platform environments according to mode H/S/N.
- HCIS supplies a hardware compatibility plan, qualified component candidates and post-install validation evidence.
- The host OS, guest OS, Hardware Service Domain or native kernel remains the actual driver execution authority in its respective mode.

This division avoids creating a second installer, driver loader or resource authority inside the organism.

---

## 2. Three official operating modes

HCIS preserves the official BACKBONE modes. These are platform modes, not three separate driver products.

| Mode | Hardware authority | HCIS behavior |
|---|---|---|
| H — Hosted | Conventional host OS | Read host inventory and capabilities; resolve compatible host-native packages; request installation only through authorized OS mechanisms; validate the resulting device state |
| S — Sovereign | BACKBONE supervisor over isolated domains | Resolve device assignment and service-domain compatibility; require explicit ownership, IOMMU/DMA and interrupt isolation evidence where applicable; never infer passthrough safety |
| N — Native | BACKBONE plus BA Operating Environment | Resolve drivers and firmware for the actual native kernel, ABI and architecture; support staged driver adoption and recovery |

Mode H is the initial implementation target because it can be developed without requiring a new kernel, hypervisor or UEFI handoff. It must not be described as sovereign control of the host.

---

## 3. Discovery and hardware identity

HCIS must identify what is present before selecting a driver. Discovery and compatibility are separate operations.

### 3.1 Inventory sources

The discovery adapters may use the interfaces available in the active environment, including:

- PCI / PCIe enumeration;
- USB enumeration and descriptors;
- ACPI tables and firmware-provided device paths;
- device-tree compatible strings where relevant;
- operating-system device inventory and driver-binding interfaces;
- storage, network, display and input subsystem metadata;
- firmware and platform identity exposed through supported APIs.

The source and scope of each field must be recorded. An absent field is unknown, not a wildcard.

### 3.2 Identity and compatibility tuple

A device record should preserve, when available:

- bus and topology path;
- vendor and product/device identifiers;
- subsystem vendor/device identifiers;
- revision, class and interface descriptors;
- compatible strings or operating-system modalias;
- architecture and operating-system target;
- kernel version and driver ABI constraints;
- currently bound driver and version;
- required firmware identifiers and versions;
- parent/child relationships and shared-controller dependencies;
- discovery timestamp, source and confidence/quality state.

PCI/USB vendor and device IDs alone are not sufficient to prove full compatibility. Some drivers require subsystem IDs, revision ranges, firmware, kernel features, signed modules, or device-specific quirks.

A topology path is diagnostic context, not a permanent identity. Re-enumeration, firmware changes, hotplug and hardware replacement require revalidation.

### 3.3 Discovery states

Each device should have an explicit state such as:

- discovered;
- identified;
- partially identified;
- driver already bound;
- candidate driver found;
- firmware missing;
- incompatible;
- unsupported;
- initialization pending;
- initialized but not functionally validated;
- validated for a named capability;
- degraded;
- recovery required.

HCIS must not collapse these states into a single “supported” boolean.

---

## 4. Driver and firmware resolution

### 4.1 Candidate sources, in priority order

The resolver should consider:

1. an already installed and functioning host driver;
2. a locally cached, previously qualified package for the exact compatible environment;
3. the host operating system's trusted and configured package repositories;
4. the hardware vendor's official distribution channel, when applicable;
5. a reviewed source package or manually supplied package with verified provenance;
6. operator-assisted recovery media when no safe automatic source is available.

Public code hosting is a discovery source, not an automatic trust anchor. A repository being public or popular does not prove that a driver is authentic, maintained, safe, licensed for redistribution or compatible with the target kernel.

### 4.2 Package manifest

An offline or downloadable component package should carry a machine-readable manifest with, at minimum:

- package identity, version and format;
- supported hardware IDs and revision ranges;
- supported OS, architecture and kernel/driver ABI range;
- driver and firmware file inventory;
- cryptographic digests and signature metadata;
- source/provenance and build information where available;
- license and redistribution constraints;
- dependencies, conflicts and required capabilities;
- installation/removal method through the target OS package mechanism;
- validation procedure and known limitations;
- rollback compatibility and last-known-good reference.

Signatures establish artifact authenticity relative to a trusted key; they do not prove that a driver is harmless or functionally correct. Integrity, provenance, authorization, compatibility and behavior are separate checks.

### 4.2.1 Camadas de assinatura e trust domains — exemplo Linux/Arch

Uma recuperação pode envolver mais de uma assinatura, com objetos, algoritmos, chaves e verificadores distintos. O HCIS deve registrar cada camada separadamente:

1. **Assinatura do pacote da distribuição:** um arquivo de pacote Arch como `wireless-regdb-2026.09.03-1-any.pkg.tar.zst` possui uma assinatura destacada `.sig`. Ela protege o artefato do pacote e deve ser verificada pelo GPG/keyring configurado para Pacman, exigindo validade criptográfica e confiança da chave do empacotador.
2. **Assinatura do banco regulatório:** `regulatory.db.p7s` é a assinatura PKCS#7 destacada do conteúdo de `regulatory.db`. O consumidor é o kernel Linux `cfg80211`, quando sua configuração exige assinatura do regdb. A Kconfig distingue `CONFIG_CFG80211_REQUIRE_SIGNED_REGDB` e `CONFIG_CFG80211_USE_KERNEL_REGDB_KEYS`; a segunda permite chaves fornecidas com o kernel e depende da primeira.

Essas verificações não são intercambiáveis. Uma `.sig` Arch válida prova a autenticidade do pacote perante o trust root da distribuição; não demonstra que o kernel aceitará a assinatura PKCS#7 interna. Da mesma forma, a aceitação da `.p7s` pelo kernel não substitui a verificação de origem e integridade do pacote que transportou os arquivos.

Antes de uma transação local, o HCIS também deve registrar a política efetiva do Pacman: `SigLevel`, `LocalFileSigLevel` e `RemoteFileSigLevel`. Uma assinatura válida isoladamente não prova que a política configurada para aquele tipo de transação a exige/aceita, nem concede autorização operacional. O resultado deve ser preservado por contexto (pacote local, banco de dados ou repositório), sem assumir herança de política não verificada.

**Regra HCIS:** o manifesto deve tipar cada assinatura por objeto protegido, formato, algoritmo, signer fingerprint/identidade, trust store, verificador e resultado. Não colapsar as camadas em um campo booleano `signature_valid`.

### 4.2.2 Reutilização de build provenance do BA Core

O `ba_core` integrado na `main` já possui `build_provenance` e `build.rs` para embutir o SHA Git completo do código-fonte quando o subconjunto de fontes do BA Core está limpo. Se a árvore está modificada, se Git não está disponível ou se a revisão não pode ser validada como SHA completo, o valor fica indisponível (`None`/`unknown`).

Esse mecanismo pode identificar a revisão-fonte de uma compilação BA e deve ser reutilizado para rastreabilidade dos próprios artefatos BA. O próprio módulo declara expressamente que a revisão embutida **não é atestação criptográfica nem prova de supply chain**. Portanto:

- `compiled_source_revision()` pode preencher o campo de revisão-fonte do manifesto de um componente BA;
- não valida assinatura de pacotes do SO, firmware, chaves de empacotador, licença, hash de arquivo instalado ou cadeia de distribuição;
- não substitui a verificação `.sig` do Pacman, assinatura interna PKCS#7 de firmware/dados ou validação de proveniência de componentes externos;
- não deve promover `unknown` para confiável nem transformar um SHA Git em identidade autenticada.

Auditoria de origem no snapshot `main` `a48c38292626304a2587ad3a1e07b7cf6b2a398c`: `ba_core/src/build_provenance.rs` (`5e9588561f0d5167d95d4527144b7e57ed74764e`) e `ba_core/build.rs` (`609a455db418c7dd3d1f25b10a591150b940f504`). O `ba_core/Cargo.toml` não declara dependências Cargo externas. A decisão é reutilizar essa identidade de compilação BA sem criar um segundo mecanismo de revisão-fonte, mantendo verificação de pacotes do host no trust stack do SO.

Referências de implementação: [pacman-key(8)](https://man.archlinux.org/man/pacman-key.8.en); [regulatory.bin(5)](https://man.archlinux.org/man/core/wireless-regdb/regulatory.bin.5.en); [Linux net/wireless/Kconfig](https://github.com/torvalds/linux/blob/master/net/wireless/Kconfig).

### 4.3 Driver versus firmware

- **Driver:** software executed by the host OS, guest OS, service domain or native environment to control a device.
- **Firmware:** code/data loaded into or executed by the device/controller, often with separate licensing and distribution conditions.
- **Compatibility adapter:** a bounded translation layer between supported interfaces; it is not a substitute for a missing hardware driver unless it implements the required protocol.

A device can have a compatible driver but still fail initialization because required firmware is absent, mismatched or rejected.

### 4.4 No cross-platform driver assumption

A Windows driver is not automatically usable on Linux or on a future native BA kernel. Compatibility depends on execution model, ABI, architecture, kernel interfaces, signing policy, firmware, licensing and device ownership.

Reuse or adaptation is allowed only after technical and legal review. The native mode may reuse a mature kernel or driver stack rather than reimplement every driver, but the selected stack and its support boundary must be explicit.

---

## 5. Offline installation and connectivity recovery

Connectivity cannot be an absolute prerequisite for recovering connectivity.

The installer and recovery environment should have a small, versioned offline component set sufficient to access installation media and attempt supported network recovery. It must not bundle every driver for every device.

### 5.1 Minimal offline set

The initial package set should prioritize:

- storage and filesystem support required to read installation/recovery media;
- basic USB host-controller and USB mass-storage support where the environment provides it;
- basic keyboard and pointer input where available;
- a small set of common network drivers/firmware selected for the target distribution;
- known-supported USB tethering protocols and their dependencies;
- basic display output for installation and recovery;
- package verification and rollback tooling.

The exact contents must be selected from an audited target matrix and license review, not guessed or described as universal.

### 5.2 Recovery order

When the primary network device is unavailable, the workflow may try:

1. an already functioning network interface;
2. a separately supported USB Ethernet/Wi-Fi adapter;
3. phone USB tethering, if the phone mode, USB controller and corresponding host driver/protocol are supported;
4. a driver/firmware package transferred through removable media;
5. assisted manual installation with explicit operator confirmation.

USB tethering is not guaranteed to work with every phone or operating system. Implementations may expose different protocols, such as CDC-ECM, CDC-NCM or RNDIS; the exact protocol must be discovered and supported by the active OS.

The recovery environment must remain usable without the newly installed network driver whenever the platform permits.

### 5.3 Transaction and rollback

Before a privileged driver change:

- record the current driver, package and firmware state;
- preserve the prior known-good package/configuration;
- validate package identity, integrity, license and compatibility;
- obtain required operator authorization;
- use the target OS package manager or supported installation mechanism;
- avoid arbitrary install scripts where a declarative package transaction is available;
- capture the result and device re-enumeration;
- retain a boot/recovery path that does not depend on the changed driver.

If initialization or validation fails, the system should restore the previous package/configuration or enter a documented degraded recovery mode. Automatic rollback is permitted only when the rollback mechanism itself is qualified and the target remains unambiguous.

---

## 6. Device-class initialization strategy

### 6.1 Network adapters

The network path should:

1. discover bus and device descriptors;
2. identify vendor/product/subsystem/revision where available;
3. inspect the currently bound driver;
4. check required firmware and kernel compatibility;
5. resolve a trusted candidate from local cache or configured source;
6. request installation through the active OS mechanism;
7. verify device initialization and interface creation;
8. validate link state, address configuration, routing, DNS and actual data transfer as separate checks;
9. record the exact hardware/driver/firmware/OS combination that passed.

A device marketed as “generic” may still require a chipset-specific driver or firmware.

### 6.2 Keyboard and pointer

- Prefer firmware-provided pre-boot input interfaces when available.
- In the operating environment, use the platform's supported USB HID stack for conventional keyboards and pointers.
- PS/2 support is optional and target-dependent.
- Bluetooth input is a separate capability requiring a working controller, firmware, pairing flow and Bluetooth stack.

A working firmware input protocol does not prove that the full OS input stack is operational.

### 6.3 Display and GPU

Separate basic display output from full GPU functionality.

- **Pre-boot/basic:** use a firmware-provided GOP framebuffer or another supported basic display interface when present.
- **Operating-environment driver:** identify the exact GPU, architecture, firmware and compatible driver stack.
- **Acceleration:** validate graphics APIs, compute APIs, memory management, device reset and workload execution independently.

A visible installer or framebuffer does not prove accelerated graphics, compute capability, stable VRAM management or performance.

### 6.4 Storage and controllers

The compatibility matrix must distinguish:

- SATA/AHCI;
- NVMe;
- PCIe topology and bridges;
- USB host controllers and mass storage;
- filesystems and volume formats;
- firmware Block I/O availability;
- native operating-environment drivers.

UEFI Block I/O is available only for devices exposed by the firmware; it is not a universal substitute for operating-system storage drivers. The environment containing the installer must be able to read the media and target device before it can install further components.

### 6.5 Other device classes

The architecture can later add Wi-Fi, Bluetooth, audio, thermal sensors, embedded controllers, accelerators and vendor-specific PCIe devices through versioned class adapters. New classes must not require rebuilding the BA organism's core.

---

## 7. Per-machine compatibility profile

HCIS may maintain a profile containing:

- discovered hardware and stable identifiers where appropriate;
- firmware, OS, architecture and kernel versions;
- installed drivers and firmware versions;
- validated capabilities and exact validation scope;
- known limitations and failed combinations;
- recovery packages and last-known-good configuration;
- hardware changes and profile revalidation history.

The profile is evidence, not a permanent truth. Revalidate after OS/kernel updates, firmware changes, device replacement, bus topology changes or package updates.

Persist only the information needed for compatibility and recovery. Avoid collecting unrelated serial numbers or other device identifiers when a less identifying hardware key is sufficient. Profiles must be versioned and portable only when the target compatibility conditions match.

---

## 8. Security and authority invariants

1. Discovery does not grant permission to install, unload, bind, reset or assign a device.
2. In mode H, the host OS remains the driver and physical-device authority.
3. In modes S/N, device assignment and driver ownership must be proven by the supervisor and service-domain architecture.
4. A driver is privileged code and must be treated as part of the platform attack surface.
5. Signature, digest, provenance, license, compatibility and runtime behavior are distinct qualification dimensions.
6. No automatic firmware update, UEFI variable rewrite, boot-entry rewrite, kernel replacement or device passthrough is introduced by the HCIS specification.
7. No driver package is executed solely because it was found online or matched a vendor/device ID.
8. Failed or ambiguous identification results in abstention or operator-assisted recovery.
9. Every installation or device-ownership change must be auditable and reversible where technically possible.
10. HCIS cannot promise support for hardware whose driver, firmware, documentation, interface or legal redistribution terms are unavailable.

---

## 9. Validation and acceptance gates

Validation is capability-specific. Each successful result must state the exact device, environment, driver, firmware, version and test scope.

| Gate | Deliverable | Acceptance evidence |
|---|---|---|
| H0 — Inventory | Read-only Linux inventory adapter | PCI/USB records with source, IDs, unknown fields and stable parsing |
| H1 — Resolver | Compatibility database and candidate resolver | Positive, negative, ambiguous and unsupported cases; no automatic installation |
| H2 — Offline cache | Minimal signed/verified package cache | Manifest validation, digest/signature handling, license and dependency checks |
| H3 — Network recovery | Offline recovery workflow | Tested primary-network failure, USB adapter, tethering only for named supported protocols, and removable-media path |
| H4 — Installation transaction | Authorized package operation | Before/after evidence, failure injection, rollback and recovery path |
| H5 — Device validation | Class-specific functional probes | Separate initialization, link/data transfer, input, display, storage and acceleration checks |
| S gates — Sovereign | Device service-domain and assignment path | Isolation, DMA/IOMMU, interrupt, ownership, fault-containment and recovery evidence |
| N gates — Native | Native driver compatibility | Kernel/ABI compatibility, driver/firmware qualification, boot and recovery on named hardware |

QEMU/OVMF can validate parts of firmware discovery and boot flow. It cannot prove compatibility with arbitrary physical network adapters, GPUs, storage controllers, firmware implementations or laptops. Physical tests must use explicitly identified devices.

---

## 10. First real-world validation case

The first practical case is a computer whose network adapter does not work after OS reinstallation until a phone is used to provide temporary connectivity and the required driver is installed.

Do not guess the adapter model or driver. First collect:

- PCI inventory (for integrated/PCIe devices);
- USB inventory (for USB adapters);
- current driver binding and kernel messages;
- distribution and kernel version;
- required firmware messages;
- exact phone tethering mode/protocol.

On Linux, initial read-only commands may include:

    lspci -nnk
    lsusb
    ip link
    journalctl -k -b

The commands are discovery aids, not a complete diagnosis. The first case should prove identification, trusted package resolution, offline/alternative acquisition, installation authorization, network validation, profile recording and recovery.

---

## 10.1 Existing repository capabilities — audit 2026-11-24

The HCIS design was checked against the current repository branches and the existing BA Core/BACKBONE contracts. The detailed file-by-file findings, exact branch states, reuse matrix and H0.1 gate are recorded in [BA_HCIS_EXISTING_CAPABILITIES_AUDIT_2026-11-24.md](BA_HCIS_EXISTING_CAPABILITIES_AUDIT_2026-11-24.md).

The audit found reusable but non-equivalent capabilities:

- \`model_hub/hardware.py\` (PR #14) has a Linux resource profile and best-effort GPU discovery through DRM sysfs. It is not a generic PCI/USB inventory or driver resolver.
- \`model_hub/compatibility.py\` (PR #14) checks model/resource requirements; it does not validate driver, firmware or kernel ABI compatibility.
- \`core/neuralinjector/resources.py\` (PR #14) supplies logical profiles, resource budgets and recommendations; it does not install drivers or enforce hardware quotas.
- BA Core \`hardware_telemetry\`, \`BodySurvey\`, \`BodyAwareness\`, Linux procfs/hwmon and process/cgroup memory telemetry are present in the audited \`main\` commit \`a48c38292626304a2587ad3a1e07b7cf6b2a398c\`. They provide typed read-only telemetry and observation/calibration, not generic device inventory.
- BA Core \`BodyAwareness\` consumes externally supplied device profiles and observations; it is not a hardware discovery adapter. Its current documentation still records integration gaps with K.BA, OS hardware discovery and the Adaptive Resource Manager; these need separate reconciliation.
- BACKBONE UEFI Hardware Discovery (PR #63) inventories firmware-visible memory and Block I/O devices, with session-scoped storage topology/identity evidence. It is not generic PCI/USB, network, HID or GPU enumeration.

At the audited snapshot, PR #14 was open Draft and GitHub reported \`mergeable=false\`; its HardwareProfiler/model_hub and NeuralInjector code is not integrated. BA Core telemetry/BodySurvey/BodyAwareness code is already present in \`main\` and can be reused directly. PR #63 was open Draft and its UEFI discovery remains branch-only. HCIS must preserve these different integration states and dependency boundaries.

**Ownership decision:** HCIS owns discovery orchestration, normalized inventory and compatibility resolution. BACKBONE owns platform authority, environment lifecycle and hardware-service ownership. OS/service-domain/native stacks execute drivers. BA Core BodySurvey aggregates telemetry; Body Awareness/SelfModel consume qualified evidence. NeuralInjector/model hub consume resource profiles but do not become the driver installer.

**First implementation gate:** H0.1 Linux hosted read-only PCI/USB inventory, allowlisted sysfs sources, fixture tests and named-host validation. Do not start package installation, driver binding, firmware updates, device reset or privileged writes in this gate.

**Current prototype status (2026-11-24):** PR #105 branch `feature/ba-hcis-linux-inventory-h0.1`, exact HEAD `4be81bd1efa69c7a16f7784576a90101b780b4fa`. It adds strict USB topology grammar validation and PCI device/function range checks with regression fixtures. Exact-head BA Core workflow run `45443292851` passed formatting, Clippy and tests on Rust 1.75.0 and stable (199 library tests + 4 example tests per toolchain); License Policy also passed. Earlier Clippy failures on intermediate heads were corrected.

**Physical validation completed on Zyphon:** the exact expected HEAD was fetched and matched; `cargo test --offline --all-targets` passed 199 library tests plus 4 example tests, with zero failures. The exact-head inventory probe exited 0 and recorded 39 topology records (18 PCI and 21 USB device/interface records); PCI/USB sources were available and the probe reported `host_writes=0`, `driver_actions=0`, `firmware_actions=0`. The Realtek USB Wi-Fi adapter `0BDA:B851` was identified on interface `1-7:1.2`, bound to in-tree driver `rtw89_8851bu`; its host network interface was UP and the boot evidence showed the chip-family firmware loaded and successful Wi-Fi association. The wired Realtek PCI Ethernet controller `10EC:8168` was bound to `r8169`; its interface was DOWN/NO-CARRIER at capture, not driverless. A local `lsusb` product-name mismatch for USB ID `0C45:8006` was treated as a naming-database discrepancy, not authoritative identity.

**Package/firmware provenance follow-up:** `rtw89_8851bu` is an in-tree module owned by `linux 7.3.4.arch1-2`; `rtw89_8851b` declares `rtw89/rtw8851b_fw-1.bin`, whose resolved file is owned by `linux-firmware-realtek 20261019-1`. Exact-version archives for both packages and `.sig` sidecars were found in the local Pacman cache. A subsequent read-only Zyphon run of verifier v2 authenticated both exact archives with `VALIDSIG` + `TRUST_FULLY` against a temporary copy of Pacman's trust data. This does not validate every installed file or the separate PKCS#7 signature for `regulatory.db`; offline recovery was not performed. Separately, `wireless-regdb` is not installed, neither `regulatory.db` nor `regulatory.db.p7s` exists in the checked firmware paths, and no `wireless-regdb` archive is in the inspected cache. `cfg80211` declares both regulatory files. Earlier boot evidence showed a failed regulatory database load followed by successful Wi-Fi association; association does not establish that regulatory data is unnecessary or that channel/power policy is fully available.

**Official Arch package candidate observed during this audit:** `wireless-regdb 2026.09.03-1` is listed in the official `core` repository for architecture `any`; its file list contains both `usr/lib/firmware/regulatory.db` and `usr/lib/firmware/regulatory.db.p7s`. The package page lists runtime dependencies `bash` and `iw`, and identifies Tobias Powalowski as packager/signing identity. This is a candidate version/source snapshot, not an instruction to install; confirm the target repository/package version and dependencies at acquisition time. The package archive signature and the internal PKCS#7 regdb signature remain separate validation gates. The current official Arch metadata for `iw 6.17-1` lists `libnl` as its runtime dependency, so the offline dependency chain to inspect is `wireless-regdb → iw → libnl` (plus `bash`). The current Arch `linux 7.3.5.arch1-1` metadata lists `wireless-regdb` as an optional dependency for correct wireless channels; this is a newer kernel package than Zyphon's installed `7.3.4.arch1-2`, so it is contextual evidence only and does not prove why the older installation lacks the package.

H0.1 is therefore **CI/fixture and named-host validated for this Linux inventory scope, but remains branch-only and is not integrated**. This does not establish universal hardware coverage or implement the HCIS resolver, offline package cache, installer, firmware recovery or rollback. No package installation, network access, driver action, firmware change or host configuration modification occurred during these physical/provenance diagnostics.
---

## 11. Initial implementation sequence

1. Audit current repository modules and contracts before creating code; reuse existing BACKBONE inventory and UEFI discovery work.
2. Specify the HCIS inventory schema and Linux hosted-mode adapter.
3. Implement read-only PCI/USB inventory and driver-binding observation.
4. Build a compatibility catalog with explicit confirmed / candidate / unknown states.
5. Define the offline package manifest and trust/ license checks.
6. Validate the developer's network-adapter case without guessing its chipset or driver.
7. Implement authorized package-manager integration and transactional rollback.
8. Add device-class functional validation, starting with network, storage and basic input.
9. Extend to display/GPU and other classes only after named hardware coverage exists.
10. Design sovereign service-domain and native-driver paths as separate ADR/prototype gates.

The first implementation must not add privileged host writes, device reset, cgroup enforcement, firmware changes or automatic driver installation. Begin with inventory and resolution in read-only mode.

---

## 12. Open decisions and risks

- Canonical inventory schema and hardware identity lifetime.
- Compatibility database format, update cadence and ownership.
- Trusted package roots and key lifecycle.
- Offline package size versus hardware coverage.
- License and redistribution policy for firmware blobs and vendor packages.
- Supported Linux distributions and kernel ABI range for the first hosted implementation.
- Device reset and hotplug semantics.
- Driver isolation strategy for sovereign mode.
- Native kernel/base-kernel strategy and reuse boundary.
- Secure Boot and signed module policy by distribution.
- Privacy and portability rules for machine profiles.

These decisions require focused ADRs or experiments. They must not be silently resolved by implementation defaults.

---

## 13. Current status

This specification consolidates the HCIS proposal and the installation, compatibility, offline recovery and device-class discussions from 2026-11-24.

At this snapshot:

- HCIS: overall coordination architecture specified; H0.1 Linux PCI/USB inventory implemented in PR #105 and CI/fixtures plus named-host validated on exact HEAD `4be81bd1efa69c7a16f7784576a90101b780b4fa`; branch-only, not integrated;
- BA Deployment Manager: proposed role; ownership boundaries defined here, implementation not verified;
- offline driver/firmware cache: proposed;
- per-machine compatibility profile: specified concept, implementation not verified;
- hosted Linux PCI/USB inventory: PR #105 exact HEAD `4be81bd1efa69c7a16f7784576a90101b780b4fa` passed CI (199 library + 4 example tests on Rust 1.75 and stable; format/Clippy/tests and License Policy) and exact-head physical Zyphon validation (39 topology records; zero host writes/driver/firmware actions); branch-only, not integrated;
- network adapter study case: Realtek USB Wi-Fi hardware, in-tree driver and firmware provenance identified on Zyphon; exact cached `linux` and `linux-firmware-realtek` archives authenticated by verifier v2 (`VALIDSIG` + `TRUST_FULLY`); `wireless-regdb`, `iw`, `regulatory.db` and `regulatory.db.p7s` absent from the inspected host state/paths; cfg80211 embedded regulatory certificates loaded, but `regulatory.db` request failed with `-2`; PKCS#7 validation was not performed because the files were absent; the Zyphon diagnostic is closed without installation or recovery; generic HCIS resolver/trust/recovery capabilities remain pending;
- sovereign and native driver/service-domain paths: architectural work, not operationally validated.

### 13.1 Encerramento do estudo regulatório Wi-Fi no Zyphon — 2026-11-24

O diagnóstico foi encerrado sem recuperação do host. A captura de 19:10–19:12 (-03:00) confirmou kernel `7.3.4-arch1-2`, ambas as opções de signed-regdb habilitadas, ausência de `wireless-regdb`/`iw` e ausência de `regulatory.db`/`regulatory.db.p7s` nos caminhos examinados. O boot log confirmou os certificados X.509 regulatórios incorporados `sforshee` e `wens` carregados pelo `cfg80211`, seguido pela falha de solicitação de `regulatory.db` com `-2`.

A consulta anterior a `.builtin_trusted_keys` e `.secondary_trusted_keys` não era uma verificação do keyring regulatório. A implementação upstream do `cfg80211` usa o keyring dedicado `.builtin_regdb_keys` para validar a assinatura PKCS#7 sobre o banco (https://github.com/torvalds/linux/blob/master/net/wireless/reg.c). Como os arquivos regulatórios estavam ausentes, a validação PKCS#7 e a aceitação pelo kernel permanecem **não testadas**, não reprovadas.

As assinaturas dos arquivos de pacote em cache de `linux` e `linux-firmware-realtek` foram verificadas separadamente como válidas e plenamente confiáveis pelo verificador read-only v2. Isso não se estende ao banco PKCS#7. Nenhuma instalação, download, alteração de configuração, operação de driver ou reboot foi realizado. Esta evidência fecha somente o estudo host-specific; não implementa o resolver ou a recuperação genérica do HCIS.

The current BACKBONE UEFI Foundation must remain separately classified. Firmware identity, Device Path and Block I/O inventory do not constitute a complete driver framework, installer, kernel or native operating environment.

---

## 14. Related architecture and references

- [BA BACKBONE Platform Architecture](BA_BACKBONE_PLATFORM_ARCHITECTURE.md)
- [BA Architecture Master Map](BA_ARCHITECTURE_MASTER_MAP.md)
- UEFI Specification — Boot Services and protocols: https://uefi.org/specs/UEFI/2.10/
- Linux kernel PCI support: https://www.kernel.org/doc/html/latest/PCI/
- Linux kernel USB support: https://www.kernel.org/doc/html/latest/driver-api/usb/
- Linux firmware request infrastructure: https://www.kernel.org/doc/html/latest/driver-api/firmware/
- Linux kernel driver model: https://www.kernel.org/doc/html/latest/driver-api/driver-model/
- Linux cgroup v2 and delegation: https://www.kernel.org/doc/html/latest/admin-guide/cgroup-v2.html

These references identify technical areas to investigate. Their mention does not mean that a given driver, protocol or firmware path is implemented or supported by the BA.

---

## 15. Maintenance rule

Changes to HCIS must record the affected mode, owner, device class, contract/schema version, source and trust policy, exact validation scope, physical hardware tested, recovery behavior and remaining limitations.

Do not promote a candidate to validated support based only on inventory match, package installation, CI, QEMU or a successful boot. Preserve negative and inconclusive results.

**Architectural objective:** adapt the BA installation and platform services to the real hardware, while preserving the authority of the active operating system or BACKBONE mode, and increasing device coverage through verified, reversible and extensible compatibility work.
