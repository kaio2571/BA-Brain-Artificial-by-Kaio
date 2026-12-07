> **Integração no fork (2026-12-07):** PR #43 integrou UEFI Foundation, Hosted inventory H0.1 e Platform Discovery H0.2 no squash `e55407fd2b1ef33acc8aa05285784c9a783667d3`. A PR [#44](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/44) integrou H0.3 (parsers puros ACPI/SMBIOS) e H0.4 (validação de cobertura dos intervalos de firmware no UEFI Memory Map) à `main` no squash `db43b999bdbfcfe008428cc8949694cfc10d3010`. Code/test SHA `e24a7523e6251b8d33f21e630e5593b6dd0eeb81`: seis workflows PASS, 94 testes UEFI e QEMU/OVMF; HEAD documental `888c1a469caa5274d41e29b132889995edc77559`: seis workflows PASS. A revisão independente foi dispensada por autorização explícita do mantenedor; não houve parecer independente. H0.3/H0.4 não mapeiam nem leem payloads físicos.

# BA BACKBONE — UEFI Foundation

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Status:** UEFI application, Device Inventory, bounded Device Path topology resolver, opt-in read-only primary/backup GPT identity probe, CPUID H0.2 and ACPI/SMBIOS GUID-presence summary are integrated in `main` via PR #43 and passed CI/QEMU + OVMF on the exact PR HEAD. This is not yet an installer, full firmware-table reader or complete boot chain.  
**Target:** x86_64 UEFI; QEMU 10.2.1 + OVMF 2025.11 smoke-tested in GitHub Actions.  
**Rust:** 1.91.0 baseline; UEFI crate 0.41.0.

This directory is an isolated Rust package. It deliberately does not join the existing `ba_core` crate or impose a repository-root Cargo workspace. The BA Core keeps its Rust 1.75 MSRV and its own CI contract.

## Current executable

- `src/bin/ba_setup.rs`: minimal `no_std` UEFI application entry point.
- `src/hardware_discovery.rs`: UEFI firmware, memory-map, Device Path and Block I/O discovery; the optional GPT probe and multi-device identity assessment are feature-gated.
- `src/lib.rs`: host-testable memory aggregation, capacity validation, Device Path parser/topology contracts and inventory summary.
- `src/platform_discovery.rs`: CPUID snapshot of the current logical processor and UEFI Configuration Table GUID inventory; not complete CPU topology.
- `src/firmware_tables.rs`: pure `no_std` parsers integrated in `main` for ACPI RSDP/SDT/RSDT/XSDT and SMBIOS 2.x/3.x entry points/structure streams, including SMBIOS pre-2.2 compatibility (2.0/2.1), Type 127 variable length and bounded trailing-buffer reporting.
- `src/firmware_memory.rs`: no-dereference range contract integrated in `main` against UEFI memory-map descriptors; checked `u128` exclusive-end arithmetic, ACPI/SMBIOS memory-type allowlists, complete single-descriptor coverage, 1,024-descriptor cap and fail-closed duplicate GUID handling. It does not map or read physical memory.
- `src/gpt.rs`: pure, allocation-free Protective MBR and primary/backup GPT validation with CRC32, bounded entry counts/size, GUID uniqueness, usable-LBA checks, overlap detection and primary/backup consistency.
- Output: `ba_setup.efi` for `x86_64-unknown-uefi`.
- Current behavior: prints build identity, firmware vendor/revisions, categorized UEFI memory-map information, one diagnostic record per Block I/O handle, Device Path length/node count/fingerprint and Block I/O media metadata. With `gpt-probe`, an unambiguous partition-parent match may trigger bounded primary/backup GPT reads.
- Block I/O capacity is calculated as `(LastBlock + 1) * BlockSize`, using checked arithmetic. An absent medium or invalid/overflowing geometry is not reported as a zero-byte disk.
- Safety boundary: the default build performs no Block I/O reads or writes. The opt-in `gpt-probe` feature uses `ReadBlocks()` only, with page-aligned bounded buffers, to validate LBA 0 Protective MBR followed by primary and backup GPT metadata. Hybrid MBR/GPT layouts are rejected. No `WriteBlocks()`, reset, flush, partitioning, formatting, file writes, boot-variable changes, controller connection/disconnection, or `ExitBootServices()`.
- Protocol metadata is opened with non-exclusive `GetProtocol`, not exclusive access. Each scoped protocol reference is inspected synchronously and dropped immediately. The unsafe API contract still requires that no conflicting concurrent mutation or protocol uninstall/reinstall occurs during that short reference lifetime.
- QEMU-only feature `qemu-smoke` emits a debugcon marker. The combined `qemu-smoke,gpt-probe` CI build also emits a second marker only after the disposable disk's primary/backup GPT copies validate and the partition Device Path GUID matches the GPT UniquePartitionGUID. Both features are disabled in the default build.

## Build

From the repository root:

```sh
rustup toolchain install 1.91.0 --component rustfmt --component clippy
rustup target add x86_64-unknown-uefi --toolchain 1.91.0
cargo +1.91.0 fmt --manifest-path ba_backbone/Cargo.toml -- --check
cargo +1.91.0 test --locked --manifest-path ba_backbone/Cargo.toml --lib
cargo +1.91.0 clippy --locked --manifest-path ba_backbone/Cargo.toml --target x86_64-unknown-uefi -- -D warnings
cargo +1.91.0 build --locked --manifest-path ba_backbone/Cargo.toml --release --target x86_64-unknown-uefi
```

The expected executable is:

```
ba_backbone/target/x86_64-unknown-uefi/release/ba_setup.efi
```

CI validates formatting, host-independent unit tests, Clippy for default and QEMU-diagnostic configurations, compilation, PE/COFF output, shell syntax and a QEMU + OVMF boot smoke test. The smoke test uses a test-only feature that writes a marker to QEMU debugcon; raw port I/O is not compiled into the default firmware build.

The Device Inventory, Device Path topology and read-only primary/backup GPT probe passed [GitHub Actions push run `45079491572`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45079491572) and [PR run `45079497479`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45079497479): rustfmt, all 32 host tests, Clippy for default and `qemu-smoke,gpt-probe`, shell syntax, default EFI release build, PE/COFF verification, diagnostic EFI build and QEMU + OVMF smoke. The script creates and attaches a disposable 64 MiB GPT disk, then requires a debugcon marker emitted only after primary and backup GPT validation plus partition-GUID correlation succeeds. This demonstrates the read-only probe on that virtual fixture; it does not prove installation to a fixed disk, identity across boots or transfer to a kernel.

## Dependency reproducibility

The direct `uefi` dependency is pinned to `=0.41.0`, and `ba_backbone/Cargo.lock` freezes all resolved transitive crates with checksums. CI validates the lock with `cargo metadata --locked` and runs tests, Clippy and builds with `--locked`. The workflow pins QEMU `1:10.2.1+ds-1ubuntu3.3` and OVMF `2025.11-3ubuntu7.3`; their Ubuntu archive dependencies are still resolved by the runner's package manager.

## Discovery boundaries

- Conventional UEFI pages are not presented as total installed RAM; MMIO and reserved ranges are counted separately.
- Block I/O enumeration reports firmware protocol handles, not unique physical drives. A handle may represent a non-partition logical block device or a logical partition.
- The inventory reports `MediaId`, removable/present/partition/read-only/write-caching flags, logical block size, I/O alignment, inclusive last LBA and a checked capacity calculation. `MediaPresent` and `ReadOnly` are explicitly firmware-reported metadata flags; without a media operation, they are not proof of current physical media health or a successful future write.
- A handle's Device Path is validated and summarized by byte length, node count, Hard Drive Media node fields and a 64-bit FNV-1a diagnostic fingerprint. The parser rejects truncated/invalid nodes and malformed terminators. The fingerprint is neither cryptographic nor a hardware serial number, and is not guaranteed to remain stable if firmware topology or controller enumeration changes.
- For logical-partition handles, the current firmware session is scanned for exactly one non-partition Block I/O handle whose Device Path is the exact parent prefix followed by the partition's Hard Drive Media node. Missing candidates remain unresolved; multiple matches are explicitly ambiguous. Reported handle ordinals are transient and are never persisted.
- Missing Device Path interfaces or Block I/O metadata are reported per handle; a single incomplete handle does not abort the inventory.
- The default inventory calls no Block I/O read/write/reset/flush method. The opt-in GPT probe calls `ReadBlocks()` for the primary header, primary entry array, backup header and backup entry array; it never writes or repairs GPT. `MediaPresent` and `ReadOnly` remain firmware-reported snapshots, not proof of physical-media health or future write behavior.
- Parent/partition topology matching is a current-session relationship, not persistent physical-device identity. Device Paths can change after controller/port changes, firmware changes or device relocation.
- `gpt.rs` validates Protective MBR structure and primary/backup GPT revision 1.0 headers and arrays, including header/array CRC32, geometry, usable-LBA bounds, GUID uniqueness, partition non-overlap and primary/backup consistency. The opt-in probe reads LBA 0 first and rejects non-protective or hybrid layouts before reading GPT. It is bounded to at most 256 entries, a 1 MiB array and 512–4096-byte power-of-two logical sectors; `IoAlign` values above 4096 or unsupported geometry are refused.
- `device_identity.rs` is invoked by the UEFI Hardware Discovery multi-pass pipeline. Pass 1 inventories all Block I/O parent and partition handles; pass 2 reads each eligible parent GPT once and correlates every associated partition GUID; classification is staged and printed only after all candidates have been evaluated. Incomplete metadata or capacity overflow withholds the entire assessment output.
- Duplicate Disk GUIDs, duplicate Partition GUIDs, mismatched path-to-GPT GUIDs, unvalidated sibling disks and unresolved partition parents are classified fail-closed. The policy uses exact raw GUID bytes, ignores Device Path fingerprints, and caps the inventory at 64 disk candidates and 256 partition observations. It reports evidence only; it does not authorize writes.
- The QEMU smoke test now attaches three disposable GPT disks: two share a Disk GUID, and a third has a distinct Disk GUID but reuses the same Partition GUID. The test requires markers for valid GPT correlation, duplicate Disk GUID detection and duplicate Partition GUID detection. This proves the policy on the tested OVMF virtual topology, not on physical disks or across boots.

## Design boundaries

- BA Setup and BA Bootstrap remain separate EFI applications.
- UEFI Boot Services are used only while firmware services are active.
- The future Bootstrap owns the memory-map handoff and `ExitBootServices()` protocol.
- The future kernel must not assume UEFI Boot Services remain available after that transition.
- The BA Core is not linked into this EFI binary.
- No privileged hardware mutation is performed by this initial executable.
