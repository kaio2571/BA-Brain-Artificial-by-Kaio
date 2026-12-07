> **Proveniência e integração no fork (2026-12-07):** UEFI Foundation, H0.1 e H0.2 foram integrados pela PR #43 no squash `e55407fd2b1ef33acc8aa05285784c9a783667d3`; H0.3/H0.4 foram integrados pela PR [#44](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/44) no squash `db43b999bdbfcfe008428cc8949694cfc10d3010`. A PR #44 foi baseada em `e55407fd2b1ef33acc8aa05285784c9a783667d3`, code/test SHA `e24a7523e6251b8d33f21e630e5593b6dd0eeb81` e HEAD documental `888c1a469caa5274d41e29b132889995edc77559`. Os seis workflows passaram nos dois HEADs; o conjunto pós-merge também passou no merge SHA. A revisão independente foi dispensada por autorização explícita do mantenedor, sem parecer independente. A arquitetura H/S/N deriva da upstream PR #73; HCIS #104 e Hosted PCI/USB H0.1 #105 foram portados seletivamente. Não há instalação física nem cold boot no Zyphon demonstrados.

# BA BACKBONE — UEFI Foundation v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Status:** UEFI Foundation + Platform Discovery H0.1–H0.4 integrados na `main`; H0.3/H0.4 são contratos de parsing e cobertura de intervalo, não leitura de payload físico.  
**Integrated branch:** `main`  
**Integrated HEAD at this reconciliation:** `db43b999bdbfcfe008428cc8949694cfc10d3010`  
**Scope:** first native firmware-started execution path for BA BACKBONE.

This document distinguishes architectural intent from executable behavior. The presence of this specification does not mean the installer, Bootstrap, kernel handoff or recovery path already works.

## 1. Architectural objective

Demonstrate a repeatable chain in a disposable virtual machine:

1. Start through UEFI firmware (OVMF).
2. Launch BA Setup from a test EFI System Partition.
3. Discover firmware-exposed platform information.
4. Install a separately built BA Bootstrap to a virtual disk.
5. Power off the VM.
6. Boot the installed virtual disk through the Bootstrap.
7. Validate and load a minimal test kernel image.
8. Demonstrate a controlled handoff, with `ExitBootServices()` handled by the Bootstrap.
9. Recover a disposable installation after deliberate corruption.

The first milestone is not a complete kernel and does not prove that BA already manages the whole machine without an operating system. The current proof is narrower: OVMF launches BA Setup from the removable-media fallback path; BA Setup queries the firmware identity, memory map and Block I/O protocol handle set, then emits a QEMU debugcon marker. The smoke test does not capture or assert the printed numeric inventory. It does not prove installation to a fixed virtual disk or a kernel handoff.

## 2. Separation of responsibilities

| Component | Responsibility | UEFI services |
|---|---|---|
| BA Setup | Inventory, install planning, partition and file operations, verification | Uses Boot Services; does not call `ExitBootServices()` |
| BA Hardware Discovery | Read-only inventory of firmware-visible CPU, memory map and device protocols | Uses Boot Services while available |
| BA Bootstrap | Locate installation, validate manifest and image, obtain final memory map, prepare handoff | Uses Boot Services until the handoff |
| BA Boot Manager | Select boot entry/version and recovery target | Configuration shared with Bootstrap |
| BA Recovery | Verify and restore boot files from a known-good version/source | Uses Setup/Recovery environment; never overwrites last known-good copy first |
| Test kernel | Minimal freestanding image used to prove handoff | Must not depend on Boot Services after handoff |

These are modules and contracts within one infrastructure, not five unrelated products. The first implementation may keep some responsibilities in one package while preserving explicit module boundaries.

## 3. Initial repository boundary

`ba_backbone/` is an independent package, not a workspace member of `ba_core/`.

Reasons:

- BA Core currently declares Rust 1.75 as its MSRV.
- `uefi` 0.41.0 requires Rust 1.91.
- UEFI binaries use a distinct target and ABI.
- The EFI package must not force a toolchain upgrade or target configuration on BA Core.
- Shared contracts can be extracted later only when a real consumer and stable interface exist.

The initial EFI target is `x86_64-unknown-uefi`. Architecture-neutral interfaces should be preferred where useful, but multi-architecture support is not an acceptance criterion for v0.1.

## 4. Initial implementation status

| Item | Status | Evidence / next gate |
|---|---|---|
| Separate BACKBONE package | IMPLEMENTED IN BRANCH | `ba_backbone/Cargo.toml` |
| UEFI target selection | SPECIFIED | CI cross-build |
| `no_std` UEFI entry point | IMPLEMENTED IN BRANCH | `ba_backbone/src/bin/ba_setup.rs` |
| Firmware console identity output | IMPLEMENTED IN SOURCE; application execution demonstrated by QEMU debugcon marker | QEMU + OVMF smoke run `45071986709` |
| Hardware Discovery | PARTIAL IMPLEMENTATION; READ-ONLY H0.2 VALIDATED IN VM | Firmware identity/memory map, Block I/O and Device Path; current-processor CPUID snapshot; ACPI/SMBIOS configuration-table GUID presence only. Code/test HEAD `a9af12e`; 63 tests, Clippy, PE/COFF and QEMU/OVMF smoke PASS. Table payloads and platform topology are not parsed |
| Disk selection and partitioning | PROPOSAL | GPT/FAT32 test-disk implementation |
| Installation manifest and hashes | PROPOSAL | Versioned schema and corruption tests |
| BA Bootstrap | PROPOSAL | Separate EFI executable |
| Kernel image loader | PROPOSAL | Format decision and validation tests |
| Memory-map handoff | PROPOSAL | UEFI memory-map tests |
| `ExitBootServices()` retry | PROPOSAL | Stale map-key and allocation-race tests |
| Boot Manager | PROPOSAL | Boot config and fallback selection |
| Recovery | PROPOSAL | Corruption and rollback tests |
| QEMU + OVMF automation | DEMONSTRATED IN CI | [fork PR run `47712195496`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47712195496); [fork push run `47712191379`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47712191379) |
| Physical hardware validation | PENDING | Explicit target-host test |

## 5. UEFI lifecycle and critical boundary

The intended flow is:

```text
UEFI firmware
    |
    +--> BA Setup (installation environment)
    |       |
    |       +--> prepare virtual disk and install Bootstrap
    |
    +--> BA Bootstrap (installed disk)
            |
            +--> locate configuration and installation
            +--> validate image and manifest
            +--> load minimal kernel image
            +--> obtain final UEFI memory map
            +--> ExitBootServices(image_handle, map_key)
            |       |
            |       +--> if map key is stale: reacquire map and retry safely
            |
            +--> transfer control to the kernel entry point
```

The final map key can become stale if the memory map changes after it is obtained. The Bootstrap must minimize work between map acquisition and `ExitBootServices()`, avoid allocations in that interval, and handle the firmware's invalid-parameter result by reacquiring the map. Retry behavior must be bounded and tested.

After successful `ExitBootServices()`, Boot Services are unavailable. The kernel cannot call firmware file, console, pool-allocation or protocol services as if nothing changed. The handoff contract must explicitly transfer all required memory descriptors and boot metadata.

## 6. Installation and integrity policy

Initial disk format proposal:

- GPT partition table.
- FAT32 EFI System Partition.
- BA-owned directory under `EFI/BA/`.
- Separate Setup and Bootstrap artifacts.
- Versioned kernel image and configuration.
- Manifest containing schema version, component version, path, size and SHA-256 digest.

Integrity rules:

1. Never format a disk without explicit selection and confirmation.
2. Never modify the host's physical disk during automated tests.
3. Install to disposable virtual disks first.
4. Write a candidate version to a new directory.
5. Verify every written file and manifest before changing the boot selection.
6. Preserve the last known-good version until the new version boots successfully.
7. Hashes detect corruption but do not authenticate a publisher. Image signatures and trust-key lifecycle are a later security gate.
8. Recovery must fail safely if no trusted recovery source exists; it must not fabricate or silently substitute boot files.

## 7. Security and execution constraints

- Initial Setup is read-only except for explicitly scoped virtual-disk installation work introduced in a later milestone.
- No firmware variable writes until the boot-entry design and rollback behavior are tested.
- No Secure Boot bypass. Secure Boot compatibility requires a defined signing and trust model.
- No arbitrary kernel execution from untrusted paths.
- No self-modifying privileged core.
- No direct physical-device write tests.
- QEMU snapshots and disposable images are mandatory for destructive test cases.
- Every installation transition must be recoverable or leave the previous boot path intact.

## 8. Consolidated milestone gates

### Gate A — UEFI executable foundation
- [x] Isolated package and toolchain boundary specified.
- [x] Minimal `no_std` EFI entry point authored.
- [x] CI cross-compilation passes.
- [x] PE/COFF EFI application artifact verified.
- [x] QEMU + OVMF launches BA Setup and captures the application debugcon marker.

### Gate B — Setup and discovery
- [x] CPUID snapshot for the current logical processor: vendor, maximum basic/extended leaves, family/model/stepping, selected hardware flags and reported physical-address width (H0.2; seven new tests; software/VM validation PASS on code/test HEAD `a9af12ef379d1c08eff2b1dda79a5c93e7b6a932`).
- [ ] Enumerate every logical processor and derive package/core/cache topology; current code reads only the processor executing BA Setup.
- [x] Firmware vendor, firmware revision and UEFI specification revision.
- [x] Memory-map summary with descriptor categories, page counts and conventional-memory bytes.
- [x] Block I/O protocol handle enumeration.
- [x] Block I/O media metadata and checked capacity calculation; CI passed in run `45075527419`.
- [x] Device Path byte inventory, node count and diagnostic fingerprint; CI passed in run `45075527419`.
- [x] Device Path node parsing and current-session parent/partition relationship matching; CI passed in run `45077003561`.
- [x] Presence inventory of ACPI 1.x/2.0+ and SMBIOS legacy/3.x GUIDs in the UEFI Configuration Table; pointer nullness only, without dereferencing or validating payloads (H0.2; software/VM validation PASS on code/test HEAD `a9af12e`).
- [x] H0.3: implement and validate pure, bounded ACPI RSDP/SDT/RSDT/XSDT and SMBIOS 2.x/3.x parsers over supplied slices; this validates parser contracts, not live firmware payloads.
- [x] H0.4: validate minimum ACPI/SMBIOS Configuration Table entry-point intervals against the captured UEFI Memory Map; enforce memory-type allowlists, full coverage in one descriptor, checked physical-address bounds, descriptor limits and fail-closed duplicate GUID handling. This is range evidence only.
- [x] H0.4.1 contract layer: create non-forgeable, page-aligned mapping requests bound to one validated descriptor and a nonzero memory-map revision; define a read-only provider contract and RAII lease with mismatch rejection and drop-based release. Implementation and validation: PR #46 merged to main at `8178803af1c7872b020d1556a83134907e185805`; code/test SHA `2b2d370866a3c57c06135d45f658ef4c137486d7`, 138/138 tests and 6/6 PR workflows PASS; six post-merge workflows also PASS. Mapper backend and physical read remain unimplemented.
- [ ] Map and read physical ACPI/SMBIOS payloads through a separately reviewed mapping/lifetime contract; no physical dereference is implemented by H0.4.
- [x] H0.5: implement bounded MADT/SRAT/SLIT/MCFG parsers over caller-supplied slices; validates structures and emits metadata only (PR #45). No live firmware payload read or PCI configuration access is implied.
- [x] H0.6: enumerate up to 8 EFI PCI Root Bridge I/O instances; parse up to 32 QWORD resource descriptors/root, retain up to 8 non-overlapping bus windows/root, and scan up to 512 functions and 32,768 PCI config DWORD reads/root. Only offsets 0x00, 0x08, 0x0C and 0x18 are read; no configuration writes, BAR sizing, MMIO, port I/O, DMA, interrupt programming or driver binding. PR #47 merged at `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`; code/test SHA `45b62e6f13b2beb7eb89faa4f614f011868a3974`, 160 tests and UEFI/QEMU/OVMF CI PASS.
- [ ] Stable physical-device identity across boots; current handle ordinals and Device Path fingerprints are not persistent identities.
- [x] No disk mutation during discovery.

### Gate C — Installation
- [ ] Disposable GPT/FAT32 disk preparation.
- [ ] Explicit target selection and confirmation.
- [ ] Manifest, versioned layout and SHA-256 verification.
- [ ] Idempotent recognition of existing installation.

### Gate D — Bootstrap and kernel handoff
- [ ] Separate Bootstrap EFI image.
- [ ] Validated configuration and image loader.
- [ ] Explicit boot-information ABI.
- [ ] Memory-map acquisition and bounded retry for `ExitBootServices()`.
- [ ] Minimal kernel receives control and confirms entry.

### Gate E — Boot Manager and recovery
- [ ] Boot selection and fallback.
- [ ] Last-known-good preservation.
- [ ] Corruption detection and recovery from disposable copy.
- [ ] Power-loss and interrupted-installation tests.

### Gate F — End-to-end proof
- [ ] Cold boot from OVMF.
- [ ] Launch Setup.
- [ ] Install to disposable virtual disk.
- [ ] Full VM power-off.
- [ ] Reboot from installed virtual disk.
- [ ] Bootstrap loads test kernel and handoff is observed.
- [ ] Recovery test passes.
- [ ] Repeated runs produce equivalent results.

## 9. Technical references

- Rust UEFI target: https://doc.rust-lang.org/rustc/platform-support/unknown-uefi.html
- Rust UEFI crate: https://docs.rs/uefi/0.41.0/uefi/
- Rust UEFI Book: https://rust-osdev.github.io/uefi-rs/
- UEFI specifications: https://uefi.org/specifications

The Rust UEFI target supports `no_std` cross-compilation and emits PE32+ images. The `uefi` crate supplies safe abstractions over firmware protocols. Its 0.41.0 release declares Rust 1.91 as its MSRV. This is why the BACKBONE package has a separate toolchain boundary from BA Core.

## 10. VERITAS ledger

| Claim | Classification | Basis |
|---|---|---|
| Main currently contains no BACKBONE/UEFI path | VERIFIED | Recursive Git tree of main at `b8a8447625973f931ad587819bc0b0c79abdfdb2` |
| Rust provides `x86_64-unknown-uefi` | CORROBORATED | Official Rust target documentation |
| `uefi` 0.41.0 supports `no_std` entry applications | VERIFIED | Crate documentation and minimal example |
| `uefi` 0.41.0 requires Rust 1.91 | VERIFIED | Crate documentation |
| Cargo dependency graph is frozen | VERIFIED | `ba_backbone/Cargo.lock`, checked with `cargo metadata --locked` in run `45071986709` |
| BA Setup starts through OVMF and emits the expected marker | DEMONSTRATED | [GitHub Actions run `45071986709`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45071986709) |
| Device Inventory implementation compiles, passes contracts and completes its discovery routine under OVMF | DEMONSTRATED IN CI + QEMU | [run `45075527419`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45075527419); QEMU checks the post-discovery debugcon marker, not the numeric console output |
| Current BA Setup boots successfully | DEMONSTRATED | QEMU 10.2.1 + OVMF 2025.11, x86_64 TCG, 256 MiB; run `45071986709` |
| Current BA Setup installs disks | FALSE / NOT IMPLEMENTED | No installation code exists in this scaffold |
| BACKBONE can hand off to a kernel | PROPOSAL | Requires Bootstrap, ABI and runtime tests |

## 11. Next implementation action

Gate A + H0.1–H0.4 are integrated in the fork `main`: PR #43 added UEFI Foundation, Hosted inventory H0.1 and Platform Discovery H0.2; PR #44 added H0.3/H0.4 in merge `db43b999bdbfcfe008428cc8949694cfc10d3010`. H0.3 validates ACPI RSDP/SDT/RSDT/XSDT and SMBIOS 2.x/3.x structures on caller-supplied slices. H0.4 validates minimum entry-point interval coverage against the captured UEFI Memory Map. The exact PR #44 code/test SHA `e24a7523e6251b8d33f21e630e5593b6dd0eeb81` passed 94 tests and all six PR workflows; its final documentation HEAD `888c1a469caa5274d41e29b132889995edc77559` also passed all six workflows. The post-merge push validation on merge SHA `db43b999...` passed all six workflows. H0.4 does not dereference, map or read table payloads. No complete CPU/APIC/NUMA/PCIe topology is claimed. Installer, disk-writing, Bootstrap, kernel handoff and physical Zyphon boot remain outside the implemented scope.


## 12. Device Inventory implementation contract

The current branch adds a read-only inventory pass over handles returned by the UEFI Block I/O protocol locator.

For each handle, the application attempts to inspect:

- Device Path raw byte length and node count.
- FNV-1a 64-bit fingerprint of the current Device Path byte sequence.
- Media ID, removable/present flags, logical-partition flag, read-only flag and write-caching flag. Present/read-only are firmware-reported metadata and are not independently probed by this read-only inventory.
- Logical block size, I/O alignment and inclusive last LBA.
- Capacity only when media is present and geometry passes checked arithmetic.

The inventory distinguishes handles that do not represent logical partitions from handles that do. It does not label non-partition handles as physical disks: firmware can expose virtual and controller-backed block devices through the same protocol. It also does not deduplicate handles or infer a parent disk from a partition handle.

### Non-exclusive protocol access

Device Path and Block I/O are opened with UEFI OpenProtocol GetProtocol attributes. The scoped references are inspected synchronously and dropped immediately. Discovery does not request exclusive ownership, disconnect drivers, invoke Block I/O transfer/reset/flush methods, or perform any disk mutation. The caller's safety assumption is that firmware does not uninstall/reinstall the inspected protocol or mutate its metadata concurrently during this short snapshot. The implementation performs no controller reconfiguration, event registration or asynchronous I/O during that interval. `MediaPresent` and `ReadOnly` are firmware-reported metadata flags with explicit last-operation semantics in UEFI: `MediaPresent` reflects the status as of the most recent `ReadBlocks()` or `WriteBlocks()` call; `ReadOnly` reflects the status as of the most recent `WriteBlocks()` call. This inventory issues neither call, so those fields can be stale and cannot independently confirm current physical media presence or write capability. Media can change independently; the result is therefore a point-in-time firmware view, not an atomic hardware guarantee. See [UEFI Specification 2.10, §13.9 — EFI_BLOCK_IO_MEDIA](https://uefi.org/specs/UEFI/2.10/13_Protocols_Media_Access.html#efi-block-io-protocol).

### Capacity and fingerprint semantics

UEFI LastBlock is inclusive. The number of logical blocks is LastBlock + 1; capacity is that count multiplied by BlockSize. Both operations use checked arithmetic. No media yields NoMedia; zero block size or arithmetic overflow yields InvalidGeometry. Neither condition is converted to a false zero-byte capacity.

FNV-1a is used solely as a compact diagnostic fingerprint. It is not a cryptographic integrity mechanism, device serial, or identity authority. Device path bytes can vary with firmware implementation, topology, controller numbering, ports, and partition paths. Device selection must never rely on the fingerprint alone.

### Validation added in branch

Host-independent contracts now include tests for inclusive-LBA capacity, absent media, invalid geometry and overflow; Block I/O metadata counters; Device Path node bounds/terminators; Hard Drive Media node decoding; exact parent/partition path relation; rejection of different topology, raw-disk partition number zero and multi-instance paths; and no/unique/ambiguous parent resolution. The acceptance run [GitHub Actions `45077003561`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45077003561) and PR run [`45077008628`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45077008628) passed rustfmt, all 17 host tests, Clippy with the default and QEMU feature sets, shell syntax, UEFI release compilation, PE/COFF verification and QEMU + OVMF launch. The QEMU script checks the debugcon marker emitted after `hardware_discovery::run()` returns; it does not create a partitioned test disk or independently assert parent/partition resolution values. The topology relationship is therefore demonstrated by synthetic contracts, while the application smoke is demonstrated under OVMF; live parent matching on a partitioned virtual disk remains pending.


## 13. Next increment — physical-device identity and parent/partition relationships

The current inventory has enough firmware-level metadata for display and diagnostics, but not enough authority to select a destructive installation target. The next increment must establish explicit relationships and a confidence model before any disk writes are introduced.

### 13.1 Parse Device Path nodes instead of hashing only the complete path

UEFI Device Paths describe the location of a physical or logical device. A partition handle's path is based on its parent block device path with an additional Media Device Path node describing the partition. This makes typed node parsing and normalized parent-prefix comparison a viable way to associate many partition handles with a parent handle. It is a topology relationship, not a permanent physical identity: a drive moved to a different controller/port can have a different path.

Reference: [UEFI Specification 2.10, §10.2 — EFI Device Path Protocol](https://uefi.org/specs/UEFI/2.10/10_Protocols_Device_Path_Protocol.html).

### 13.2 Add a separate read-only on-media identity probe

A subsequent, separately scoped module may use Block I/O `ReadBlocks()` to inspect metadata without writing to the device. It must not be silently folded into the existing no-block-I/O inventory operation.

For GPT media, the probe should:

1. Read LBA 1 and validate the `EFI PART` signature, header size, `MyLBA`, `AlternateLBA`, usable-LBA bounds and header CRC32.
2. Obtain the GPT Disk GUID; UEFI defines it as an identifier for the disk and its associated storage.
3. Read the partition-entry array only after bounds and multiplication checks; validate its CRC32 and each used entry's range and non-overlap.
4. Collect each partition's unique GUID and correlate it with the Device Path Hard Drive Media node and firmware logical-partition handles.
5. Inspect the backup GPT at the last LBA when primary metadata is invalid, but never repair or write it during discovery.

UEFI specifies a unique GUID for each partition and defines the GPT Disk GUID as an identifier that can uniquely identify the disk. It also requires validation of the header and partition-array CRCs. Reference: [UEFI Specification 2.10, §5.3 — GPT overview and validation](https://uefi.org/specs/UEFI/2.10/05_GUID_Partition_Table_Format.html).

For legacy MBR, the 32-bit disk signature at byte offset 440 can be recorded as a weaker fallback only; it is not equivalent to a cryptographic or globally guaranteed identity. Cloned disks may duplicate GPT GUIDs or MBR signatures, so collisions and duplicate identities must be detected and must result in ambiguity, not automatic selection.

### 13.3 Read-only probe safety and tests

- Keep the first inventory pass free of block reads and writes.
- Make any on-media probe opt-in within the next discovery increment, use bounded reads and firmware-reported `MediaId`, and handle `MEDIA_CHANGED`, `NO_MEDIA`, device errors and timeouts.
- Respect `IoAlign`: UEFI defines values 0 and 1 as no special buffer alignment requirement; otherwise it must be a power of two and the transfer buffer must satisfy it.
- Never call `WriteBlocks()`, `Reset()`, or `FlushBlocks()` during identification.
- Verify parser behavior with host fixtures for valid GPT, invalid signature, bad header CRC, bad entry-array CRC, integer overflow, out-of-range entries, overlaps, truncated arrays, backup GPT recovery metadata, legacy MBR and duplicate GUIDs.
- Exercise the read-only path only on disposable QEMU images initially; do not use a host physical disk as a test target.

### 13.4 Installation target policy

A candidate target must be represented by a structured record containing its current Device Path/topology route, Block I/O geometry, parent-child relationships, media identity evidence and confidence classification. No Device Path fingerprint, handle ordering, capacity value, label or single GUID alone may authorize a destructive write.

When identity evidence is absent, duplicated or contradictory, the system must fail closed and request explicit human disambiguation. Installation remains blocked until target-selection, confirmation, revalidation immediately before writing, and rollback are implemented and tested.


## 14. Device Path parsing and current-session topology implementation

The branch now includes an allocation-free parser for the binary UEFI Device Path format. It validates node headers and lengths, rejects truncated/oversized nodes, checks end-node subtypes and sizes, requires a final End Entire node with no trailing bytes, and extracts the Hard Drive Media node fields. Unknown nodes are skipped by their declared lengths rather than interpreted as known node types.

For a Block I/O handle reported as a logical partition, Hardware Discovery scans the current Block I/O set for non-partition handles. A candidate is accepted only when its complete parent path (excluding its End Entire node) matches the prefix of the partition path and is followed by exactly one 42-byte Hard Drive Media node and a final End Entire node. Multiple instances are not accepted by this first implementation. No candidate is persisted by enumeration ordinal.

The resolver returns:
- Unique parent: exactly one matching current handle;
- NotFound: no exact path candidate;
- Ambiguous: more than one candidate;
- Unavailable: missing/invalid/unsupported path or media metadata.

This is a firmware-topology relationship, not a permanent hardware identity. The Device Path can change after moving the device, changing controller topology, firmware changes or enumeration differences. No destructive installation decision may rely solely on this match or the FNV-1a fingerprint.

### Validation and evidence

The host test suite now contains 17 tests, including 9 Device Path parser/topology tests. Both [push CI run `45077003561`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45077003561) and [PR CI run `45077008628`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45077008628) passed the complete pipeline: lockfile validation, rustfmt, tests, both Clippy configurations, shell syntax, EFI release build, PE/COFF verification, QEMU diagnostic build and OVMF application smoke.

The smoke environment still does not attach a partitioned storage device and assert the runtime parent relationship. That remains a required integration test before this topology resolver is treated as demonstrated against live firmware device topology.

### Current status

The pure GPT parser, opt-in read-only UEFI probe, primary/backup consistency checks and partitioned QEMU integration have now been implemented and validated. The default inventory path remains free of block reads. GPT identification never repairs or writes either copy.


## 15. Pure primary and backup GPT validation core

The branch contains `ba_backbone/src/gpt.rs`, a pure, allocation-free parser for caller-supplied GPT blocks. It performs no media I/O and never repairs or modifies partition metadata.

The validator supports GPT revision 1.0 and applies explicit resource ceilings for this initial firmware foundation: no more than 256 partition-entry slots and no more than 1 MiB for the entry array. The array must meet the UEFI minimum reserved size of 16 KiB. These are conservative implementation limits, not limits imposed by the GPT format.

Validation includes:

- `EFI PART` signature, revision, header size and reserved/padding fields.
- Primary header at LBA 1 and backup header at LastLBA, with reciprocal alternate-LBA references.
- Nonzero Disk GUID, valid usable-LBA interval and bounded primary/backup array placement.
- Checked multiplication, block rounding and entry-array bounds.
- Header CRC32 with HeaderCRC32 treated as zero.
- Entry-array CRC32 over exactly NumberOfPartitionEntries × SizeOfPartitionEntry bytes.
- Unused-entry zeroing, unique partition GUIDs, valid inclusive ranges, usable-range containment, reserved extension bytes and non-overlapping used partitions.
- Primary/backup header-field consistency and exact entry-array equality.
- Allocation-free lookup by UniquePartitionGUID and iteration over validated entries.

## 16. Opt-in read-only UEFI GPT identity probe

`ba_backbone/src/storage_identity.rs` is compiled only for UEFI builds with the `gpt-probe` feature. The standard build remains free of Block I/O reads.

The probe opens a non-partition Block I/O handle with scoped, non-exclusive `GetProtocol` and performs a bounded synchronous read sequence:

1. Read the primary header at LBA 1.
2. Validate its CRC and geometry, then derive a bounded entry-array read request.
3. Read and validate the primary entry array.
4. Read the backup header at LastLBA.
5. Validate its reciprocal location and derive the backup entry-array read request.
6. Read the backup array and compare it with the validated primary copy.
7. Correlate the child partition's Device Path GUID with the primary table's UniquePartitionGUID.

Buffers are allocated from UEFI pages and therefore page-aligned. The first implementation accepts 512–4096-byte power-of-two logical sectors and `IoAlign` values no greater than 4096; unsupported geometry is refused before I/O. All read sizes are bounded by the parser's resource ceilings. The probe calls `ReadBlocks()` only; it does not call `WriteBlocks()`, reset or flush, and never repairs either GPT copy.

The probe is invoked only after the current-session parent/partition Device Path relationship resolves to exactly one parent Block I/O handle. Missing or ambiguous topology does not authorize a probe. The GUID comparison is evidence linking that partition Device Path to an entry in the parent GPT; it is not a permanent identity guarantee across boots or hardware topology changes.

### QEMU/OVMF integration evidence

The smoke script creates a disposable 64 MiB GPT image with a known Disk GUID, one EFI System Partition entry, matching primary and backup entry arrays, and valid CRC32 values. It attaches this image as a separate virtual disk. The test requires both markers:

- BA Setup execution marker.
- GPT marker emitted only after the primary and backup copies validate, the expected test Disk GUID matches and the partition Device Path GUID resolves to the GPT UniquePartitionGUID.

The full workflow passed in both [push run `45079491572`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45079491572) and [PR run `45079497479`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45079497479). Both runs passed lockfile validation, rustfmt, all 32 host tests, Clippy for default and `qemu-smoke,gpt-probe`, smoke-script syntax, default EFI release build, PE/COFF verification, diagnostic EFI build and OVMF launch.

This is DEMONSTRATED for the tested virtual disk and OVMF configuration. It is not physical-hardware validation, not cross-boot identity validation, and not an installer test.

### Remaining limitations and next work

- Duplicate Disk GUID detection across all currently visible drives and cloned-media collision handling remain pending.
- Protective MBR validation and a policy for hybrid MBR/GPT media remain pending.
- Device Path topology and GPT GUID correlation are not, by themselves, authorization to write a disk.
- The installer still needs a fail-closed target-selection model, explicit human confirmation, revalidation immediately before writing, transaction/rollback design and file-manifest verification.
- No GPT/FAT32 writes, installation, BA Bootstrap, kernel loading, boot-information ABI, memory-map handoff, `ExitBootServices()`, Boot Manager, recovery, fixed-disk cold boot or physical-hardware validation has been implemented.


## 17. Multi-device identity assessment and UEFI runtime integration

The branch contains `ba_backbone/src/device_identity.rs`, an allocation-free policy assessor for a bounded inventory of Block I/O parent devices and partition observations. It is now called by the UEFI Hardware Discovery path under the opt-in `gpt-probe` feature.

### Input evidence

- Disk candidate: current-session handle ordinal plus GPT state (`NotProbed`, `Rejected` or `Validated { disk_guid }`). A validated state is produced only after primary and backup GPT copies validate and agree.
- Partition candidate: unique parent ordinal or unresolved parent, raw UniquePartitionGUID from the partition Device Path when a GUID signature is present, and result of correlation against the validated parent GPT (`Matched`, `Mismatched`, `NotChecked`).
- Device Path FNV fingerprint may be retained for diagnostics but is never used for identity comparison or deduplication.

### Multi-pass runtime sequence

1. **Complete inventory pass:** enumerate every Block I/O handle, collect media metadata and classify non-partition parent candidates versus logical-partition handles. Resolve each partition's parent only through the exact current-session Device Path prefix rule. Record failed, missing and unresolved observations rather than silently dropping them.
2. **Bounded GPT pass:** for each eligible parent candidate, collect all associated partition GUIDs and call `probe_primary_gpt_many` once. It reads and validates the primary header/array and backup header/array, then correlates all supplied GUIDs against the same validated table. Correlation results are staged and copied to the caller only after both GPT copies pass.
3. **Global assessment pass:** after all parent probes complete, run the identity assessor for each disk against the complete disk/partition arrays. Stage every result in a bounded buffer before printing any classification. If inventory collection or assessment is incomplete, suppress the entire classification output instead of reporting a partial list.

The fixed capacities are 64 parent disk candidates and 256 partition observations. Capacity overflow or a metadata failure marks the inventory incomplete. A parent whose GPT probe is rejected remains an unvalidated sibling candidate and therefore prevents other disks from receiving positive uniqueness claims, except where a positive duplicate/conflict result is already established by independently validated evidence.

### Assessment outcomes

- Duplicate Disk GUID: two or more currently visible parent candidates validated to the same Disk GUID; affected candidates are ambiguous.
- Duplicate Partition GUID: one partition GUID occurs more than once across the supplied partition observations, including across different parents.
- Conflicting partition evidence: a partition Device Path GUID does not exist in its validated parent GPT.
- Insufficient evidence: one or more sibling disks were not GPT-validated, a partition GUID was not checked, or a partition parent could not be uniquely resolved.
- Invalid evidence: zero GUID values or impossible combinations such as a matched correlation with no partition GUID.
- Unique in current inventory: unique among the fully supplied and sufficiently validated current-session inventory.
- Corroborated in current inventory: Disk GUID unique, all relevant sibling disk GPTs validated, and every attached partition GUID matched.

Duplicate handle ordinals, oversized inventories and missing target candidates return explicit errors. The assessor uses exact raw EFI_GUID byte values and ignores Device Path fingerprints.

### QEMU/OVMF clone and collision fixture

The smoke script creates three disposable 64 MiB GPT disks:

- Disk A and Disk B have the same Disk GUID and the same Partition GUID (cloned identity).
- Disk C has a different Disk GUID but reuses the same Partition GUID.
- All three images contain valid primary and backup GPT headers, matching entry arrays, CRC32 and protective MBR.

The QEMU run attaches all three virtual disks alongside the BA Setup ESP. It requires the following success conditions:

1. BA Setup starts under OVMF.
2. Primary and backup GPT validate and a partition Device Path GUID matches its parent table.
3. The identity assessor emits the duplicate-Disk-GUID marker for the two cloned parent disks.
4. The assessor emits the duplicate-Partition-GUID marker for the distinct parent whose partition GUID collides with the other two.

The full push workflow [`45081849615`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45081849615) and PR workflow [`45081854727`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45081854727) both passed. Both include lockfile validation, rustfmt, all 45 host tests, Clippy for default and `qemu-smoke,gpt-probe`, script syntax, default EFI build, PE/COFF check, diagnostic build and OVMF execution with the three-disk fixture.

This is DEMONSTRATED for the disposable three-disk virtual topology and tested OVMF environment. It is not physical-hardware validation, does not establish persistent identity across boots, and does not make Disk GUIDs immutable or uncloneable.

### Security boundary and next work

These states express evidence quality only. They do not authorize formatting, partitioning or writes. The current inventory is bounded and scoped to one firmware session; device paths can change, and cloned devices can reproduce GPT GUIDs. H0.2 reads only CPUID leaves and UEFI Configuration Table GUID/nullness; no table pointer payload is dereferenced. The default build remains free of Block I/O reads; the optional GPT probe remains read-only.

Protective MBR/hybrid-media policy, physical-hardware validation, cross-boot identity, target-selection UI, explicit confirmation, pre-write revalidation, installer writes, manifest verification and rollback remain pending. BA Bootstrap, kernel loading, boot-information ABI, memory-map handoff, `ExitBootServices()`, Boot Manager and recovery remain unimplemented.


## 18. Protective MBR gate before GPT identity

The opt-in UEFI probe now reads LBA 0 before attempting any GPT header or array read. The pure validator `validate_protective_mbr` checks the 512-byte MBR structure inside the full logical block and requires:

- MBR signature bytes `55 AA` at offsets 510–511.
- Zeroed UEFI-defined unused MBR disk-signature/reserved bytes at offsets 440–445.
- Zeroed remainder of a logical block larger than 512 bytes.
- Exactly one `0xEE` GPT Protective partition record.
- Protective record starts at LBA 1, has the specified starting CHS value and covers `min(LastLBA, 0xFFFFFFFF)` sectors.
- The remaining three MBR partition records are zero; any additional legacy record causes the image to be classified as hybrid and rejected.

The BootIndicator byte is deliberately not used as an identity test because the UEFI specification says UEFI implementations must ignore it. The EndingCHS field is not used as identity evidence because translating LastLBA to CHS requires geometry that this UEFI Block I/O interface does not provide. The current validator therefore checks the structural fields that can be validated without inventing geometry.

A missing Protective MBR, malformed protective entry, duplicate protective record, nonzero reserved fields, nonzero 4-KiB logical-block tail or hybrid MBR/GPT arrangement returns an explicit error. The identity probe stops before reading the GPT in those cases. It never attempts to repair either map.

The implementation follows the UEFI GPT layout requirements for the Protective MBR and the primary/backup GPT structures: [UEFI Specification 2.10, GPT Protective MBR](https://uefi.org/specs/UEFI/2.10/05_GUID_Partition_Table_Format.html#protective-mbr) and [UEFI Specification 2.11, GPT disk layout](https://uefi.org/specs/UEFI/2.11/05_GUID_Partition_Table_Format.html).

### Protective MBR tests and current validation

Eleven new host tests cover valid 512-byte and 4096-byte PMBRs, the UEFI BootIndicator ignore rule, PMBR size saturation beyond the 32-bit LBA limit, missing signature, missing protective entry, hybrid entries, duplicate protective entries, invalid start/size, nonzero reserved/tail bytes and wrong block geometry. The package now has 56 host tests total.

Both [push run `45082731585`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45082731585) and [PR run `45082736531`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45082736531) passed all 56 tests, both Clippy configurations, default EFI build, PE/COFF verification, diagnostic build and the three-disk QEMU/OVMF scenario with PMBR validation enabled.

### Remaining media-layout policy

The current policy rejects hybrid MBR/GPT. It does not attempt to reconcile legacy MBR partitions with GPT entries. Support for hybrid layouts, protective-MBR variations observed on additional real hardware and physical-device interoperability remains deliberately out of scope until separately specified and tested.

## 17. H0.3 / H0.4 — evidência integrada e limites (PR #44 merged)

PR #44 code/test HEAD: `e24a7523e6251b8d33f21e630e5593b6dd0eeb81`; PR/documentation HEAD: `888c1a469caa5274d41e29b132889995edc77559`; merge: `db43b999bdbfcfe008428cc8949694cfc10d3010`.

- H0.3 parser fixtures validate bounded byte-slice parsing and checksum/structure rules, including pre-2.2 SMBIOS (2.0/2.1) and Type 127 behavior from 2.2 onward.
- H0.4 validates only the minimum entry-point prefix for each unique standard Configuration Table GUID. It uses the same captured UEFI Memory Map snapshot for all candidate checks and rejects duplicate GUIDs without selecting an arbitrary pointer.
- Physical interval arithmetic uses a 128-bit exclusive endpoint so the valid boundary at 2^64 is representable. Address ranges must be wholly contained in one permitted descriptor; adjacent descriptors are not joined.
- ACPI permits only EfiACPIReclaimMemory / EfiACPIMemoryNVS; SMBIOS permits EfiBootServicesData, EfiRuntimeServicesData, EfiACPIReclaimMemory and EfiACPIMemoryNVS.
- No mapping, physical dereference, payload read, checksum of live firmware tables, installer, Bootstrap, ExitBootServices(), or physical Zyphon validation is claimed.

Exact-head PR workflows: UEFI 47720775365, BA Core 47720775351, K.BA Runtime 47720775550, Bridge 47720775472, RAPL 47720775418 and License 47720775537: all six completed successfully. UEFI workflow reports 94/94 host-independent tests and a successful QEMU/OVMF boot. This is software/VM evidence, not an independent review or physical-host proof.


**Atualização pós-merge (2026-12-07):** PR #44 está integrada à `main` no commit `db43b999bdbfcfe008428cc8949694cfc10d3010`. Os seis workflows passaram no code/test SHA, foram repetidos no HEAD documental e passaram novamente no push pós-merge. A revisão independente foi dispensada por autorização explícita do mantenedor; nenhum parecer independente é alegado. O estado de H0.3/H0.4 passa a ser INTEGRATED / SOFTWARE-VALIDATED, com os limites desta seção preservados: não há mapping, dereference, leitura real de payloads, topologia completa, installer, Bootstrap ou validação física no Zyphon.


## Atualização de maturidade pós-PR #47 — H0.6 integrado (2026-12-07)

PR #45 integrou H0.5 à `main` no commit `b0b76d1debc626bea00e65b0ca85bf81cca3b9e4`: MADT, SRAT, SLIT e MCFG agora possuem parsers bounded sobre buffers fornecidos. A validação da PR passou 6/6 workflows e 123 testes UEFI no HEAD `0f531e4106beba1da701a5c7b9345b8228c2f689`; o resultado não prova leitura de firmware físico.

A PR #46 integrou a camada de contrato H0.4.1 em `ba_backbone/src/physical_memory.rs` no squash `8178803af1c7872b020d1556a83134907e185805`: request de janela page-aligned, revisão do snapshot, provider de mapping somente leitura, validação de endereço/tamanho/revisão e lease RAII. O code/test SHA `2b2d370866a3c57c06135d45f658ef4c137486d7` passou 138/138 testes UEFI, rustfmt, Clippy default/QEMU, build PE/COFF e QEMU/OVMF; os seis workflows de PR e os seis workflows pós-merge passaram. Não há implementação de page tables, mapper UEFI/kernel, dereferência física ou leitura de payload ACPI/SMBIOS. O backend concreto deverá respeitar ownership do mapa e o handoff definido pelo Bootstrap.


## H0.6 — PCI Configuration Discovery read-only (PR #47)

A PR [#47](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/47) foi integrada à `main` pelo squash `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`. O code/test SHA `45b62e6f13b2beb7eb89faa4f614f011868a3974` passou 160/160 testes host-independent, rustfmt, Clippy para UEFI padrão e `qemu-smoke,gpt-probe`, build release UEFI, verificação PE/COFF e QEMU/OVMF.

O smoke OVMF agora exige o marcador debugcon `BA_BACKBONE_PCI_ROOT_BRIDGE_OK`, emitido após ao menos uma leitura de configuração PCI bem-sucedida através de `EFI_PCI_ROOT_BRIDGE_IO_PROTOCOL`. Assim, o smoke exercita o caminho H0.6 em firmware virtual, além do boot/GPT. Isto não é validação física no Zyphon. Os workflows pós-merge [UEFI](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743791744) e [License Policy](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743791702) passaram no squash `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`.

Limites: até 8 root bridges, 32 resource descriptors e 8 bus windows por root; até 512 funções e 32.768 config DWORD reads por root. São lidos somente offsets `0x00`, `0x08`, `0x0C` e `0x18`. Não há config writes, BAR sizing, MMIO, port I/O, DMA, interrupt setup, resource allocation ou driver binding. BDF identifica a topologia observada no snapshot atual, não uma identidade física persistente. A deduplicação global entre root bridges/segmentos, BAR/resource topology completa, capabilities estendidas e driver compatibility continuam pendentes.
