// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

#![no_std]

#[cfg(test)]
extern crate std;

use uefi::mem::memory_map::MemoryType;

pub mod acpi_topology;
pub mod device_identity;
pub mod firmware_memory;
pub mod firmware_tables;
pub mod gpt;
pub mod pci_discovery;
pub mod physical_memory;
pub mod platform_discovery;

#[cfg(target_os = "uefi")]
pub mod hardware_discovery;

#[cfg(all(target_os = "uefi", feature = "gpt-probe"))]
pub mod storage_identity;

/// UEFI memory descriptors describe pages of 4 KiB.
pub const UEFI_PAGE_SIZE_BYTES: u64 = 4096;

/// Aggregate counters derived from the current firmware memory map.
///
/// Conventional memory is reported separately from total mapped pages:
/// MMIO and reserved ranges are not usable RAM and must not be counted as such.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MemoryMapSummary {
    descriptor_count: u64,
    mapped_pages: u64,
    conventional_pages: u64,
    boot_services_pages: u64,
    runtime_services_pages: u64,
    mmio_pages: u64,
    other_pages: u64,
}

impl MemoryMapSummary {
    /// Add one descriptor without assuming the descriptor type set is exhaustive.
    pub fn observe(&mut self, memory_type: MemoryType, page_count: u64) {
        self.descriptor_count = self.descriptor_count.saturating_add(1);
        self.mapped_pages = self.mapped_pages.saturating_add(page_count);

        if memory_type == MemoryType::CONVENTIONAL {
            self.conventional_pages = self.conventional_pages.saturating_add(page_count);
        } else if memory_type == MemoryType::BOOT_SERVICES_CODE
            || memory_type == MemoryType::BOOT_SERVICES_DATA
        {
            self.boot_services_pages = self.boot_services_pages.saturating_add(page_count);
        } else if memory_type == MemoryType::RUNTIME_SERVICES_CODE
            || memory_type == MemoryType::RUNTIME_SERVICES_DATA
        {
            self.runtime_services_pages = self.runtime_services_pages.saturating_add(page_count);
        } else if memory_type == MemoryType::MMIO || memory_type == MemoryType::MMIO_PORT_SPACE {
            self.mmio_pages = self.mmio_pages.saturating_add(page_count);
        } else {
            self.other_pages = self.other_pages.saturating_add(page_count);
        }
    }

    #[must_use]
    pub const fn descriptor_count(&self) -> u64 {
        self.descriptor_count
    }
    #[must_use]
    pub const fn mapped_pages(&self) -> u64 {
        self.mapped_pages
    }
    #[must_use]
    pub const fn conventional_pages(&self) -> u64 {
        self.conventional_pages
    }
    #[must_use]
    pub const fn conventional_bytes(&self) -> u64 {
        self.conventional_pages.saturating_mul(UEFI_PAGE_SIZE_BYTES)
    }
    #[must_use]
    pub const fn boot_services_pages(&self) -> u64 {
        self.boot_services_pages
    }
    #[must_use]
    pub const fn runtime_services_pages(&self) -> u64 {
        self.runtime_services_pages
    }
    #[must_use]
    pub const fn mmio_pages(&self) -> u64 {
        self.mmio_pages
    }
    #[must_use]
    pub const fn other_pages(&self) -> u64 {
        self.other_pages
    }
}

/// Capacity calculation derived exclusively from Block I/O media metadata.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum MediaCapacity {
    /// Firmware reports that no media is currently present.
    #[default]
    NoMedia,
    /// Geometry is invalid or its byte capacity cannot be represented in u64.
    InvalidGeometry,
    /// Total media capacity in bytes.
    Bytes(u64),
}

/// Immutable snapshot of metadata exposed by one UEFI Block I/O handle.
///
/// The handle may represent a whole block device or a logical partition.
/// Inspect logical_partition before treating an entry as a disk.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BlockDeviceMetadata {
    pub media_id: u32,
    pub removable: bool,
    pub media_present: bool,
    pub logical_partition: bool,
    pub read_only: bool,
    pub write_caching: bool,
    pub block_size: u32,
    pub io_align: u32,
    /// Last addressable logical block (LBA), inclusive.
    pub last_block: u64,
    pub capacity: MediaCapacity,
}

impl BlockDeviceMetadata {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        media_id: u32,
        removable: bool,
        media_present: bool,
        logical_partition: bool,
        read_only: bool,
        write_caching: bool,
        block_size: u32,
        io_align: u32,
        last_block: u64,
    ) -> Self {
        Self {
            media_id,
            removable,
            media_present,
            logical_partition,
            read_only,
            write_caching,
            block_size,
            io_align,
            last_block,
            capacity: calculate_media_capacity(media_present, block_size, last_block),
        }
    }
}

/// Convert an inclusive last LBA and logical block size into total capacity.
///
/// UEFI LastBlock is the final valid LBA, so the number of blocks is
/// last_block + 1. Checked arithmetic avoids wrapping on malformed metadata.
#[must_use]
pub fn calculate_media_capacity(
    media_present: bool,
    block_size: u32,
    last_block: u64,
) -> MediaCapacity {
    if !media_present {
        return MediaCapacity::NoMedia;
    }
    if block_size == 0 {
        return MediaCapacity::InvalidGeometry;
    }

    let Some(block_count) = last_block.checked_add(1) else {
        return MediaCapacity::InvalidGeometry;
    };
    let Some(capacity_bytes) = block_count.checked_mul(u64::from(block_size)) else {
        return MediaCapacity::InvalidGeometry;
    };

    MediaCapacity::Bytes(capacity_bytes)
}

/// Diagnostic FNV-1a 64-bit fingerprint of the raw UEFI Device Path bytes.
///
/// This is not a cryptographic digest, hardware serial number, or globally
/// stable device identity. Firmware topology, controller enumeration, or
/// connection changes can alter a Device Path between boots.
#[must_use]
pub fn device_path_fingerprint(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Hard Drive Media Device Path node fields, preserved in their firmware encoding.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HardDrivePathInfo {
    pub partition_number: u32,
    pub partition_start: u64,
    pub partition_size: u64,
    /// UEFI MBRType field: 1 = MBR, 2 = GPT; other values are preserved.
    pub partition_format: u8,
    /// UEFI SignatureType field: 0 = none, 1 = MBR signature, 2 = GUID.
    pub signature_type: u8,
    /// Raw 16-byte Signature field. Do not use it as sole authorization to write.
    pub signature: [u8; 16],
}

/// A validated, allocation-free summary of one firmware Device Path byte sequence.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DevicePathSummary {
    /// Number of ordinary nodes, excluding end-of-instance/end-entire nodes.
    pub node_count: u32,
    pub end_instance_count: u32,
    pub hard_drive_node_count: u32,
    /// Populated only when exactly one Hard Drive Media node was found.
    pub hard_drive: Option<HardDrivePathInfo>,
    pub fingerprint: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevicePathParseError {
    TruncatedHeader,
    NodeLengthTooSmall,
    NodeExceedsBuffer,
    InvalidEndNodeLength,
    InvalidEndSubtype,
    InvalidHardDriveNodeLength,
    MissingEndEntire,
    TrailingBytes,
}

/// Relationship result for an exact UEFI parent-path + Hard Drive Media node pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevicePathParentMatch {
    Match(HardDrivePathInfo),
    NotMatch,
    MultiInstanceUnsupported,
    InvalidParentPath(DevicePathParseError),
    InvalidChildPath(DevicePathParseError),
}

/// Parse a Device Path without allocation and without reading beyond the supplied bytes.
///
/// Unknown node types are skipped using the generic UEFI node length. End nodes and
/// Hard Drive Media nodes are validated explicitly. A complete path must terminate
/// with one End Entire node at the exact end of the input.
pub fn parse_device_path(bytes: &[u8]) -> Result<DevicePathSummary, DevicePathParseError> {
    let mut summary = DevicePathSummary {
        fingerprint: device_path_fingerprint(bytes),
        ..DevicePathSummary::default()
    };
    let mut offset = 0_usize;
    let mut found_end_entire = false;

    while offset < bytes.len() {
        let remaining = bytes.len() - offset;
        if remaining < 4 {
            return Err(DevicePathParseError::TruncatedHeader);
        }

        let node_type = bytes[offset];
        let node_sub_type = bytes[offset + 1];
        let node_length = usize::from(u16::from_le_bytes([bytes[offset + 2], bytes[offset + 3]]));

        if node_length < 4 {
            return Err(DevicePathParseError::NodeLengthTooSmall);
        }
        if node_length > remaining {
            return Err(DevicePathParseError::NodeExceedsBuffer);
        }

        if node_type == 0x7f {
            if node_length != 4 {
                return Err(DevicePathParseError::InvalidEndNodeLength);
            }

            match node_sub_type {
                0x01 => {
                    summary.end_instance_count = summary.end_instance_count.saturating_add(1);
                    offset += node_length;
                    continue;
                }
                0xff => {
                    offset += node_length;
                    if offset != bytes.len() {
                        return Err(DevicePathParseError::TrailingBytes);
                    }
                    found_end_entire = true;
                    break;
                }
                _ => return Err(DevicePathParseError::InvalidEndSubtype),
            }
        }

        summary.node_count = summary.node_count.saturating_add(1);

        if node_type == 0x04 && node_sub_type == 0x01 {
            // EFI_DEVICE_PATH_PROTOCOL + EFI_HARD_DRIVE_DEVICE_PATH is 42 bytes.
            if node_length != 42 {
                return Err(DevicePathParseError::InvalidHardDriveNodeLength);
            }

            let node = &bytes[offset..offset + node_length];
            let mut signature = [0_u8; 16];
            signature.copy_from_slice(&node[24..40]);
            let hard_drive = HardDrivePathInfo {
                partition_number: u32::from_le_bytes(node[4..8].try_into().expect("fixed slice")),
                partition_start: u64::from_le_bytes(node[8..16].try_into().expect("fixed slice")),
                partition_size: u64::from_le_bytes(node[16..24].try_into().expect("fixed slice")),
                signature,
                partition_format: node[40],
                signature_type: node[41],
            };

            summary.hard_drive_node_count = summary.hard_drive_node_count.saturating_add(1);
            if summary.hard_drive_node_count == 1 {
                summary.hard_drive = Some(hard_drive);
            } else {
                summary.hard_drive = None;
            }
        }

        offset += node_length;
    }

    if !found_end_entire {
        return Err(DevicePathParseError::MissingEndEntire);
    }

    Ok(summary)
}

/// Check the UEFI-defined parent Block I/O path -> partition Block I/O path relation.
///
/// UEFI specifies that a partition Block I/O handle's Device Path contains the
/// parent raw-device path with an additional Hard Drive Media node. This function
/// intentionally accepts only a single-instance path with exactly one appended
/// Hard Drive node; uncertain or more complex paths are not treated as a match.
#[must_use]
pub fn device_path_parent_match(parent_bytes: &[u8], child_bytes: &[u8]) -> DevicePathParentMatch {
    let parent = match parse_device_path(parent_bytes) {
        Ok(summary) => summary,
        Err(error) => return DevicePathParentMatch::InvalidParentPath(error),
    };
    let child = match parse_device_path(child_bytes) {
        Ok(summary) => summary,
        Err(error) => return DevicePathParentMatch::InvalidChildPath(error),
    };

    if parent.end_instance_count != 0 || child.end_instance_count != 0 {
        return DevicePathParentMatch::MultiInstanceUnsupported;
    }

    let Some(parent_content_length) = parent_bytes.len().checked_sub(4) else {
        return DevicePathParentMatch::NotMatch;
    };

    if parent.node_count == 0
        || child.node_count != parent.node_count.saturating_add(1)
        || child.hard_drive_node_count != 1
        || child_bytes.len() != parent_content_length + 42 + 4
        || parent_bytes[..parent_content_length] != child_bytes[..parent_content_length]
    {
        return DevicePathParentMatch::NotMatch;
    }

    let Some(hard_drive) = child.hard_drive else {
        return DevicePathParentMatch::NotMatch;
    };

    // Partition number zero denotes the raw medium/extended partition, not
    // a selectable logical partition for this parent-child relationship.
    if hard_drive.partition_number == 0 {
        return DevicePathParentMatch::NotMatch;
    }

    let hard_drive_offset = parent_content_length;
    if child_bytes[hard_drive_offset] != 0x04
        || child_bytes[hard_drive_offset + 1] != 0x01
        || usize::from(u16::from_le_bytes([
            child_bytes[hard_drive_offset + 2],
            child_bytes[hard_drive_offset + 3],
        ])) != 42
    {
        return DevicePathParentMatch::NotMatch;
    }

    DevicePathParentMatch::Match(hard_drive)
}

/// Result after considering all currently enumerated candidate parent handles.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum DevicePathParentResolution {
    #[default]
    NotFound,
    Unique(usize),
    Ambiguous(u32),
}

/// Allocation-free accumulator that fails closed when more than one candidate
/// has the exact parent-path relationship.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DevicePathParentResolver {
    match_count: u32,
    first_match_index: usize,
}

impl DevicePathParentResolver {
    /// Add one candidate parent handle. Its index is only the current enumeration
    /// ordinal and must never be persisted as device identity.
    pub fn observe(&mut self, index: usize, parent_bytes: &[u8], child_bytes: &[u8]) {
        if matches!(
            device_path_parent_match(parent_bytes, child_bytes),
            DevicePathParentMatch::Match(_)
        ) {
            self.match_count = self.match_count.saturating_add(1);
            if self.match_count == 1 {
                self.first_match_index = index;
            }
        }
    }

    #[must_use]
    pub const fn finish(&self) -> DevicePathParentResolution {
        match self.match_count {
            0 => DevicePathParentResolution::NotFound,
            1 => DevicePathParentResolution::Unique(self.first_match_index),
            count => DevicePathParentResolution::Ambiguous(count),
        }
    }
}

/// Counts the results of a single Block I/O inventory pass.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BlockInventorySummary {
    handles_seen: u64,
    metadata_available: u64,
    non_partition_handles: u64,
    logical_partition_handles: u64,
    media_present: u64,
    media_absent: u64,
    removable: u64,
    read_only: u64,
    device_paths_available: u64,
    device_paths_unavailable: u64,
}

impl BlockInventorySummary {
    /// Record whether a discovered Block I/O handle exposed a Device Path.
    pub fn observe_handle(&mut self, device_path_available: bool) {
        self.handles_seen = self.handles_seen.saturating_add(1);
        if device_path_available {
            self.device_paths_available = self.device_paths_available.saturating_add(1);
        } else {
            self.device_paths_unavailable = self.device_paths_unavailable.saturating_add(1);
        }
    }

    /// Record metadata copied from a successfully opened Block I/O protocol.
    pub fn observe_metadata(&mut self, metadata: &BlockDeviceMetadata) {
        self.metadata_available = self.metadata_available.saturating_add(1);

        if metadata.logical_partition {
            self.logical_partition_handles = self.logical_partition_handles.saturating_add(1);
        } else {
            self.non_partition_handles = self.non_partition_handles.saturating_add(1);
        }

        if metadata.media_present {
            self.media_present = self.media_present.saturating_add(1);
        } else {
            self.media_absent = self.media_absent.saturating_add(1);
        }
        if metadata.removable {
            self.removable = self.removable.saturating_add(1);
        }
        if metadata.read_only {
            self.read_only = self.read_only.saturating_add(1);
        }
    }

    #[must_use]
    pub const fn handles_seen(&self) -> u64 {
        self.handles_seen
    }
    #[must_use]
    pub const fn metadata_available(&self) -> u64 {
        self.metadata_available
    }
    #[must_use]
    pub const fn non_partition_handles(&self) -> u64 {
        self.non_partition_handles
    }
    #[must_use]
    pub const fn logical_partition_handles(&self) -> u64 {
        self.logical_partition_handles
    }
    #[must_use]
    pub const fn media_present(&self) -> u64 {
        self.media_present
    }
    #[must_use]
    pub const fn media_absent(&self) -> u64 {
        self.media_absent
    }
    #[must_use]
    pub const fn removable(&self) -> u64 {
        self.removable
    }
    #[must_use]
    pub const fn read_only(&self) -> u64 {
        self.read_only
    }
    #[must_use]
    pub const fn device_paths_available(&self) -> u64 {
        self.device_paths_available
    }
    #[must_use]
    pub const fn device_paths_unavailable(&self) -> u64 {
        self.device_paths_unavailable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_conventional_memory_from_reserved_and_mmio() {
        let mut summary = MemoryMapSummary::default();
        summary.observe(MemoryType::CONVENTIONAL, 100);
        summary.observe(MemoryType::BOOT_SERVICES_DATA, 10);
        summary.observe(MemoryType::RUNTIME_SERVICES_CODE, 5);
        summary.observe(MemoryType::MMIO, 7);
        summary.observe(MemoryType::RESERVED, 3);

        assert_eq!(summary.descriptor_count(), 5);
        assert_eq!(summary.mapped_pages(), 125);
        assert_eq!(summary.conventional_pages(), 100);
        assert_eq!(summary.conventional_bytes(), 409_600);
        assert_eq!(summary.boot_services_pages(), 10);
        assert_eq!(summary.runtime_services_pages(), 5);
        assert_eq!(summary.mmio_pages(), 7);
        assert_eq!(summary.other_pages(), 3);
    }

    #[test]
    fn unknown_firmware_memory_types_are_preserved_as_other() {
        let mut summary = MemoryMapSummary::default();
        summary.observe(MemoryType::custom(0x8000_0001), 11);
        assert_eq!(summary.other_pages(), 11);
        assert_eq!(summary.mapped_pages(), 11);
    }

    #[test]
    fn memory_counters_saturate_instead_of_wrapping() {
        let mut summary = MemoryMapSummary::default();
        summary.observe(MemoryType::CONVENTIONAL, u64::MAX);
        summary.observe(MemoryType::CONVENTIONAL, 1);
        assert_eq!(summary.conventional_pages(), u64::MAX);
        assert_eq!(summary.mapped_pages(), u64::MAX);
        assert_eq!(summary.conventional_bytes(), u64::MAX);
    }

    #[test]
    fn capacity_uses_inclusive_last_lba() {
        assert_eq!(
            calculate_media_capacity(true, 512, 2047),
            MediaCapacity::Bytes(1_048_576)
        );
    }

    #[test]
    fn absent_media_has_no_reported_capacity() {
        assert_eq!(
            calculate_media_capacity(false, 512, 2047),
            MediaCapacity::NoMedia
        );
    }

    #[test]
    fn invalid_geometry_and_overflow_are_rejected() {
        assert_eq!(
            calculate_media_capacity(true, 0, 0),
            MediaCapacity::InvalidGeometry
        );
        assert_eq!(
            calculate_media_capacity(true, 512, u64::MAX),
            MediaCapacity::InvalidGeometry
        );
        assert_eq!(
            calculate_media_capacity(true, u32::MAX, u64::MAX / 2),
            MediaCapacity::InvalidGeometry
        );
    }

    #[test]
    fn inventory_keeps_partitions_and_media_state_separate() {
        let whole_device =
            BlockDeviceMetadata::new(1, true, true, false, false, false, 512, 1, 2047);
        let partition = BlockDeviceMetadata::new(2, false, true, true, true, false, 4096, 0, 255);
        let empty_removable =
            BlockDeviceMetadata::new(3, true, false, false, false, false, 512, 1, 0);

        let mut summary = BlockInventorySummary::default();
        summary.observe_handle(true);
        summary.observe_metadata(&whole_device);
        summary.observe_handle(true);
        summary.observe_metadata(&partition);
        summary.observe_handle(false);
        summary.observe_metadata(&empty_removable);

        assert_eq!(summary.handles_seen(), 3);
        assert_eq!(summary.metadata_available(), 3);
        assert_eq!(summary.non_partition_handles(), 2);
        assert_eq!(summary.logical_partition_handles(), 1);
        assert_eq!(summary.media_present(), 2);
        assert_eq!(summary.media_absent(), 1);
        assert_eq!(summary.removable(), 2);
        assert_eq!(summary.read_only(), 1);
        assert_eq!(summary.device_paths_available(), 2);
        assert_eq!(summary.device_paths_unavailable(), 1);
        assert_eq!(empty_removable.capacity, MediaCapacity::NoMedia);
    }

    #[test]
    fn device_path_fingerprint_is_deterministic_and_content_sensitive() {
        let first = [1_u8, 2, 3, 4];
        let second = [1_u8, 2, 3, 5];
        assert_eq!(
            device_path_fingerprint(&first),
            device_path_fingerprint(&first)
        );
        assert_ne!(
            device_path_fingerprint(&first),
            device_path_fingerprint(&second)
        );
    }
    fn test_node(node_type: u8, sub_type: u8, payload: &[u8]) -> std::vec::Vec<u8> {
        let mut node = std::vec::Vec::new();
        node.push(node_type);
        node.push(sub_type);
        let length = u16::try_from(payload.len() + 4).unwrap();
        node.extend_from_slice(&length.to_le_bytes());
        node.extend_from_slice(payload);
        node
    }

    fn test_end(sub_type: u8) -> [u8; 4] {
        [0x7f, sub_type, 4, 0]
    }

    fn test_hard_drive_node(partition_number: u32, start: u64, size: u64) -> std::vec::Vec<u8> {
        let mut payload = std::vec::Vec::new();
        payload.extend_from_slice(&partition_number.to_le_bytes());
        payload.extend_from_slice(&start.to_le_bytes());
        payload.extend_from_slice(&size.to_le_bytes());
        payload.extend_from_slice(&[0x5a; 16]);
        payload.push(2); // GPT
        payload.push(2); // GUID signature
        test_node(0x04, 0x01, &payload)
    }

    fn test_parent_path() -> std::vec::Vec<u8> {
        let mut path = test_node(0x01, 0x01, &[0x02, 0x00]); // PCI function 0, device 2
        path.extend_from_slice(&test_end(0xff));
        path
    }

    #[test]
    fn device_path_parser_extracts_hard_drive_partition_fields() {
        let mut path = test_parent_path();
        path.pop();
        path.pop();
        path.pop();
        path.pop();
        path.extend_from_slice(&test_hard_drive_node(3, 2048, 4096));
        path.extend_from_slice(&test_end(0xff));

        let parsed = parse_device_path(&path).unwrap();
        assert_eq!(parsed.node_count, 2);
        assert_eq!(parsed.hard_drive_node_count, 1);
        assert_eq!(
            parsed.hard_drive,
            Some(HardDrivePathInfo {
                partition_number: 3,
                partition_start: 2048,
                partition_size: 4096,
                partition_format: 2,
                signature_type: 2,
                signature: [0x5a; 16],
            })
        );
    }

    #[test]
    fn device_path_parent_relationship_matches_exact_parent_prefix() {
        let parent = test_parent_path();
        let mut child = parent[..parent.len() - 4].to_vec();
        child.extend_from_slice(&test_hard_drive_node(1, 2048, 8192));
        child.extend_from_slice(&test_end(0xff));

        assert_eq!(
            device_path_parent_match(&parent, &child),
            DevicePathParentMatch::Match(HardDrivePathInfo {
                partition_number: 1,
                partition_start: 2048,
                partition_size: 8192,
                partition_format: 2,
                signature_type: 2,
                signature: [0x5a; 16],
            })
        );
    }

    #[test]
    fn device_path_parent_relationship_rejects_different_topology() {
        let parent = test_parent_path();
        let mut child = test_node(0x01, 0x01, &[0x03, 0x00]);
        child.extend_from_slice(&test_hard_drive_node(1, 2048, 8192));
        child.extend_from_slice(&test_end(0xff));

        assert_eq!(
            device_path_parent_match(&parent, &child),
            DevicePathParentMatch::NotMatch
        );
    }

    #[test]
    fn device_path_parent_relationship_rejects_raw_disk_node() {
        let parent = test_parent_path();
        let mut child = parent[..parent.len() - 4].to_vec();
        child.extend_from_slice(&test_hard_drive_node(0, 0, 0));
        child.extend_from_slice(&test_end(0xff));

        assert_eq!(
            device_path_parent_match(&parent, &child),
            DevicePathParentMatch::NotMatch
        );
    }

    #[test]
    fn device_path_parser_rejects_truncated_and_invalid_nodes() {
        assert_eq!(
            parse_device_path(&[0x01, 0x01, 0x04]),
            Err(DevicePathParseError::TruncatedHeader)
        );
        assert_eq!(
            parse_device_path(&[0x01, 0x01, 0x03, 0x00, 0x7f, 0xff, 0x04, 0x00]),
            Err(DevicePathParseError::NodeLengthTooSmall)
        );
        assert_eq!(
            parse_device_path(&[0x01, 0x01, 0x09, 0x00, 0x01, 0x02, 0x7f, 0xff]),
            Err(DevicePathParseError::NodeExceedsBuffer)
        );
        assert_eq!(
            parse_device_path(&[0x7f, 0xff, 0x05, 0x00, 0x00]),
            Err(DevicePathParseError::InvalidEndNodeLength)
        );
    }

    #[test]
    fn device_path_parser_requires_end_entire_and_rejects_trailing_data() {
        assert_eq!(
            parse_device_path(&test_node(0x01, 0x01, &[1, 2])),
            Err(DevicePathParseError::MissingEndEntire)
        );

        let mut path = test_node(0x01, 0x01, &[1, 2]);
        path.extend_from_slice(&test_end(0xff));
        path.push(0);
        assert_eq!(
            parse_device_path(&path),
            Err(DevicePathParseError::TrailingBytes)
        );
    }

    #[test]
    fn device_path_parent_relationship_rejects_multi_instance_paths() {
        let mut parent = test_parent_path();
        parent.splice(parent.len() - 4.., test_end(0x01));
        parent.extend_from_slice(&test_end(0xff));

        let mut child = parent[..parent.len() - 8].to_vec();
        child.extend_from_slice(&test_hard_drive_node(1, 2048, 8192));
        child.extend_from_slice(&test_end(0xff));

        assert_eq!(
            device_path_parent_match(&parent, &child),
            DevicePathParentMatch::MultiInstanceUnsupported
        );
    }

    #[test]
    fn device_path_parser_rejects_wrong_hard_drive_node_size() {
        let mut path = test_node(0x04, 0x01, &[0; 33]);
        path.extend_from_slice(&test_end(0xff));
        assert_eq!(
            parse_device_path(&path),
            Err(DevicePathParseError::InvalidHardDriveNodeLength)
        );
    }
    #[test]
    fn parent_resolver_requires_exactly_one_candidate() {
        let parent = test_parent_path();
        let mut child = parent[..parent.len() - 4].to_vec();
        child.extend_from_slice(&test_hard_drive_node(1, 2048, 8192));
        child.extend_from_slice(&test_end(0xff));

        let none = DevicePathParentResolver::default();
        assert_eq!(none.finish(), DevicePathParentResolution::NotFound);

        let mut one = DevicePathParentResolver::default();
        one.observe(7, &parent, &child);
        assert_eq!(one.finish(), DevicePathParentResolution::Unique(7));

        let mut duplicates = DevicePathParentResolver::default();
        duplicates.observe(2, &parent, &child);
        duplicates.observe(5, &parent, &child);
        assert_eq!(
            duplicates.finish(),
            DevicePathParentResolution::Ambiguous(2)
        );
    }
}
