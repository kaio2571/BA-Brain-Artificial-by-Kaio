// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(feature = "gpt-probe")]
use crate::device_identity::{
    assess_disk_identity, DiskIdentityCandidate, GptIdentityEvidence, IdentityAssessmentStatus,
    PartitionGptCorrelation, PartitionIdentityCandidate, PartitionParentEvidence,
    MAX_DISK_CANDIDATES, MAX_PARTITION_CANDIDATES,
};
use crate::firmware_memory::{validate_firmware_memory_range, FirmwareMemoryRegion};
use crate::pci_discovery::{
    parse_pci_root_bridge_resources, scan_pci_root_bridge, PciBusWindows, PciConfigAccess,
    PciDiscoveryPolicy, PciInventorySnapshot, PciResourceListError, MAX_PCI_ROOT_BRIDGES,
    MAX_ROOT_RESOURCE_DESCRIPTORS,
};
#[cfg(target_arch = "x86_64")]
use crate::platform_discovery::{discover_current_processor, X86ProcessorInventory};
use crate::platform_discovery::{
    summarize_firmware_config_table_ranges, summarize_firmware_config_tables,
};
use crate::{
    parse_device_path, BlockDeviceMetadata, BlockInventorySummary, DevicePathParentResolution,
    DevicePathParentResolver, MediaCapacity, MemoryMapSummary,
};
use core::ffi::c_void;
use core::ptr;
use uefi::boot::{self, OpenProtocolAttributes, OpenProtocolParams, SearchType};
use uefi::mem::memory_map::{MemoryMap, MemoryType};
use uefi::proto::device_path::DevicePath;
use uefi::proto::media::block::BlockIO;
use uefi::proto::pci::PciIoAddress;
use uefi::proto::unsafe_protocol;
use uefi::StatusExt;
use uefi::{Handle, Status};
use uefi_raw::protocol::pci::root_bridge::{PciRootBridgeIoProtocol, PciRootBridgeIoProtocolWidth};

const MAX_ROOT_RESOURCE_BYTES: usize = MAX_ROOT_RESOURCE_DESCRIPTORS * (3 + 0x2B) + 2;

/// Local typed view of EFI_PCI_ROOT_BRIDGE_IO_PROTOCOL.
///
/// The upstream PciRootBridgeIo::enumerate helper currently trusts the
/// firmware resource list's End Tag while measuring its size. This adapter
/// copies at most MAX_ROOT_RESOURCE_DESCRIPTORS QWORD descriptors plus the
/// End Tag, validates every descriptor length, and then uses only the PCI
/// configuration read function.
#[repr(transparent)]
#[unsafe_protocol("2f707ebb-4a1a-11d4-9a38-0090273fc14d")]
struct RawPciRootBridgeIo(PciRootBridgeIoProtocol);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RootBridgeConfigError {
    FirmwareStatus(Status),
    NullResourceList,
    ResourceList(PciResourceListError),
    DescriptorLimitExceeded,
}

impl RawPciRootBridgeIo {
    fn segment_number(&self) -> u32 {
        self.0.segment_number
    }

    fn read_bus_windows(&self) -> Result<PciBusWindows, RootBridgeConfigError> {
        const QWORD_TAG: u8 = 0x8A;
        const END_TAG: u8 = 0x79;
        const QWORD_PAYLOAD_LENGTH: usize = 0x2B;
        const QWORD_TOTAL_LENGTH: usize = 3 + QWORD_PAYLOAD_LENGTH;

        let mut resources: *const c_void = ptr::null();
        // SAFETY: The protocol interface is owned by the scoped GetProtocol
        // reference. The firmware contract returns a resource-descriptor list
        // ending in an End Tag; we do not retain its pointer after this call.
        let status = unsafe { (self.0.configuration)(&self.0, &mut resources) };
        status
            .to_result()
            .map_err(|error| RootBridgeConfigError::FirmwareStatus(error.status()))?;

        if resources.is_null() {
            return Err(RootBridgeConfigError::NullResourceList);
        }

        let base = resources.cast::<u8>();
        let mut copied = [0_u8; MAX_ROOT_RESOURCE_BYTES];
        let mut offset = 0_usize;
        let mut descriptor_count = 0_usize;

        loop {
            if offset >= copied.len() {
                return Err(RootBridgeConfigError::DescriptorLimitExceeded);
            }

            // SAFETY: EFI_PCI_ROOT_BRIDGE_IO_PROTOCOL.Configuration returns
            // a firmware-owned resource list terminated by End Tag. Reads are
            // byte-aligned and capped by a fixed buffer and descriptor count.
            let tag = unsafe { ptr::read(base.add(offset)) };

            if tag == END_TAG {
                let end = offset
                    .checked_add(2)
                    .ok_or(RootBridgeConfigError::DescriptorLimitExceeded)?;
                if end > copied.len() {
                    return Err(RootBridgeConfigError::DescriptorLimitExceeded);
                }
                copied[offset] = tag;
                // SAFETY: The End Tag is a two-byte ACPI resource descriptor.
                copied[offset + 1] = unsafe { ptr::read(base.add(offset + 1)) };
                offset = end;
                break;
            }

            if tag != QWORD_TAG {
                return Err(RootBridgeConfigError::ResourceList(
                    PciResourceListError::UnknownDescriptorTag,
                ));
            }

            let header_end = offset
                .checked_add(3)
                .ok_or(RootBridgeConfigError::DescriptorLimitExceeded)?;
            if header_end > copied.len() {
                return Err(RootBridgeConfigError::DescriptorLimitExceeded);
            }

            // SAFETY: The first three bytes contain the descriptor tag and
            // the little-endian payload length.
            let low = unsafe { ptr::read(base.add(offset + 1)) };
            let high = unsafe { ptr::read(base.add(offset + 2)) };
            let payload_length = u16::from_le_bytes([low, high]) as usize;
            if payload_length != QWORD_PAYLOAD_LENGTH {
                return Err(RootBridgeConfigError::ResourceList(
                    PciResourceListError::InvalidDescriptorLength,
                ));
            }

            descriptor_count += 1;
            if descriptor_count > MAX_ROOT_RESOURCE_DESCRIPTORS {
                return Err(RootBridgeConfigError::DescriptorLimitExceeded);
            }

            let descriptor_end = offset
                .checked_add(QWORD_TOTAL_LENGTH)
                .ok_or(RootBridgeConfigError::DescriptorLimitExceeded)?;
            if descriptor_end > copied.len() {
                return Err(RootBridgeConfigError::DescriptorLimitExceeded);
            }

            for (index, destination) in copied
                .iter_mut()
                .enumerate()
                .take(descriptor_end)
                .skip(offset)
            {
                // SAFETY: The firmware contract guarantees each QWORD
                // descriptor is readable. Its size was validated and the
                // copy is bounded by the fixed local buffer.
                *destination = unsafe { ptr::read(base.add(index)) };
            }
            offset = descriptor_end;
        }

        parse_pci_root_bridge_resources(&copied[..offset])
            .map_err(RootBridgeConfigError::ResourceList)
    }
}

impl PciConfigAccess for RawPciRootBridgeIo {
    type Error = Status;

    fn read_config_u32(
        &mut self,
        address: crate::pci_discovery::PciBdf,
        register_offset: u8,
    ) -> Result<u32, Self::Error> {
        let config_address: u64 = PciIoAddress::new(address.bus, address.device, address.function)
            .with_register(register_offset)
            .into();
        let mut value = 0_u32;

        // SAFETY: The scoped firmware protocol is valid for this synchronous
        // call. We invoke only the PCI configuration read function with an
        // aligned DWORD offset and a live output buffer. The paired protocol
        // write function and all memory/I/O-space functions are never called.
        let status = unsafe {
            (self.0.pci.read)(
                &mut self.0,
                PciRootBridgeIoProtocolWidth::UINT32,
                config_address,
                1,
                (&mut value as *mut u32).cast::<c_void>(),
            )
        };
        status.to_result().map_err(|error| error.status())?;
        Ok(value)
    }
}

fn discover_pci_root_bridges() {
    uefi::println!("");
    uefi::println!("--- PCIe / PCI configuration discovery (H0.6, read-only) ---");

    let handles = match boot::locate_handle_buffer(SearchType::from_proto::<RawPciRootBridgeIo>()) {
        Ok(handles) => handles,
        Err(error) if error.status() == Status::NOT_FOUND => {
            uefi::println!("PCI root bridge handles: 0");
            uefi::println!("No EFI_PCI_ROOT_BRIDGE_IO_PROTOCOL instances were found.");
            return;
        }
        Err(error) => {
            uefi::println!("PCI root bridge enumeration failed: {:?}", error.status());
            return;
        }
    };

    uefi::println!("PCI root bridge handles: {}", handles.len());
    let mut complete_roots = 0_u32;
    let mut incomplete_roots = 0_u32;
    let mut total_functions = 0_u32;

    for (ordinal, handle) in handles.iter().take(MAX_PCI_ROOT_BRIDGES).enumerate() {
        let params = OpenProtocolParams {
            handle: *handle,
            agent: boot::image_handle(),
            controller: None,
        };

        // SAFETY: GetProtocol is non-exclusive. The protocol is used only for
        // bounded configuration metadata reads and is closed at loop exit.
        let mut opened = match unsafe {
            boot::open_protocol::<RawPciRootBridgeIo>(params, OpenProtocolAttributes::GetProtocol)
        } {
            Ok(protocol) => protocol,
            Err(error) => {
                incomplete_roots = incomplete_roots.saturating_add(1);
                uefi::println!(
                    "Root bridge {} could not be opened: {:?}",
                    ordinal + 1,
                    error.status()
                );
                continue;
            }
        };

        let Some(root) = opened.get_mut() else {
            incomplete_roots = incomplete_roots.saturating_add(1);
            uefi::println!("Root bridge {} exposed a null protocol.", ordinal + 1);
            continue;
        };

        let segment = root.segment_number();
        let windows = match root.read_bus_windows() {
            Ok(windows) => windows,
            Err(error) => {
                incomplete_roots = incomplete_roots.saturating_add(1);
                uefi::println!(
                    "Root bridge {} segment {} resource list rejected: {:?}",
                    ordinal + 1,
                    segment,
                    error
                );
                continue;
            }
        };

        uefi::println!(
            "Root bridge {} segment {} bus windows: {:?}",
            ordinal + 1,
            segment,
            windows.as_slice()
        );

        let snapshot =
            match scan_pci_root_bridge(root, segment, windows, PciDiscoveryPolicy::DEFAULT) {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    incomplete_roots = incomplete_roots.saturating_add(1);
                    uefi::println!(
                        "Root bridge {} segment {} inventory incomplete: {:?}",
                        ordinal + 1,
                        segment,
                        error
                    );
                    continue;
                }
            };

        complete_roots = complete_roots.saturating_add(1);
        total_functions = total_functions.saturating_add(snapshot.function_count() as u32);
        #[cfg(all(feature = "gpt-probe", feature = "qemu-smoke"))]
        if snapshot.config_reads() > 0 {
            write_qemu_pci_root_bridge_marker();
        }
        print_pci_inventory(ordinal, &snapshot);
    }

    let omitted_roots = handles.len().saturating_sub(MAX_PCI_ROOT_BRIDGES);
    uefi::println!(
        "PCI discovery result: complete_root_bridges={} incomplete_root_bridges={} functions={} unscanned_root_bridges={}",
        complete_roots,
        incomplete_roots,
        total_functions,
        omitted_roots
    );
    uefi::println!(
        "PCI discovery is configuration-read-only; no BAR sizing, MMIO, port I/O, DMA, interrupt setup, or configuration writes were performed."
    );
}

fn print_pci_inventory(root_ordinal: usize, snapshot: &PciInventorySnapshot) {
    uefi::println!(
        "Root bridge {} segment {}: functions={} bridges={} config_reads={} invalid_vendor={} invalid_bridge_ranges={}",
        root_ordinal + 1,
        snapshot.segment(),
        snapshot.function_count(),
        snapshot.bridge_count(),
        snapshot.config_reads(),
        snapshot.invalid_vendor_id_count(),
        snapshot.invalid_bridge_range_count()
    );

    const MAX_PRINTED_FUNCTIONS: usize = 24;
    let records = snapshot.records();
    for record in records.iter().take(MAX_PRINTED_FUNCTIONS) {
        let parent = snapshot.parent_of(record.address);
        if let Some(range) = record.bridge_bus_range {
            uefi::println!(
                "  {:08x}:{:02x}:{:02x}.{} {:04x}:{:04x} class={:02x}:{:02x}:{:02x} bridge={}..{} parent={:?}",
                snapshot.segment(),
                record.address.bus,
                record.address.device,
                record.address.function,
                record.vendor_id,
                record.device_id,
                record.class_code,
                record.subclass_code,
                record.programming_interface,
                range.secondary_bus,
                range.subordinate_bus,
                parent
            );
        } else {
            uefi::println!(
                "  {:08x}:{:02x}:{:02x}.{} {:04x}:{:04x} class={:02x}:{:02x}:{:02x} parent={:?}",
                snapshot.segment(),
                record.address.bus,
                record.address.device,
                record.address.function,
                record.vendor_id,
                record.device_id,
                record.class_code,
                record.subclass_code,
                record.programming_interface,
                parent
            );
        }
    }
    if records.len() > MAX_PRINTED_FUNCTIONS {
        uefi::println!(
            "  ... {} additional PCI functions omitted from console output; retained in bounded snapshot only",
            records.len() - MAX_PRINTED_FUNCTIONS
        );
    }
}

pub fn run() -> Status {
    uefi::println!("--- BA Hardware Discovery (read-only) ---");
    uefi::println!("Firmware vendor: {:?}", uefi::system::firmware_vendor());
    uefi::println!(
        "Firmware revision: 0x{:08x}",
        uefi::system::firmware_revision()
    );
    uefi::println!(
        "UEFI specification revision: {}",
        uefi::system::uefi_revision()
    );

    // CPUID describes the logical processor executing this EFI application.
    // It is not a topology scan and does not start or inspect other processors.
    #[cfg(target_arch = "x86_64")]
    {
        let processor = discover_current_processor();
        print_x86_processor_inventory(&processor);
    }

    // H0.6 enumerates PCI functions through each firmware root bridge.
    // Only bounded PCI configuration DWORD reads are issued; no BAR, MMIO,
    // port-I/O, DMA, interrupt, or configuration writes are performed.
    discover_pci_root_bridges();

    // Snapshot the UEFI Configuration Table and memory map together.
    // The range validator checks addresses only; it never dereferences them.
    let firmware_snapshot = uefi::system::with_config_table(|entries| {
        let memory_map =
            boot::memory_map(MemoryType::LOADER_DATA).map_err(|error| error.status())?;
        let firmware_tables = summarize_firmware_config_tables(entries);
        let firmware_ranges =
            summarize_firmware_config_table_ranges(entries, |address, length, purpose| {
                validate_firmware_memory_range(
                    address,
                    length,
                    purpose,
                    memory_map.entries().map(|descriptor| {
                        FirmwareMemoryRegion::new(
                            descriptor.phys_start,
                            descriptor.page_count,
                            descriptor.ty.0,
                        )
                    }),
                )
            });
        let mut memory_summary = MemoryMapSummary::default();
        for descriptor in memory_map.entries() {
            memory_summary.observe(descriptor.ty, descriptor.page_count);
        }
        Ok::<_, Status>((firmware_tables, firmware_ranges, memory_summary))
    });

    let (firmware_tables, firmware_ranges, memory_summary) = match firmware_snapshot {
        Ok(snapshot) => snapshot,
        Err(status) => {
            uefi::println!("Memory map query failed: {:?}", status);
            return status;
        }
    };

    uefi::println!(
        "UEFI configuration-table entries: {}",
        firmware_tables.entry_count
    );
    uefi::println!("  ACPI 1.x RSDP entries: {:?}", firmware_tables.acpi_1_0);
    uefi::println!("  ACPI 2.0+ RSDP entries: {:?}", firmware_tables.acpi_2_0);
    uefi::println!(
        "  SMBIOS legacy entries: {:?}",
        firmware_tables.smbios_legacy
    );
    uefi::println!("  SMBIOS 3.x entries: {:?}", firmware_tables.smbios_3);
    uefi::println!(
        "  Unknown GUID entries: {}",
        firmware_tables.unknown_entry_count
    );
    uefi::println!(
        "  ACPI 1.x prefix range coverage: {}/{} (rejected={})",
        firmware_ranges.acpi_1_0.covered_ranges,
        firmware_ranges.acpi_1_0.entries,
        firmware_ranges.acpi_1_0.rejected_ranges
    );
    uefi::println!(
        "  ACPI 2.0+ prefix range coverage: {}/{} (rejected={})",
        firmware_ranges.acpi_2_0.covered_ranges,
        firmware_ranges.acpi_2_0.entries,
        firmware_ranges.acpi_2_0.rejected_ranges
    );
    uefi::println!(
        "  SMBIOS legacy prefix range coverage: {}/{} (rejected={})",
        firmware_ranges.smbios_legacy.covered_ranges,
        firmware_ranges.smbios_legacy.entries,
        firmware_ranges.smbios_legacy.rejected_ranges
    );
    uefi::println!(
        "  SMBIOS 3.x prefix range coverage: {}/{} (rejected={})",
        firmware_ranges.smbios_3.covered_ranges,
        firmware_ranges.smbios_3.entries,
        firmware_ranges.smbios_3.rejected_ranges
    );
    uefi::println!("  Table payloads: not dereferenced or read; coverage is not parse validation");

    uefi::println!(
        "Memory-map descriptors: {}",
        memory_summary.descriptor_count()
    );
    uefi::println!(
        "Mapped pages (all descriptor types): {}",
        memory_summary.mapped_pages()
    );
    uefi::println!(
        "Conventional UEFI memory: {} pages / {} bytes",
        memory_summary.conventional_pages(),
        memory_summary.conventional_bytes()
    );
    uefi::println!(
        "Boot-services pages: {}",
        memory_summary.boot_services_pages()
    );
    uefi::println!(
        "Runtime-services pages: {}",
        memory_summary.runtime_services_pages()
    );
    uefi::println!("MMIO pages (not RAM): {}", memory_summary.mmio_pages());
    uefi::println!("Other/reserved pages: {}", memory_summary.other_pages());

    let handles = match boot::locate_handle_buffer(SearchType::from_proto::<BlockIO>()) {
        Ok(handles) => handles,
        Err(error) if error.status() == Status::NOT_FOUND => {
            uefi::println!("Block I/O protocol handles: 0");
            uefi::println!("No firmware-visible Block I/O handles were found.");
            uefi::println!("Discovery is read-only; no disk I/O was issued.");
            return Status::SUCCESS;
        }
        Err(error) => {
            uefi::println!("Block I/O enumeration failed: {:?}", error.status());
            return error.status();
        }
    };

    uefi::println!("Block I/O protocol handles: {}", handles.len());
    let mut inventory = BlockInventorySummary::default();

    #[cfg(feature = "gpt-probe")]
    let mut disk_candidates = [DiskIdentityCandidate {
        handle_index: u32::MAX,
        gpt: GptIdentityEvidence::NotProbed,
        device_path_fingerprint: None,
    }; MAX_DISK_CANDIDATES];
    #[cfg(feature = "gpt-probe")]
    let mut disk_handles: [Option<Handle>; MAX_DISK_CANDIDATES] = [None; MAX_DISK_CANDIDATES];
    #[cfg(feature = "gpt-probe")]
    let mut disk_count = 0_usize;
    #[cfg(feature = "gpt-probe")]
    let mut partition_candidates = [PartitionIdentityCandidate {
        parent: PartitionParentEvidence::Unresolved,
        unique_partition_guid: None,
        gpt_correlation: PartitionGptCorrelation::NotChecked,
    }; MAX_PARTITION_CANDIDATES];
    #[cfg(feature = "gpt-probe")]
    let mut partition_count = 0_usize;
    #[cfg(feature = "gpt-probe")]
    let mut identity_inventory_complete = true;

    // Pass 1: capture the entire Block I/O topology and media metadata before
    // probing or classifying any parent. This avoids making identity decisions
    // from a partial prefix of firmware enumeration order.
    for (ordinal, handle) in handles.iter().enumerate() {
        uefi::println!("");
        uefi::println!(
            "-- Block I/O handle {} (current enumeration only) --",
            ordinal + 1
        );

        let path_available = inspect_device_path(*handle);
        inventory.observe_handle(path_available);

        match read_block_metadata(*handle) {
            Ok(metadata) => {
                inventory.observe_metadata(&metadata);
                print_block_metadata(&metadata);

                #[cfg(feature = "gpt-probe")]
                {
                    let handle_index = match u32::try_from(ordinal) {
                        Ok(index) => index,
                        Err(_) => {
                            identity_inventory_complete = false;
                            u32::MAX
                        }
                    };

                    if metadata.logical_partition {
                        let parent = match resolve_parent_handle(&handles, ordinal) {
                            ParentResolution::Unique(parent_index) => {
                                uefi::println!(
                                    "Parent Block I/O handle: {} (current firmware enumeration only)",
                                    parent_index + 1
                                );
                                match u32::try_from(parent_index) {
                                    Ok(index) => PartitionParentEvidence::Unique(index),
                                    Err(_) => {
                                        identity_inventory_complete = false;
                                        PartitionParentEvidence::Unresolved
                                    }
                                }
                            }
                            ParentResolution::NotFound => {
                                uefi::println!(
                                    "Parent Block I/O handle: not found by exact Device Path prefix"
                                );
                                PartitionParentEvidence::Unresolved
                            }
                            ParentResolution::Ambiguous(matches) => {
                                uefi::println!(
                                    "Parent Block I/O handle: ambiguous ({} candidates)",
                                    matches
                                );
                                PartitionParentEvidence::Unresolved
                            }
                            ParentResolution::Unavailable => {
                                uefi::println!(
                                    "Parent Block I/O handle: unresolved (path missing, invalid, or unsupported)"
                                );
                                PartitionParentEvidence::Unresolved
                            }
                        };

                        let partition_guid = device_path_partition_guid(*handle);
                        if partition_guid.is_none() {
                            uefi::println!(
                                "Partition identity evidence: GUID signature unavailable"
                            );
                        }

                        if partition_count < MAX_PARTITION_CANDIDATES && handle_index != u32::MAX {
                            partition_candidates[partition_count] = PartitionIdentityCandidate {
                                parent,
                                unique_partition_guid: partition_guid,
                                gpt_correlation: PartitionGptCorrelation::NotChecked,
                            };
                            partition_count += 1;
                        } else {
                            identity_inventory_complete = false;
                        }
                    } else if disk_count < MAX_DISK_CANDIDATES && handle_index != u32::MAX {
                        disk_candidates[disk_count] = DiskIdentityCandidate {
                            handle_index,
                            gpt: GptIdentityEvidence::NotProbed,
                            device_path_fingerprint: None,
                        };
                        disk_handles[disk_count] = Some(*handle);
                        disk_count += 1;
                    } else {
                        identity_inventory_complete = false;
                    }
                }

                #[cfg(not(feature = "gpt-probe"))]
                if metadata.logical_partition {
                    match resolve_parent_handle(&handles, ordinal) {
                        ParentResolution::Unique(parent_index) => {
                            uefi::println!(
                                "Parent Block I/O handle: {} (current firmware enumeration only)",
                                parent_index + 1
                            );
                        }
                        ParentResolution::NotFound => {
                            uefi::println!(
                                "Parent Block I/O handle: not found by exact Device Path prefix"
                            );
                        }
                        ParentResolution::Ambiguous(matches) => {
                            uefi::println!(
                                "Parent Block I/O handle: ambiguous ({} candidates)",
                                matches
                            );
                        }
                        ParentResolution::Unavailable => {
                            uefi::println!(
                                "Parent Block I/O handle: unresolved (path missing, invalid, or unsupported)"
                            );
                        }
                    }
                }
            }
            Err(status) => {
                uefi::println!("Block I/O metadata unavailable: {:?}", status);
                #[cfg(feature = "gpt-probe")]
                {
                    // The failed handle may be a parent disk or a partition.
                    // Do not classify any disk from an incomplete inventory.
                    identity_inventory_complete = false;
                }
            }
        }
    }

    // Pass 2: probe each parent disk once. All child partition GUIDs are
    // correlated against that same validated primary/backup GPT snapshot.
    #[cfg(feature = "gpt-probe")]
    {
        if !identity_inventory_complete {
            uefi::println!(
                "Multi-device identity assessment withheld: inventory incomplete or bounded capacity exceeded."
            );
        } else {
            let mut expected_guids = [[0_u8; 16]; MAX_PARTITION_CANDIDATES];
            let mut expected_partition_indices = [usize::MAX; MAX_PARTITION_CANDIDATES];
            let mut correlations = [None; MAX_PARTITION_CANDIDATES];

            for disk_index in 0..disk_count {
                let disk_handle = match disk_handles[disk_index] {
                    Some(handle) => handle,
                    None => {
                        identity_inventory_complete = false;
                        break;
                    }
                };
                let parent_index = disk_candidates[disk_index].handle_index;
                let mut expected_count = 0_usize;

                for (partition_index, partition) in
                    partition_candidates[..partition_count].iter().enumerate()
                {
                    if partition.parent == PartitionParentEvidence::Unique(parent_index) {
                        if let Some(guid) = partition.unique_partition_guid {
                            expected_guids[expected_count] = guid;
                            expected_partition_indices[expected_count] = partition_index;
                            expected_count += 1;
                        }
                    }
                }

                let disk_result = crate::storage_identity::probe_primary_gpt_many(
                    disk_handle,
                    &expected_guids[..expected_count],
                    &mut correlations[..expected_count],
                );

                match disk_result {
                    Ok(identity) => {
                        disk_candidates[disk_index].gpt = GptIdentityEvidence::Validated {
                            disk_guid: identity.disk_guid,
                        };

                        let mut matched_partition_count = 0_usize;
                        for result_index in 0..expected_count {
                            let partition_index = expected_partition_indices[result_index];
                            let correlation = match correlations[result_index] {
                                Some(true) => {
                                    matched_partition_count += 1;
                                    PartitionGptCorrelation::Matched
                                }
                                Some(false) => PartitionGptCorrelation::Mismatched,
                                None => PartitionGptCorrelation::NotChecked,
                            };
                            partition_candidates[partition_index].gpt_correlation = correlation;
                        }

                        uefi::println!(
                            "Read-only PMBR+primary+backup GPT: valid; parent handle={}; Disk GUID={:02x?}; partitions={}; PMBR={}; backup={}",
                            parent_index + 1,
                            identity.disk_guid,
                            identity.used_partition_count,
                            identity.protective_mbr_validated,
                            identity.backup_gpt_validated
                        );
                        uefi::println!(
                            "Partition Device Path GUID matches: {}",
                            matched_partition_count
                        );

                        #[cfg(feature = "qemu-smoke")]
                        if identity.disk_guid == crate::storage_identity::QEMU_TEST_DISK_GUID
                            && matched_partition_count > 0
                        {
                            write_qemu_gpt_probe_marker();
                        }
                    }
                    Err(error) => {
                        disk_candidates[disk_index].gpt = GptIdentityEvidence::Rejected;
                        uefi::println!(
                            "Read-only primary/backup GPT probe rejected for parent handle {}: {:?}",
                            parent_index + 1,
                            error
                        );
                    }
                }
            }

            if identity_inventory_complete {
                let mut assessments: [Option<crate::device_identity::DiskIdentityAssessment>;
                    MAX_DISK_CANDIDATES] = [None; MAX_DISK_CANDIDATES];
                let mut assessment_complete = true;

                // Stage every assessment before printing any positive result.
                // A malformed candidate must not leave a partial list that
                // could be mistaken for a complete identity inventory.
                for (index, disk) in disk_candidates[..disk_count].iter().enumerate() {
                    match assess_disk_identity(
                        disk.handle_index,
                        &disk_candidates[..disk_count],
                        &partition_candidates[..partition_count],
                    ) {
                        Ok(assessment) => assessments[index] = Some(assessment),
                        Err(error) => {
                            assessment_complete = false;
                            uefi::println!(
                                "Parent handle {}: identity assessment failed: {:?}",
                                disk.handle_index + 1,
                                error
                            );
                        }
                    }
                }

                if assessment_complete {
                    uefi::println!("");
                    uefi::println!("--- Multi-device identity assessment (current session) ---");
                    for (index, disk) in disk_candidates[..disk_count].iter().enumerate() {
                        if let Some(assessment) = assessments[index] {
                            uefi::println!(
                                "Parent handle {}: {:?}; duplicate Disk GUID candidates={}; unverified sibling disks={}; attached partitions={}; matched={}; unverified partitions={}",
                                disk.handle_index + 1,
                                assessment.status,
                                assessment.same_disk_guid_candidates,
                                assessment.unverified_disk_candidates,
                                assessment.attached_partition_candidates,
                                assessment.matched_partition_candidates,
                                assessment.unverified_partition_candidates
                            );

                            #[cfg(feature = "qemu-smoke")]
                            {
                                let disk_guid = match disk.gpt {
                                    GptIdentityEvidence::Validated { disk_guid } => Some(disk_guid),
                                    _ => None,
                                };

                                if disk_guid == Some(crate::storage_identity::QEMU_TEST_DISK_GUID)
                                    && matches!(
                                        assessment.status,
                                        IdentityAssessmentStatus::DuplicateDiskGuid {
                                            candidates: 2..=u32::MAX
                                        }
                                    )
                                {
                                    write_qemu_duplicate_disk_guid_marker();
                                }

                                if disk_guid
                                    == Some(
                                        crate::storage_identity::QEMU_TEST_PARTITION_CLONE_DISK_GUID,
                                    )
                                    && matches!(
                                        assessment.status,
                                        IdentityAssessmentStatus::DuplicatePartitionGuid {
                                            occurrences: 2..=u32::MAX
                                        }
                                    )
                                {
                                    write_qemu_duplicate_partition_guid_marker();
                                }
                            }
                        } else {
                            // The complete-output guard above makes this
                            // unreachable unless the staging contract changes.
                            uefi::println!(
                                "Identity output withheld: assessment slot {} is absent.",
                                index
                            );
                            return Status::ABORTED;
                        }
                    }
                    uefi::println!(
                        "Identity assessments are evidence only; no disk write authorization is issued."
                    );
                } else {
                    uefi::println!(
                        "Multi-device identity assessment withheld: one or more candidates could not be classified."
                    );
                }
            } else {
                uefi::println!(
                    "Multi-device identity assessment withheld: incomplete parent probe or invalid inventory."
                );
            }
        }
    }

    uefi::println!("");
    uefi::println!("--- Block I/O inventory summary ---");
    uefi::println!("Handles seen: {}", inventory.handles_seen());
    uefi::println!("Metadata available: {}", inventory.metadata_available());
    uefi::println!(
        "Device Paths available / unavailable: {} / {}",
        inventory.device_paths_available(),
        inventory.device_paths_unavailable()
    );
    uefi::println!(
        "Non-partition handles / logical partitions: {} / {}",
        inventory.non_partition_handles(),
        inventory.logical_partition_handles()
    );
    uefi::println!(
        "Media present / absent: {} / {}",
        inventory.media_present(),
        inventory.media_absent()
    );
    uefi::println!("Removable media handles: {}", inventory.removable());
    uefi::println!("Read-only media handles: {}", inventory.read_only());
    #[cfg(not(feature = "gpt-probe"))]
    uefi::println!("Discovery is read-only; no disk blocks were read or written.");
    #[cfg(feature = "gpt-probe")]
    uefi::println!(
        "Discovery is read-only; optional GPT probe read bounded metadata only and performed no disk writes."
    );

    Status::SUCCESS
}

/// Inspect the immutable Device Path route exposed on a Block I/O handle.
///
/// The fingerprint identifies the current path encoding, not a physical device.
/// A changed firmware topology can produce a different path for the same disk.
fn inspect_device_path(handle: Handle) -> bool {
    let params = OpenProtocolParams {
        handle,
        agent: boot::image_handle(),
        controller: None,
    };

    // SAFETY: GetProtocol opens a non-exclusive, scoped reference. This app
    // snapshots the immutable Device Path synchronously, does not connect or
    // disconnect controllers, and does not retain the reference after this
    // function. No async I/O or event callbacks are started by discovery.
    let opened =
        unsafe { boot::open_protocol::<DevicePath>(params, OpenProtocolAttributes::GetProtocol) };

    match opened {
        Ok(protocol) => {
            let Some(device_path) = protocol.get() else {
                uefi::println!("Device Path protocol has a null interface.");
                return false;
            };

            let bytes = device_path.as_bytes();
            match parse_device_path(bytes) {
                Ok(summary) => {
                    uefi::println!("Device Path bytes: {}", bytes.len());
                    uefi::println!("Device Path nodes: {}", summary.node_count);
                    uefi::println!(
                        "Device Path diagnostic fingerprint (FNV-1a 64): {:016x}",
                        summary.fingerprint
                    );

                    if summary.hard_drive_node_count == 1 {
                        if let Some(partition) = summary.hard_drive {
                            uefi::println!(
                                "Hard Drive node: partition={} start_lba={} size_blocks={} format={} signature_type={}",
                                partition.partition_number,
                                partition.partition_start,
                                partition.partition_size,
                                partition.partition_format,
                                partition.signature_type
                            );
                        }
                    } else if summary.hard_drive_node_count > 1 {
                        uefi::println!(
                            "Hard Drive nodes: {} (not treated as a unique partition identity)",
                            summary.hard_drive_node_count
                        );
                    }
                    true
                }
                Err(error) => {
                    uefi::println!("Device Path invalid: {:?}", error);
                    false
                }
            }
        }
        Err(error) => {
            uefi::println!("Device Path unavailable: {:?}", error.status());
            false
        }
    }
}

/// Result of resolving a logical-partition handle against the currently enumerated
/// non-partition Block I/O handles. The ordinal is transient and must not be persisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParentResolution {
    Unique(usize),
    NotFound,
    Ambiguous(u32),
    Unavailable,
}

/// Open a Device Path with non-exclusive GetProtocol and close it on scope exit.
fn open_device_path(handle: Handle) -> Result<uefi::boot::ScopedProtocol<DevicePath>, Status> {
    let params = OpenProtocolParams {
        handle,
        agent: boot::image_handle(),
        controller: None,
    };

    // SAFETY: The protocol is opened non-exclusively and only inspected
    // synchronously. The scoped reference is dropped before returning. This
    // routine does not connect/disconnect controllers or retain pointers.
    unsafe { boot::open_protocol::<DevicePath>(params, OpenProtocolAttributes::GetProtocol) }
        .map_err(|error| error.status())
}

/// Find exactly one non-partition Block I/O handle whose Device Path is the
/// exact parent prefix of this partition's path followed by one Hard Drive node.
///
/// This is an O(n²) bounded scan over the firmware's current Block I/O handle
/// set. It deliberately resolves topology only; it does not claim physical-disk
/// identity or cross-boot stability.
fn resolve_parent_handle(handles: &[Handle], child_index: usize) -> ParentResolution {
    let Some(child_handle) = handles.get(child_index).copied() else {
        return ParentResolution::Unavailable;
    };

    let child_protocol = match open_device_path(child_handle) {
        Ok(protocol) => protocol,
        Err(_) => return ParentResolution::Unavailable,
    };
    let Some(child_path) = child_protocol.get() else {
        return ParentResolution::Unavailable;
    };
    let child_bytes = child_path.as_bytes();

    let child_summary = match parse_device_path(child_bytes) {
        Ok(summary) => summary,
        Err(_) => return ParentResolution::Unavailable,
    };
    if child_summary.end_instance_count != 0
        || child_summary.hard_drive_node_count != 1
        || child_summary
            .hard_drive
            .is_none_or(|node| node.partition_number == 0)
    {
        return ParentResolution::Unavailable;
    }

    let mut parent_resolver = DevicePathParentResolver::default();

    for (candidate_index, candidate_handle) in handles.iter().enumerate() {
        if candidate_index == child_index {
            continue;
        }

        match read_block_metadata(*candidate_handle) {
            Ok(metadata) if !metadata.logical_partition => {}
            _ => continue,
        }

        let candidate_protocol = match open_device_path(*candidate_handle) {
            Ok(protocol) => protocol,
            Err(_) => continue,
        };
        let Some(candidate_path) = candidate_protocol.get() else {
            continue;
        };

        parent_resolver.observe(candidate_index, candidate_path.as_bytes(), child_bytes);
    }

    match parent_resolver.finish() {
        DevicePathParentResolution::NotFound => ParentResolution::NotFound,
        DevicePathParentResolution::Unique(index) => ParentResolution::Unique(index),
        DevicePathParentResolution::Ambiguous(count) => ParentResolution::Ambiguous(count),
    }
}

#[cfg(feature = "gpt-probe")]
fn device_path_partition_guid(handle: Handle) -> Option<[u8; 16]> {
    let protocol = open_device_path(handle).ok()?;
    let device_path = protocol.get()?;
    let summary = parse_device_path(device_path.as_bytes()).ok()?;

    if summary.end_instance_count != 0 || summary.hard_drive_node_count != 1 {
        return None;
    }

    let node = summary.hard_drive?;
    if node.partition_number == 0 || node.signature_type != 2 {
        return None;
    }
    Some(node.signature)
}

#[cfg(all(feature = "gpt-probe", feature = "qemu-smoke"))]
fn write_qemu_debugcon_marker(marker: &[u8]) {
    for byte in marker {
        // SAFETY: compiled only in the disposable QEMU smoke build. Callers
        // emit markers only after the corresponding identity assertions pass.
        unsafe {
            core::arch::asm!(
                "out dx, al",
                in("dx") 0x402u16,
                in("al") *byte,
                options(nomem, nostack, preserves_flags)
            );
        }
    }
}

#[cfg(all(feature = "gpt-probe", feature = "qemu-smoke"))]
fn write_qemu_pci_root_bridge_marker() {
    write_qemu_debugcon_marker(b"BA_BACKBONE_PCI_ROOT_BRIDGE_OK\r\n");
}

#[cfg(all(feature = "gpt-probe", feature = "qemu-smoke"))]
fn write_qemu_gpt_probe_marker() {
    write_qemu_debugcon_marker(b"BA_BACKBONE_GPT_PARTITION_GUID_OK\r\n");
}

#[cfg(all(feature = "gpt-probe", feature = "qemu-smoke"))]
fn write_qemu_duplicate_disk_guid_marker() {
    write_qemu_debugcon_marker(b"BA_BACKBONE_DUPLICATE_DISK_GUID_OK\r\n");
}

#[cfg(all(feature = "gpt-probe", feature = "qemu-smoke"))]
fn write_qemu_duplicate_partition_guid_marker() {
    write_qemu_debugcon_marker(b"BA_BACKBONE_DUPLICATE_PARTITION_GUID_OK\r\n");
}

/// Copy Block I/O media metadata without invoking any device I/O method.
fn read_block_metadata(handle: Handle) -> Result<BlockDeviceMetadata, Status> {
    let params = OpenProtocolParams {
        handle,
        agent: boot::image_handle(),
        controller: None,
    };

    // SAFETY: GetProtocol is deliberately non-exclusive, so discovery does
    // not request driver disconnection. The scoped reference is used only to
    // copy the media descriptor synchronously. BA does not call ReadBlocks,
    // WriteBlocks, Reset, FlushBlocks, or asynchronous Block I/O operations.
    // The firmware must keep this protocol installed while the scoped
    // reference exists; no BA action in this routine reconfigures the handle.
    let opened =
        unsafe { boot::open_protocol::<BlockIO>(params, OpenProtocolAttributes::GetProtocol) }
            .map_err(|error| error.status())?;

    let Some(block_io) = opened.get() else {
        return Err(Status::UNSUPPORTED);
    };

    let media = block_io.media();
    Ok(BlockDeviceMetadata::new(
        media.media_id(),
        media.is_removable_media(),
        media.is_media_present(),
        media.is_logical_partition(),
        media.is_read_only(),
        media.is_write_caching(),
        media.block_size(),
        media.io_align(),
        media.last_block(),
    ))
}

#[cfg(target_arch = "x86_64")]
fn print_x86_processor_inventory(inventory: &X86ProcessorInventory) {
    let vendor = inventory.vendor_str().unwrap_or("<non-ASCII CPUID vendor>");
    uefi::println!("");
    uefi::println!("--- Current x86_64 processor (CPUID) ---");
    uefi::println!("Vendor: {}", vendor);
    uefi::println!(
        "Maximum basic CPUID leaf: 0x{:08x}",
        inventory.max_basic_leaf
    );
    uefi::println!(
        "Maximum extended CPUID leaf: 0x{:08x}",
        inventory.max_extended_leaf
    );
    if let Some(signature) = inventory.signature {
        uefi::println!(
            "Family/model/stepping: {}/{}/{}",
            signature.display_family,
            signature.display_model,
            signature.stepping
        );
    } else {
        uefi::println!("Processor signature: unavailable");
    }
    match inventory.physical_address_bits {
        Some(bits) => uefi::println!("Reported physical address width: {} bits", bits),
        None => uefi::println!("Reported physical address width: unavailable"),
    }
    uefi::println!(
        "CPUID feature flags (hardware-advertised, not execution-readiness): {:?}",
        inventory.features
    );
    uefi::println!("Scope: current logical processor only; topology not enumerated");
    uefi::println!("AVX/OSXSAVE bits are reported only; XCR0 state is not checked");
}

fn print_block_metadata(metadata: &BlockDeviceMetadata) {
    uefi::println!("Media ID: {}", metadata.media_id);
    uefi::println!("Removable: {}", metadata.removable);
    uefi::println!(
        "Media present (firmware-reported): {}",
        metadata.media_present
    );
    uefi::println!("Logical partition: {}", metadata.logical_partition);
    uefi::println!("Read-only (firmware-reported): {}", metadata.read_only);
    uefi::println!("Write caching: {}", metadata.write_caching);
    uefi::println!("Logical block size: {} bytes", metadata.block_size);
    uefi::println!("I/O alignment: {} bytes", metadata.io_align);
    uefi::println!("Last LBA (inclusive): {}", metadata.last_block);

    match metadata.capacity {
        MediaCapacity::Bytes(capacity) => {
            uefi::println!("Reported capacity: {} bytes", capacity);
        }
        MediaCapacity::NoMedia => {
            uefi::println!("Reported capacity: unavailable (no media present)");
        }
        MediaCapacity::InvalidGeometry => {
            uefi::println!("Reported capacity: unavailable (invalid/overflowing geometry)");
        }
    }
}
