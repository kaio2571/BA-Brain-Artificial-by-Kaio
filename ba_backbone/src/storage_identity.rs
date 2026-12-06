// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in, read-only GPT identity probe for UEFI Block I/O handles.
//!
//! This module is compiled only for UEFI builds with the gpt-probe feature.
//! The default Hardware Discovery path does not perform Block I/O reads.

use crate::device_identity::MAX_PARTITION_CANDIDATES;
use crate::gpt::{
    inspect_backup_gpt_header, inspect_primary_gpt_header, validate_backup_gpt,
    validate_primary_gpt, validate_protective_mbr, GptError, ProtectiveMbrError,
};
use core::ptr::NonNull;
use uefi::boot::{self, AllocateType, OpenProtocolAttributes, OpenProtocolParams};
use uefi::mem::memory_map::MemoryType;
use uefi::proto::media::block::BlockIO;
use uefi::{Handle, Status};

const UEFI_PAGE_SIZE: usize = 4096;
const MAX_SUPPORTED_BLOCK_SIZE: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GptProbeError {
    ProtocolOpen(Status),
    NullProtocol,
    LogicalPartitionHandle,
    UnsupportedBlockSize(u32),
    UnsupportedIoAlignment(u32),
    HeaderBufferAllocation(Status),
    HeaderRead(Status),
    InvalidPrimaryHeader(GptError),
    EntryArrayBufferAllocation(Status),
    EntryArrayRead(Status),
    InvalidPrimaryEntryArray(GptError),
    BackupHeaderBufferAllocation(Status),
    BackupHeaderRead(Status),
    InvalidBackupHeader(GptError),
    BackupArrayBufferAllocation(Status),
    BackupArrayRead(Status),
    InvalidBackupArray(GptError),
    ProtectiveMbrBufferAllocation(Status),
    ProtectiveMbrRead(Status),
    InvalidProtectiveMbr(ProtectiveMbrError),
    CorrelationOutputLengthMismatch,
    TooManyExpectedPartitionGuids,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GptDiskIdentity {
    pub disk_guid: [u8; 16],
    pub media_id: u32,
    pub logical_block_size: u32,
    pub last_lba: u64,
    pub used_partition_count: u32,
    pub partition_entry_array_crc32: u32,
    pub protective_mbr_validated: bool,
    pub backup_gpt_validated: bool,
    /// Some(true)/Some(false) when a child partition GUID was supplied.
    pub expected_partition_guid_matches: Option<bool>,
}

struct AlignedPages {
    pointer: NonNull<u8>,
    page_count: usize,
    length: usize,
}

impl AlignedPages {
    fn allocate(length: usize) -> Result<Self, Status> {
        if length == 0 {
            return Err(Status::INVALID_PARAMETER);
        }
        let page_count = length.div_ceil(UEFI_PAGE_SIZE);
        let pointer =
            boot::allocate_pages(AllocateType::AnyPages, MemoryType::LOADER_DATA, page_count)
                .map_err(|error| error.status())?;

        Ok(Self {
            pointer,
            page_count,
            length,
        })
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        // SAFETY: allocate_pages returns page-aligned writable pages. length
        // is no greater than page_count * UEFI_PAGE_SIZE and this owner is
        // the exclusive lifetime of the allocation.
        unsafe { core::slice::from_raw_parts_mut(self.pointer.as_ptr(), self.length) }
    }

    fn as_slice(&self) -> &[u8] {
        // SAFETY: the allocation remains alive and this region is within
        // page_count * UEFI_PAGE_SIZE.
        unsafe { core::slice::from_raw_parts(self.pointer.as_ptr(), self.length) }
    }
}

impl Drop for AlignedPages {
    fn drop(&mut self) {
        // SAFETY: pointer/page_count are exactly the allocation returned by
        // allocate_pages, and no borrowed slice can outlive this owner.
        let _ = unsafe { boot::free_pages(self.pointer, self.page_count) };
    }
}

/// Read and validate a primary GPT from one non-partition Block I/O handle.
///
/// This single-GUID convenience wrapper is used by small callers and tests.
/// Multi-partition discovery should use probe_primary_gpt_many so a disk is
/// read only once regardless of the number of partition handles.
pub fn probe_primary_gpt(
    handle: Handle,
    expected_partition_guid: Option<[u8; 16]>,
) -> Result<GptDiskIdentity, GptProbeError> {
    match expected_partition_guid {
        Some(guid) => {
            let mut correlations = [None; 1];
            let mut identity = probe_primary_gpt_many(handle, &[guid], &mut correlations)?;
            identity.expected_partition_guid_matches = correlations[0];
            Ok(identity)
        }
        None => {
            let mut correlations: [Option<bool>; 0] = [];
            probe_primary_gpt_many(handle, &[], &mut correlations)
        }
    }
}

/// Read and validate one parent disk's primary and backup GPT copies, then
/// correlate all supplied partition Device Path GUIDs against the validated
/// table in one pass.
///
/// The correlations slice must have exactly the same length as the GUID slice.
/// Results are committed only after primary and backup GPT validation both
/// succeed. A failure leaves every correlation as None, so callers cannot
/// accidentally consume partial primary-only evidence.
pub fn probe_primary_gpt_many(
    handle: Handle,
    expected_partition_guids: &[[u8; 16]],
    correlations: &mut [Option<bool>],
) -> Result<GptDiskIdentity, GptProbeError> {
    if correlations.len() != expected_partition_guids.len() {
        return Err(GptProbeError::CorrelationOutputLengthMismatch);
    }
    if expected_partition_guids.len() > MAX_PARTITION_CANDIDATES {
        return Err(GptProbeError::TooManyExpectedPartitionGuids);
    }
    correlations.fill(None);

    let params = OpenProtocolParams {
        handle,
        agent: boot::image_handle(),
        controller: None,
    };

    // SAFETY: GetProtocol is non-exclusive; this routine performs a bounded,
    // synchronous read sequence and does not connect/disconnect controllers,
    // register events, retain the interface or start asynchronous Block I/O.
    // It assumes no conflicting concurrent access or protocol reinstall while
    // this scoped reference exists. The firmware interface is used only here.
    let mut opened =
        unsafe { boot::open_protocol::<BlockIO>(params, OpenProtocolAttributes::GetProtocol) }
            .map_err(|error| GptProbeError::ProtocolOpen(error.status()))?;

    let block_io = opened.get_mut().ok_or(GptProbeError::NullProtocol)?;
    let (media_id, block_size, io_align, last_lba, logical_partition) = {
        let media = block_io.media();
        (
            media.media_id(),
            media.block_size(),
            media.io_align(),
            media.last_block(),
            media.is_logical_partition(),
        )
    };

    if logical_partition {
        return Err(GptProbeError::LogicalPartitionHandle);
    }

    // This first probe supports 512..=4096-byte power-of-two logical sectors.
    // AllocatePages is 4-KiB aligned, satisfying IoAlign values <= 4096.
    if !(512..=MAX_SUPPORTED_BLOCK_SIZE).contains(&block_size) || !block_size.is_power_of_two() {
        return Err(GptProbeError::UnsupportedBlockSize(block_size));
    }
    if io_align > 1 && (!io_align.is_power_of_two() || io_align > UEFI_PAGE_SIZE as u32) {
        return Err(GptProbeError::UnsupportedIoAlignment(io_align));
    }

    // LBA 0 must contain one valid Protective MBR. Hybrid layouts are rejected
    // until BACKBONE defines an explicit dual-map policy; no GPT identity is
    // accepted when the legacy and GPT partition maps conflict.
    let mut protective_mbr_buffer = AlignedPages::allocate(block_size as usize)
        .map_err(GptProbeError::ProtectiveMbrBufferAllocation)?;
    block_io
        .read_blocks(media_id, 0, protective_mbr_buffer.as_mut_slice())
        .map_err(|error| GptProbeError::ProtectiveMbrRead(error.status()))?;
    validate_protective_mbr(protective_mbr_buffer.as_slice(), block_size, last_lba)
        .map_err(GptProbeError::InvalidProtectiveMbr)?;
    drop(protective_mbr_buffer);

    let mut header_buffer = AlignedPages::allocate(block_size as usize)
        .map_err(GptProbeError::HeaderBufferAllocation)?;

    // Firmware metadata flags may be stale until a block operation occurs.
    // ReadBlocks status is the authority for this bounded read attempt.
    block_io
        .read_blocks(media_id, 1, header_buffer.as_mut_slice())
        .map_err(|error| GptProbeError::HeaderRead(error.status()))?;

    let request = inspect_primary_gpt_header(header_buffer.as_slice(), block_size, last_lba)
        .map_err(GptProbeError::InvalidPrimaryHeader)?;

    let mut array_buffer = AlignedPages::allocate(request.read_bytes)
        .map_err(GptProbeError::EntryArrayBufferAllocation)?;
    block_io
        .read_blocks(
            media_id,
            request.header.partition_entry_lba,
            array_buffer.as_mut_slice(),
        )
        .map_err(|error| GptProbeError::EntryArrayRead(error.status()))?;

    let exact_entry_array = &array_buffer.as_slice()[..request.array_bytes];
    let table = validate_primary_gpt(
        header_buffer.as_slice(),
        exact_entry_array,
        block_size,
        last_lba,
    )
    .map_err(GptProbeError::InvalidPrimaryEntryArray)?;

    // Stage all partition correlations. Do not publish these until the backup
    // GPT has also validated and agrees exactly with the primary copy.
    let mut staged_correlations = [None; MAX_PARTITION_CANDIDATES];
    for (index, guid) in expected_partition_guids.iter().enumerate() {
        staged_correlations[index] = Some(table.find_partition_by_unique_guid(guid).is_some());
    }

    let mut backup_header_buffer = AlignedPages::allocate(block_size as usize)
        .map_err(GptProbeError::BackupHeaderBufferAllocation)?;
    block_io
        .read_blocks(media_id, last_lba, backup_header_buffer.as_mut_slice())
        .map_err(|error| GptProbeError::BackupHeaderRead(error.status()))?;

    let backup_request =
        inspect_backup_gpt_header(backup_header_buffer.as_slice(), block_size, last_lba)
            .map_err(GptProbeError::InvalidBackupHeader)?;

    let mut backup_array_buffer = AlignedPages::allocate(backup_request.read_bytes)
        .map_err(GptProbeError::BackupArrayBufferAllocation)?;
    block_io
        .read_blocks(
            media_id,
            backup_request.header.partition_entry_lba,
            backup_array_buffer.as_mut_slice(),
        )
        .map_err(|error| GptProbeError::BackupArrayRead(error.status()))?;

    validate_backup_gpt(
        backup_header_buffer.as_slice(),
        &backup_array_buffer.as_slice()[..backup_request.array_bytes],
        block_size,
        last_lba,
        &table,
    )
    .map_err(GptProbeError::InvalidBackupArray)?;

    correlations.copy_from_slice(&staged_correlations[..expected_partition_guids.len()]);

    Ok(GptDiskIdentity {
        disk_guid: table.summary.header.disk_guid,
        media_id,
        logical_block_size: block_size,
        last_lba,
        used_partition_count: table.summary.used_partition_count,
        partition_entry_array_crc32: table.summary.header.partition_entry_array_crc32,
        protective_mbr_validated: true,
        backup_gpt_validated: true,
        expected_partition_guid_matches: None,
    })
}

/// Fixed GPT Disk GUID used only by the disposable QEMU integration fixture.
#[cfg(all(feature = "gpt-probe", feature = "qemu-smoke"))]
pub const QEMU_TEST_DISK_GUID: [u8; 16] = [
    0x40, 0x30, 0x20, 0x10, 0x60, 0x50, 0x80, 0x70, 0x90, 0xa0, 0xb0, 0xc0, 0xd0, 0xe0, 0xf0, 0x00,
];

/// Disk GUID for the QEMU fixture that deliberately shares the primary test
/// partition GUID while using a different Disk GUID.
#[cfg(all(feature = "gpt-probe", feature = "qemu-smoke"))]
pub const QEMU_TEST_PARTITION_CLONE_DISK_GUID: [u8; 16] = [
    0x80, 0x70, 0x60, 0x50, 0xa0, 0x90, 0xc0, 0xb0, 0xd0, 0xe0, 0xf0, 0x00, 0x10, 0x20, 0x30, 0x40,
];
