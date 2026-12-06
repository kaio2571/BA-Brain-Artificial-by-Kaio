// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Pure, allocation-free GPT validation.
//!
//! This module parses caller-supplied firmware blocks. It performs no I/O and
//! never repairs or modifies partition metadata.

pub const GPT_HEADER_MIN_SIZE: usize = 92;
pub const GPT_PARTITION_ENTRY_MIN_SIZE: u32 = 128;
pub const GPT_MIN_ENTRY_ARRAY_BYTES: usize = 16_384;
/// Conservative resource ceiling for the first BACKBONE parser implementation.
pub const GPT_MAX_ENTRY_ARRAY_BYTES: usize = 1_048_576;
pub const GPT_MAX_PARTITION_ENTRIES: u32 = 256;

const GPT_SIGNATURE: &[u8; 8] = b"EFI PART";
const GPT_REVISION_1_0: u32 = 0x0001_0000;
const ZERO_GUID: [u8; 16] = [0; 16];

/// Fixed size of the legacy MBR header/partition-record area at the start of LBA 0.
pub const PROTECTIVE_MBR_SIZE: usize = 512;
const PROTECTIVE_MBR_PARTITION_TABLE_OFFSET: usize = 446;
const PROTECTIVE_MBR_PARTITION_ENTRY_SIZE: usize = 16;
const PROTECTIVE_MBR_SIGNATURE: [u8; 2] = [0x55, 0xaa];
const PROTECTIVE_MBR_TYPE: u8 = 0xee;

/// Structural failure while validating an LBA 0 Protective MBR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectiveMbrError {
    InvalidBlockSize,
    WrongBlockLength,
    MissingSignature,
    ReservedFieldNonZero,
    ReservedBlockTailNonZero,
    MissingProtectiveEntry,
    MultipleProtectiveEntries,
    HybridMbr,
    InvalidStartingChs,
    InvalidStartingLba,
    InvalidSizeInLba,
}

/// Validated summary of the single GPT-protective MBR entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtectiveMbrSummary {
    pub partition_record_index: u8,
    pub starting_lba: u32,
    pub size_in_lba: u32,
}

/// Validate the LBA 0 Protective MBR associated with a GPT disk.
///
/// UEFI GPT requires one 0xEE record starting at LBA 1 and spanning the disk
/// after LBA 0, with the remaining three MBR records zero. This implementation
/// rejects hybrid MBR/GPT layouts rather than guessing which partition map an
/// installer should honor. UEFI explicitly says the BootIndicator is ignored
/// by UEFI implementations, so this validator does not use that byte as
/// identity or authorization evidence.
pub fn validate_protective_mbr(
    block: &[u8],
    logical_block_size: u32,
    last_lba: u64,
) -> Result<ProtectiveMbrSummary, ProtectiveMbrError> {
    let block_size =
        usize::try_from(logical_block_size).map_err(|_| ProtectiveMbrError::InvalidBlockSize)?;
    if block_size < PROTECTIVE_MBR_SIZE {
        return Err(ProtectiveMbrError::InvalidBlockSize);
    }
    if block.len() != block_size {
        return Err(ProtectiveMbrError::WrongBlockLength);
    }
    if last_lba < 1 {
        return Err(ProtectiveMbrError::InvalidSizeInLba);
    }
    if block[510..512] != PROTECTIVE_MBR_SIGNATURE {
        return Err(ProtectiveMbrError::MissingSignature);
    }
    if block[440..446].iter().any(|byte| *byte != 0) {
        return Err(ProtectiveMbrError::ReservedFieldNonZero);
    }
    if block[PROTECTIVE_MBR_SIZE..].iter().any(|byte| *byte != 0) {
        return Err(ProtectiveMbrError::ReservedBlockTailNonZero);
    }

    let mut protective_record: Option<(usize, u32, u32)> = None;
    let mut non_protective_records = 0_u32;

    for index in 0..4 {
        let offset =
            PROTECTIVE_MBR_PARTITION_TABLE_OFFSET + index * PROTECTIVE_MBR_PARTITION_ENTRY_SIZE;
        let record = &block[offset..offset + PROTECTIVE_MBR_PARTITION_ENTRY_SIZE];

        if record.iter().all(|byte| *byte == 0) {
            continue;
        }

        if record[4] == PROTECTIVE_MBR_TYPE {
            if protective_record.is_some() {
                return Err(ProtectiveMbrError::MultipleProtectiveEntries);
            }

            let starting_lba = u32::from_le_bytes(
                record[8..12]
                    .try_into()
                    .map_err(|_| ProtectiveMbrError::InvalidStartingLba)?,
            );
            let size_in_lba = u32::from_le_bytes(
                record[12..16]
                    .try_into()
                    .map_err(|_| ProtectiveMbrError::InvalidSizeInLba)?,
            );
            protective_record = Some((index, starting_lba, size_in_lba));
        } else {
            non_protective_records = non_protective_records.saturating_add(1);
        }
    }

    let Some((record_index, starting_lba, size_in_lba)) = protective_record else {
        return Err(ProtectiveMbrError::MissingProtectiveEntry);
    };

    if non_protective_records > 0 {
        return Err(ProtectiveMbrError::HybridMbr);
    }

    let record_offset =
        PROTECTIVE_MBR_PARTITION_TABLE_OFFSET + record_index * PROTECTIVE_MBR_PARTITION_ENTRY_SIZE;
    let record = &block[record_offset..record_offset + PROTECTIVE_MBR_PARTITION_ENTRY_SIZE];
    if record[1..4] != [0x00, 0x02, 0x00] {
        return Err(ProtectiveMbrError::InvalidStartingChs);
    }
    if starting_lba != 1 {
        return Err(ProtectiveMbrError::InvalidStartingLba);
    }

    let expected_size = last_lba.min(u64::from(u32::MAX)) as u32;
    if size_in_lba != expected_size {
        return Err(ProtectiveMbrError::InvalidSizeInLba);
    }

    Ok(ProtectiveMbrSummary {
        partition_record_index: record_index as u8,
        starting_lba,
        size_in_lba,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GptRole {
    Primary,
    Backup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GptError {
    InvalidBlockSize,
    WrongHeaderBlockLength,
    InvalidSignature,
    UnsupportedRevision,
    InvalidHeaderSize,
    HeaderReservedFieldNonZero,
    HeaderPaddingNonZero,
    HeaderCrcMismatch,
    UnexpectedMyLba,
    InvalidAlternateLba,
    InvalidUsableLbaRange,
    ZeroDiskGuid,
    ZeroPartitionEntryLba,
    ZeroPartitionEntryCount,
    TooManyPartitionEntries,
    InvalidPartitionEntrySize,
    PartitionEntryArrayTooSmall,
    PartitionEntryArrayTooLarge,
    PartitionEntryArrayLengthOverflow,
    WrongPartitionEntryArrayLength,
    PartitionEntryArrayOutOfBounds,
    PartitionEntryArrayOverlapsUsableRange,
    PartitionEntryArrayCrcMismatch,
    UnusedEntryContainsNonZeroData,
    ZeroUniquePartitionGuid,
    DuplicateUniquePartitionGuid,
    InvalidPartitionRange,
    PartitionOutsideUsableRange,
    OverlappingPartitions,
    PartitionReservedBytesNonZero,
    PartitionNotFound,
    BackupHeaderMismatch,
    BackupArrayMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GptHeader {
    pub revision: u32,
    pub header_size: u32,
    pub my_lba: u64,
    pub alternate_lba: u64,
    pub first_usable_lba: u64,
    pub last_usable_lba: u64,
    /// Raw on-disk EFI_GUID byte representation. Do not stringify by assuming
    /// network byte order; UEFI GUID fields have mixed-endian semantics.
    pub disk_guid: [u8; 16],
    pub partition_entry_lba: u64,
    pub number_of_partition_entries: u32,
    pub size_of_partition_entry: u32,
    pub partition_entry_array_crc32: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GptPartition {
    pub partition_type_guid: [u8; 16],
    pub unique_partition_guid: [u8; 16],
    pub starting_lba: u64,
    pub ending_lba: u64,
    pub attributes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GptValidationSummary {
    pub header: GptHeader,
    pub used_partition_count: u32,
    pub partition_entry_array_bytes: usize,
    pub partition_entry_array_blocks: u64,
}

/// Validated GPT header and its already-checked partition-entry array.
///
/// The slice is borrowed from the caller; validation does not allocate or copy
/// the entry array. Methods may safely inspect entries because the constructor
/// validates all entries, ranges, overlaps and duplicate unique GUIDs first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GptValidatedTable<'a> {
    pub summary: GptValidationSummary,
    entry_array: &'a [u8],
}

impl<'a> GptValidatedTable<'a> {
    /// Find one partition by its raw UEFI UniquePartitionGUID bytes.
    #[must_use]
    pub fn find_partition_by_unique_guid(&self, guid: &[u8; 16]) -> Option<GptPartition> {
        let entry_size = self.summary.header.size_of_partition_entry as usize;
        let entry_count = self.summary.header.number_of_partition_entries as usize;

        for index in 0..entry_count {
            let start = index * entry_size;
            let entry = &self.entry_array[start..start + entry_size];
            if entry[..16] == ZERO_GUID {
                continue;
            }

            let unique_guid: [u8; 16] = entry[16..32].try_into().ok()?;
            if &unique_guid == guid {
                return Some(read_partition_entry(entry));
            }
        }
        None
    }

    /// Iterate over used entries without allocating.
    pub fn partitions(&self) -> GptPartitionIterator<'a> {
        GptPartitionIterator {
            entry_array: self.entry_array,
            entry_size: self.summary.header.size_of_partition_entry as usize,
            next_index: 0,
            entry_count: self.summary.header.number_of_partition_entries as usize,
        }
    }
}

pub struct GptPartitionIterator<'a> {
    entry_array: &'a [u8],
    entry_size: usize,
    next_index: usize,
    entry_count: usize,
}

impl Iterator for GptPartitionIterator<'_> {
    type Item = GptPartition;

    fn next(&mut self) -> Option<Self::Item> {
        while self.next_index < self.entry_count {
            let index = self.next_index;
            self.next_index += 1;

            let start = index.checked_mul(self.entry_size)?;
            let end = start.checked_add(self.entry_size)?;
            let entry = self.entry_array.get(start..end)?;
            if entry[..16] != ZERO_GUID {
                return Some(read_partition_entry(entry));
            }
        }
        None
    }
}

/// CRC-32/ISO-HDLC (reflected polynomial 0xEDB88320), used by the UEFI GPT.
#[must_use]
pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = 0_u32.wrapping_sub(crc & 1);
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// Bounded array location and byte geometry derived from a validated primary header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GptArrayRequest {
    pub header: GptHeader,
    /// Exact byte length covered by the entry-array CRC.
    pub array_bytes: usize,
    /// Length rounded to whole logical blocks for UEFI ReadBlocks.
    pub read_bytes: usize,
    pub array_blocks: u64,
}

/// Validate a primary GPT header at LBA 1 and derive a safe, bounded entry-array read.
///
/// This function inspects only the supplied header block. It performs no media I/O.
/// Its result is suitable for sizing a correctly aligned caller-owned read buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GptHeaderRole {
    Primary,
    Backup,
}

pub fn inspect_primary_gpt_header(
    header_block: &[u8],
    logical_block_size: u32,
    last_lba: u64,
) -> Result<GptArrayRequest, GptError> {
    inspect_gpt_header(
        header_block,
        logical_block_size,
        last_lba,
        GptHeaderRole::Primary,
    )
}

pub fn inspect_backup_gpt_header(
    header_block: &[u8],
    logical_block_size: u32,
    last_lba: u64,
) -> Result<GptArrayRequest, GptError> {
    inspect_gpt_header(
        header_block,
        logical_block_size,
        last_lba,
        GptHeaderRole::Backup,
    )
}

fn inspect_gpt_header(
    header_block: &[u8],
    logical_block_size: u32,
    last_lba: u64,
    role: GptHeaderRole,
) -> Result<GptArrayRequest, GptError> {
    let block_size = usize::try_from(logical_block_size).map_err(|_| GptError::InvalidBlockSize)?;
    if block_size < GPT_HEADER_MIN_SIZE {
        return Err(GptError::InvalidBlockSize);
    }
    if header_block.len() != block_size {
        return Err(GptError::WrongHeaderBlockLength);
    }
    if last_lba < 2 {
        return Err(GptError::InvalidAlternateLba);
    }
    if &header_block[..8] != GPT_SIGNATURE {
        return Err(GptError::InvalidSignature);
    }

    let revision = read_u32(header_block, 8)?;
    if revision != GPT_REVISION_1_0 {
        return Err(GptError::UnsupportedRevision);
    }
    let header_size = read_u32(header_block, 12)?;
    let header_size_usize =
        usize::try_from(header_size).map_err(|_| GptError::InvalidHeaderSize)?;
    if !(GPT_HEADER_MIN_SIZE..=block_size).contains(&header_size_usize) {
        return Err(GptError::InvalidHeaderSize);
    }
    if read_u32(header_block, 20)? != 0 {
        return Err(GptError::HeaderReservedFieldNonZero);
    }
    if header_block[header_size_usize..]
        .iter()
        .any(|byte| *byte != 0)
    {
        return Err(GptError::HeaderPaddingNonZero);
    }

    let stored_header_crc = read_u32(header_block, 16)?;
    if crc32_with_zeroed_range(&header_block[..header_size_usize], 16..20) != stored_header_crc {
        return Err(GptError::HeaderCrcMismatch);
    }

    let my_lba = read_u64(header_block, 24)?;
    let alternate_lba = read_u64(header_block, 32)?;
    let first_usable_lba = read_u64(header_block, 40)?;
    let last_usable_lba = read_u64(header_block, 48)?;
    let disk_guid: [u8; 16] = header_block[56..72]
        .try_into()
        .map_err(|_| GptError::InvalidHeaderSize)?;
    let partition_entry_lba = read_u64(header_block, 72)?;
    let number_of_partition_entries = read_u32(header_block, 80)?;
    let size_of_partition_entry = read_u32(header_block, 84)?;
    let partition_entry_array_crc32 = read_u32(header_block, 88)?;

    let expected_my_lba = match role {
        GptHeaderRole::Primary => 1,
        GptHeaderRole::Backup => last_lba,
    };
    let expected_alternate_lba = match role {
        GptHeaderRole::Primary => last_lba,
        GptHeaderRole::Backup => 1,
    };
    if my_lba != expected_my_lba {
        return Err(GptError::UnexpectedMyLba);
    }
    if alternate_lba != expected_alternate_lba || alternate_lba == my_lba {
        return Err(GptError::InvalidAlternateLba);
    }
    if first_usable_lba <= 1 || first_usable_lba > last_usable_lba || last_usable_lba >= last_lba {
        return Err(GptError::InvalidUsableLbaRange);
    }
    if disk_guid == ZERO_GUID {
        return Err(GptError::ZeroDiskGuid);
    }
    match role {
        GptHeaderRole::Primary if partition_entry_lba <= my_lba => {
            return Err(GptError::ZeroPartitionEntryLba);
        }
        GptHeaderRole::Backup if partition_entry_lba <= last_usable_lba => {
            return Err(GptError::PartitionEntryArrayOverlapsUsableRange);
        }
        _ => {}
    }
    if number_of_partition_entries == 0 {
        return Err(GptError::ZeroPartitionEntryCount);
    }
    if number_of_partition_entries > GPT_MAX_PARTITION_ENTRIES {
        return Err(GptError::TooManyPartitionEntries);
    }
    if size_of_partition_entry < GPT_PARTITION_ENTRY_MIN_SIZE
        || size_of_partition_entry % GPT_PARTITION_ENTRY_MIN_SIZE != 0
        || !(size_of_partition_entry / GPT_PARTITION_ENTRY_MIN_SIZE).is_power_of_two()
    {
        return Err(GptError::InvalidPartitionEntrySize);
    }

    let array_bytes_u64 = u64::from(number_of_partition_entries)
        .checked_mul(u64::from(size_of_partition_entry))
        .ok_or(GptError::PartitionEntryArrayLengthOverflow)?;
    let array_bytes = usize::try_from(array_bytes_u64)
        .map_err(|_| GptError::PartitionEntryArrayLengthOverflow)?;
    if array_bytes < GPT_MIN_ENTRY_ARRAY_BYTES {
        return Err(GptError::PartitionEntryArrayTooSmall);
    }
    if array_bytes > GPT_MAX_ENTRY_ARRAY_BYTES {
        return Err(GptError::PartitionEntryArrayTooLarge);
    }

    let block_size_u64 = u64::from(logical_block_size);
    let array_blocks = array_bytes_u64
        .checked_add(block_size_u64 - 1)
        .ok_or(GptError::PartitionEntryArrayLengthOverflow)?
        / block_size_u64;
    let read_bytes_u64 = array_blocks
        .checked_mul(block_size_u64)
        .ok_or(GptError::PartitionEntryArrayLengthOverflow)?;
    let read_bytes =
        usize::try_from(read_bytes_u64).map_err(|_| GptError::PartitionEntryArrayLengthOverflow)?;
    let array_end_exclusive = partition_entry_lba
        .checked_add(array_blocks)
        .ok_or(GptError::PartitionEntryArrayOutOfBounds)?;

    if array_end_exclusive == 0 {
        return Err(GptError::PartitionEntryArrayOutOfBounds);
    }
    match role {
        GptHeaderRole::Primary if array_end_exclusive > first_usable_lba => {
            return Err(GptError::PartitionEntryArrayOverlapsUsableRange);
        }
        GptHeaderRole::Backup if array_end_exclusive > my_lba => {
            return Err(GptError::PartitionEntryArrayOutOfBounds);
        }
        _ => {}
    }
    if array_end_exclusive - 1 > last_lba {
        return Err(GptError::PartitionEntryArrayOutOfBounds);
    }

    Ok(GptArrayRequest {
        header: GptHeader {
            revision,
            header_size,
            my_lba,
            alternate_lba,
            first_usable_lba,
            last_usable_lba,
            disk_guid,
            partition_entry_lba,
            number_of_partition_entries,
            size_of_partition_entry,
            partition_entry_array_crc32,
        },
        array_bytes,
        read_bytes,
        array_blocks,
    })
}

/// Validate a primary GPT from one logical block containing the header and the
/// exact byte sequence of its partition-entry array.
///
/// The caller is responsible for obtaining the two buffers from the device.
/// This function performs no Block I/O. It accepts only the primary header at
/// LBA 1 and applies explicit resource ceilings before iterating entries.
pub fn validate_primary_gpt<'a>(
    header_block: &'a [u8],
    entry_array: &'a [u8],
    logical_block_size: u32,
    last_lba: u64,
) -> Result<GptValidatedTable<'a>, GptError> {
    let block_size = usize::try_from(logical_block_size).map_err(|_| GptError::InvalidBlockSize)?;
    if block_size < GPT_HEADER_MIN_SIZE {
        return Err(GptError::InvalidBlockSize);
    }
    if header_block.len() != block_size {
        return Err(GptError::WrongHeaderBlockLength);
    }
    if last_lba < 2 {
        return Err(GptError::InvalidAlternateLba);
    }
    if &header_block[..8] != GPT_SIGNATURE {
        return Err(GptError::InvalidSignature);
    }

    let revision = read_u32(header_block, 8)?;
    if revision != GPT_REVISION_1_0 {
        return Err(GptError::UnsupportedRevision);
    }

    let header_size = read_u32(header_block, 12)?;
    let header_size_usize =
        usize::try_from(header_size).map_err(|_| GptError::InvalidHeaderSize)?;
    if !(GPT_HEADER_MIN_SIZE..=block_size).contains(&header_size_usize) {
        return Err(GptError::InvalidHeaderSize);
    }

    if read_u32(header_block, 20)? != 0 {
        return Err(GptError::HeaderReservedFieldNonZero);
    }
    if header_block[header_size_usize..]
        .iter()
        .any(|byte| *byte != 0)
    {
        return Err(GptError::HeaderPaddingNonZero);
    }

    let stored_header_crc = read_u32(header_block, 16)?;
    if crc32_with_zeroed_range(&header_block[..header_size_usize], 16..20) != stored_header_crc {
        return Err(GptError::HeaderCrcMismatch);
    }

    let my_lba = read_u64(header_block, 24)?;
    let alternate_lba = read_u64(header_block, 32)?;
    let first_usable_lba = read_u64(header_block, 40)?;
    let last_usable_lba = read_u64(header_block, 48)?;
    let disk_guid: [u8; 16] = header_block[56..72]
        .try_into()
        .map_err(|_| GptError::InvalidHeaderSize)?;
    let partition_entry_lba = read_u64(header_block, 72)?;
    let number_of_partition_entries = read_u32(header_block, 80)?;
    let size_of_partition_entry = read_u32(header_block, 84)?;
    let partition_entry_array_crc32 = read_u32(header_block, 88)?;

    if my_lba != 1 {
        return Err(GptError::UnexpectedMyLba);
    }
    if alternate_lba != last_lba || alternate_lba == my_lba {
        return Err(GptError::InvalidAlternateLba);
    }
    if first_usable_lba <= my_lba
        || first_usable_lba > last_usable_lba
        || last_usable_lba >= last_lba
    {
        return Err(GptError::InvalidUsableLbaRange);
    }
    if disk_guid == ZERO_GUID {
        return Err(GptError::ZeroDiskGuid);
    }
    if partition_entry_lba <= my_lba {
        return Err(GptError::ZeroPartitionEntryLba);
    }
    if number_of_partition_entries == 0 {
        return Err(GptError::ZeroPartitionEntryCount);
    }
    if number_of_partition_entries > GPT_MAX_PARTITION_ENTRIES {
        return Err(GptError::TooManyPartitionEntries);
    }
    if size_of_partition_entry < GPT_PARTITION_ENTRY_MIN_SIZE
        || size_of_partition_entry % GPT_PARTITION_ENTRY_MIN_SIZE != 0
        || !(size_of_partition_entry / GPT_PARTITION_ENTRY_MIN_SIZE).is_power_of_two()
    {
        return Err(GptError::InvalidPartitionEntrySize);
    }

    let expected_array_bytes_u64 = u64::from(number_of_partition_entries)
        .checked_mul(u64::from(size_of_partition_entry))
        .ok_or(GptError::PartitionEntryArrayLengthOverflow)?;
    let expected_array_bytes = usize::try_from(expected_array_bytes_u64)
        .map_err(|_| GptError::PartitionEntryArrayLengthOverflow)?;

    if expected_array_bytes < GPT_MIN_ENTRY_ARRAY_BYTES {
        return Err(GptError::PartitionEntryArrayTooSmall);
    }
    if expected_array_bytes > GPT_MAX_ENTRY_ARRAY_BYTES {
        return Err(GptError::PartitionEntryArrayTooLarge);
    }
    if entry_array.len() != expected_array_bytes {
        return Err(GptError::WrongPartitionEntryArrayLength);
    }

    let block_size_u64 = u64::from(logical_block_size);
    let array_blocks = expected_array_bytes_u64
        .checked_add(block_size_u64 - 1)
        .ok_or(GptError::PartitionEntryArrayLengthOverflow)?
        / block_size_u64;
    let array_end_exclusive = partition_entry_lba
        .checked_add(array_blocks)
        .ok_or(GptError::PartitionEntryArrayOutOfBounds)?;

    // The primary array must be after the primary header and before FirstUsableLBA.
    if array_end_exclusive > first_usable_lba || array_end_exclusive == 0 {
        return Err(GptError::PartitionEntryArrayOverlapsUsableRange);
    }
    if array_end_exclusive - 1 > last_lba {
        return Err(GptError::PartitionEntryArrayOutOfBounds);
    }

    if crc32_ieee(entry_array) != partition_entry_array_crc32 {
        return Err(GptError::PartitionEntryArrayCrcMismatch);
    }

    let entry_size = size_of_partition_entry as usize;
    let entry_count = number_of_partition_entries as usize;
    let mut used_partition_count = 0_u32;

    for index in 0..entry_count {
        let start = index * entry_size;
        let entry = &entry_array[start..start + entry_size];
        if entry[..16] == ZERO_GUID {
            if entry.iter().any(|byte| *byte != 0) {
                return Err(GptError::UnusedEntryContainsNonZeroData);
            }
            continue;
        }

        let partition = read_partition_entry(entry);
        if partition.unique_partition_guid == ZERO_GUID {
            return Err(GptError::ZeroUniquePartitionGuid);
        }
        if partition.starting_lba > partition.ending_lba {
            return Err(GptError::InvalidPartitionRange);
        }
        if partition.starting_lba < first_usable_lba || partition.ending_lba > last_usable_lba {
            return Err(GptError::PartitionOutsideUsableRange);
        }
        if entry[GPT_PARTITION_ENTRY_MIN_SIZE as usize..]
            .iter()
            .any(|byte| *byte != 0)
        {
            return Err(GptError::PartitionReservedBytesNonZero);
        }

        // The first implementation caps the entry count at 256, making this
        // allocation-free uniqueness/overlap check bounded and deterministic.
        for previous_index in 0..index {
            let previous_start = previous_index * entry_size;
            let previous = &entry_array[previous_start..previous_start + entry_size];
            if previous[..16] == ZERO_GUID {
                continue;
            }

            let previous_guid = &previous[16..32];
            if previous_guid == partition.unique_partition_guid {
                return Err(GptError::DuplicateUniquePartitionGuid);
            }

            let previous_start_lba = read_u64(previous, 32)?;
            let previous_end_lba = read_u64(previous, 40)?;
            if previous_start_lba <= partition.ending_lba
                && partition.starting_lba <= previous_end_lba
            {
                return Err(GptError::OverlappingPartitions);
            }
        }

        used_partition_count = used_partition_count.saturating_add(1);
    }

    let header = GptHeader {
        revision,
        header_size,
        my_lba,
        alternate_lba,
        first_usable_lba,
        last_usable_lba,
        disk_guid,
        partition_entry_lba,
        number_of_partition_entries,
        size_of_partition_entry,
        partition_entry_array_crc32,
    };

    Ok(GptValidatedTable {
        summary: GptValidationSummary {
            header,
            used_partition_count,
            partition_entry_array_bytes: expected_array_bytes,
            partition_entry_array_blocks: array_blocks,
        },
        entry_array,
    })
}

/// Validate the backup GPT header and array against a previously validated primary.
///
/// The backup header must reside at LastLBA, point back to LBA 1, share the disk
/// GUID and usable range, and describe an entry array byte-for-byte identical
/// to the primary array. No media I/O is performed by this function.
pub fn validate_backup_gpt(
    header_block: &[u8],
    entry_array: &[u8],
    logical_block_size: u32,
    last_lba: u64,
    primary: &GptValidatedTable<'_>,
) -> Result<GptHeader, GptError> {
    let request = inspect_backup_gpt_header(header_block, logical_block_size, last_lba)?;
    let primary_header = primary.summary.header;
    let backup_header = request.header;

    if backup_header.revision != primary_header.revision
        || backup_header.header_size != primary_header.header_size
        || backup_header.first_usable_lba != primary_header.first_usable_lba
        || backup_header.last_usable_lba != primary_header.last_usable_lba
        || backup_header.disk_guid != primary_header.disk_guid
        || backup_header.number_of_partition_entries != primary_header.number_of_partition_entries
        || backup_header.size_of_partition_entry != primary_header.size_of_partition_entry
        || backup_header.partition_entry_array_crc32 != primary_header.partition_entry_array_crc32
    {
        return Err(GptError::BackupHeaderMismatch);
    }

    if entry_array.len() != request.array_bytes {
        return Err(GptError::WrongPartitionEntryArrayLength);
    }
    if crc32_ieee(entry_array) != backup_header.partition_entry_array_crc32 {
        return Err(GptError::PartitionEntryArrayCrcMismatch);
    }
    if entry_array != primary.entry_array {
        return Err(GptError::BackupArrayMismatch);
    }

    Ok(backup_header)
}

fn read_partition_entry(entry: &[u8]) -> GptPartition {
    GptPartition {
        partition_type_guid: entry[0..16].try_into().expect("validated GPT entry slice"),
        unique_partition_guid: entry[16..32].try_into().expect("validated GPT entry slice"),
        starting_lba: u64::from_le_bytes(
            entry[32..40].try_into().expect("validated GPT entry slice"),
        ),
        ending_lba: u64::from_le_bytes(
            entry[40..48].try_into().expect("validated GPT entry slice"),
        ),
        attributes: u64::from_le_bytes(
            entry[48..56].try_into().expect("validated GPT entry slice"),
        ),
    }
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, GptError> {
    let field = bytes
        .get(offset..offset.checked_add(4).ok_or(GptError::InvalidHeaderSize)?)
        .ok_or(GptError::InvalidHeaderSize)?;
    Ok(u32::from_le_bytes(
        field.try_into().map_err(|_| GptError::InvalidHeaderSize)?,
    ))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, GptError> {
    let field = bytes
        .get(offset..offset.checked_add(8).ok_or(GptError::InvalidHeaderSize)?)
        .ok_or(GptError::InvalidHeaderSize)?;
    Ok(u64::from_le_bytes(
        field.try_into().map_err(|_| GptError::InvalidHeaderSize)?,
    ))
}

fn crc32_with_zeroed_range(bytes: &[u8], zero_range: core::ops::Range<usize>) -> u32 {
    let mut crc = !0_u32;
    for (index, byte) in bytes.iter().enumerate() {
        crc ^= if zero_range.contains(&index) {
            0
        } else {
            u32::from(*byte)
        };
        for _ in 0..8 {
            let mask = 0_u32.wrapping_sub(crc & 1);
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    const TEST_LAST_LBA: u64 = 4095;
    const TEST_ENTRY_COUNT: u32 = 128;
    const TEST_ENTRY_SIZE: u32 = 128;
    const TEST_ARRAY_BYTES: usize = 16_384;

    fn write_u32(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn write_u64(bytes: &mut [u8], offset: usize, value: u64) {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }

    fn build_test_gpt() -> (Vec<u8>, Vec<u8>) {
        let mut entries = vec![0_u8; TEST_ARRAY_BYTES];
        let first = &mut entries[..TEST_ENTRY_SIZE as usize];
        first[..16].copy_from_slice(&[0x11; 16]);
        first[16..32].copy_from_slice(&[0x22; 16]);
        write_u64(first, 32, 34);
        write_u64(first, 40, 50);
        write_u64(first, 48, 0);

        let mut header = vec![0_u8; 512];
        header[..8].copy_from_slice(GPT_SIGNATURE);
        write_u32(&mut header, 8, GPT_REVISION_1_0);
        write_u32(&mut header, 12, GPT_HEADER_MIN_SIZE as u32);
        write_u32(&mut header, 16, 0);
        write_u32(&mut header, 20, 0);
        write_u64(&mut header, 24, 1);
        write_u64(&mut header, 32, TEST_LAST_LBA);
        write_u64(&mut header, 40, 34);
        write_u64(&mut header, 48, TEST_LAST_LBA - 33);
        header[56..72].copy_from_slice(&[0x33; 16]);
        write_u64(&mut header, 72, 2);
        write_u32(&mut header, 80, TEST_ENTRY_COUNT);
        write_u32(&mut header, 84, TEST_ENTRY_SIZE);
        write_u32(&mut header, 88, crc32_ieee(&entries));
        let header_crc = crc32_ieee(&header[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut header, 16, header_crc);
        (header, entries)
    }

    fn build_protective_mbr(last_lba: u64, block_size: usize) -> Vec<u8> {
        let mut block = vec![0_u8; block_size];
        let record = &mut block[PROTECTIVE_MBR_PARTITION_TABLE_OFFSET
            ..PROTECTIVE_MBR_PARTITION_TABLE_OFFSET + PROTECTIVE_MBR_PARTITION_ENTRY_SIZE];
        record[1..4].copy_from_slice(&[0x00, 0x02, 0x00]);
        record[4] = PROTECTIVE_MBR_TYPE;
        record[5..8].copy_from_slice(&[0xff, 0xff, 0xff]);
        record[8..12].copy_from_slice(&1_u32.to_le_bytes());
        record[12..16].copy_from_slice(&(last_lba.min(u64::from(u32::MAX)) as u32).to_le_bytes());
        block[510..512].copy_from_slice(&PROTECTIVE_MBR_SIGNATURE);
        block
    }

    #[test]
    fn validates_standard_protective_mbr() {
        let block = build_protective_mbr(TEST_LAST_LBA, 512);
        let summary = validate_protective_mbr(&block, 512, TEST_LAST_LBA).unwrap();
        assert_eq!(summary.partition_record_index, 0);
        assert_eq!(summary.starting_lba, 1);
        assert_eq!(summary.size_in_lba, TEST_LAST_LBA as u32);
    }

    #[test]
    fn validates_protective_mbr_on_four_kib_logical_block() {
        let block = build_protective_mbr(TEST_LAST_LBA, 4096);
        let summary = validate_protective_mbr(&block, 4096, TEST_LAST_LBA).unwrap();
        assert_eq!(summary.size_in_lba, TEST_LAST_LBA as u32);
    }

    #[test]
    fn ignores_boot_indicator_as_required_for_uefi() {
        let mut block = build_protective_mbr(TEST_LAST_LBA, 512);
        block[PROTECTIVE_MBR_PARTITION_TABLE_OFFSET] = 0x80;
        assert!(validate_protective_mbr(&block, 512, TEST_LAST_LBA).is_ok());
    }

    #[test]
    fn protective_mbr_saturates_size_for_disks_over_mbr_lba_limit() {
        let last_lba = u64::from(u32::MAX) + 4096;
        let block = build_protective_mbr(last_lba, 512);
        let summary = validate_protective_mbr(&block, 512, last_lba).unwrap();
        assert_eq!(summary.size_in_lba, u32::MAX);
    }

    #[test]
    fn rejects_missing_mbr_signature() {
        let mut block = build_protective_mbr(TEST_LAST_LBA, 512);
        block[510] = 0;
        assert_eq!(
            validate_protective_mbr(&block, 512, TEST_LAST_LBA),
            Err(ProtectiveMbrError::MissingSignature)
        );
    }

    #[test]
    fn rejects_missing_protective_partition() {
        let mut block = build_protective_mbr(TEST_LAST_LBA, 512);
        block[PROTECTIVE_MBR_PARTITION_TABLE_OFFSET..510].fill(0);
        assert_eq!(
            validate_protective_mbr(&block, 512, TEST_LAST_LBA),
            Err(ProtectiveMbrError::MissingProtectiveEntry)
        );
    }

    #[test]
    fn rejects_hybrid_mbr_with_additional_partition_record() {
        let mut block = build_protective_mbr(TEST_LAST_LBA, 512);
        let second = PROTECTIVE_MBR_PARTITION_TABLE_OFFSET + PROTECTIVE_MBR_PARTITION_ENTRY_SIZE;
        block[second + 4] = 0x83;
        block[second + 8..second + 12].copy_from_slice(&2048_u32.to_le_bytes());
        block[second + 12..second + 16].copy_from_slice(&1024_u32.to_le_bytes());
        assert_eq!(
            validate_protective_mbr(&block, 512, TEST_LAST_LBA),
            Err(ProtectiveMbrError::HybridMbr)
        );
    }

    #[test]
    fn rejects_multiple_protective_entries() {
        let mut block = build_protective_mbr(TEST_LAST_LBA, 512);
        let second = PROTECTIVE_MBR_PARTITION_TABLE_OFFSET + PROTECTIVE_MBR_PARTITION_ENTRY_SIZE;
        block[second + 1..second + 4].copy_from_slice(&[0x00, 0x02, 0x00]);
        block[second + 4] = PROTECTIVE_MBR_TYPE;
        block[second + 8..second + 12].copy_from_slice(&1_u32.to_le_bytes());
        block[second + 12..second + 16].copy_from_slice(&(TEST_LAST_LBA as u32).to_le_bytes());
        assert_eq!(
            validate_protective_mbr(&block, 512, TEST_LAST_LBA),
            Err(ProtectiveMbrError::MultipleProtectiveEntries)
        );
    }

    #[test]
    fn rejects_invalid_protective_mbr_start_lba_and_size() {
        let mut block = build_protective_mbr(TEST_LAST_LBA, 512);
        let start = PROTECTIVE_MBR_PARTITION_TABLE_OFFSET + 8;
        block[start..start + 4].copy_from_slice(&2_u32.to_le_bytes());
        assert_eq!(
            validate_protective_mbr(&block, 512, TEST_LAST_LBA),
            Err(ProtectiveMbrError::InvalidStartingLba)
        );

        let mut block = build_protective_mbr(TEST_LAST_LBA, 512);
        let size = PROTECTIVE_MBR_PARTITION_TABLE_OFFSET + 12;
        block[size..size + 4].copy_from_slice(&2_u32.to_le_bytes());
        assert_eq!(
            validate_protective_mbr(&block, 512, TEST_LAST_LBA),
            Err(ProtectiveMbrError::InvalidSizeInLba)
        );
    }

    #[test]
    fn rejects_reserved_mbr_fields_and_nonzero_four_kib_tail() {
        let mut block = build_protective_mbr(TEST_LAST_LBA, 512);
        block[440] = 1;
        assert_eq!(
            validate_protective_mbr(&block, 512, TEST_LAST_LBA),
            Err(ProtectiveMbrError::ReservedFieldNonZero)
        );

        let mut block = build_protective_mbr(TEST_LAST_LBA, 4096);
        block[1024] = 1;
        assert_eq!(
            validate_protective_mbr(&block, 4096, TEST_LAST_LBA),
            Err(ProtectiveMbrError::ReservedBlockTailNonZero)
        );
    }

    #[test]
    fn rejects_wrong_block_length_and_invalid_sector_size() {
        let block = build_protective_mbr(TEST_LAST_LBA, 512);
        assert_eq!(
            validate_protective_mbr(&block, 4096, TEST_LAST_LBA),
            Err(ProtectiveMbrError::WrongBlockLength)
        );
        assert_eq!(
            validate_protective_mbr(&block, 256, TEST_LAST_LBA),
            Err(ProtectiveMbrError::InvalidBlockSize)
        );
    }

    #[test]
    fn crc32_matches_standard_check_value() {
        assert_eq!(crc32_ieee(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn validates_primary_gpt_and_finds_partition_guid() {
        let (header, entries) = build_test_gpt();
        let table = validate_primary_gpt(&header, &entries, 512, TEST_LAST_LBA).unwrap();
        assert_eq!(table.summary.header.my_lba, 1);
        assert_eq!(table.summary.header.alternate_lba, TEST_LAST_LBA);
        assert_eq!(table.summary.header.disk_guid, [0x33; 16]);
        assert_eq!(table.summary.used_partition_count, 1);
        assert_eq!(table.summary.partition_entry_array_blocks, 32);

        let found = table.find_partition_by_unique_guid(&[0x22; 16]).unwrap();
        assert_eq!(found.starting_lba, 34);
        assert_eq!(found.ending_lba, 50);
        assert_eq!(table.partitions().count(), 1);
        assert_eq!(table.find_partition_by_unique_guid(&[0x99; 16]), None);
    }

    #[test]
    fn rejects_invalid_signature_and_header_crc() {
        let (mut header, entries) = build_test_gpt();
        header[0] = b'X';
        assert_eq!(
            validate_primary_gpt(&header, &entries, 512, TEST_LAST_LBA),
            Err(GptError::InvalidSignature)
        );

        let (mut header, entries) = build_test_gpt();
        header[16] ^= 0x01;
        assert_eq!(
            validate_primary_gpt(&header, &entries, 512, TEST_LAST_LBA),
            Err(GptError::HeaderCrcMismatch)
        );
    }

    #[test]
    fn rejects_partition_array_crc_and_length_mismatches() {
        let (header, mut entries) = build_test_gpt();
        entries[100] ^= 1;
        assert_eq!(
            validate_primary_gpt(&header, &entries, 512, TEST_LAST_LBA),
            Err(GptError::PartitionEntryArrayCrcMismatch)
        );

        let (header, mut entries) = build_test_gpt();
        entries.pop();
        assert_eq!(
            validate_primary_gpt(&header, &entries, 512, TEST_LAST_LBA),
            Err(GptError::WrongPartitionEntryArrayLength)
        );
    }

    #[test]
    fn rejects_wrong_primary_location_and_invalid_usable_bounds() {
        let (mut header, entries) = build_test_gpt();
        write_u64(&mut header, 24, 2);
        write_u32(&mut header, 16, 0);
        let crc = crc32_ieee(&header[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut header, 16, crc);
        assert_eq!(
            validate_primary_gpt(&header, &entries, 512, TEST_LAST_LBA),
            Err(GptError::UnexpectedMyLba)
        );

        let (mut header, entries) = build_test_gpt();
        write_u64(&mut header, 40, 20);
        write_u32(&mut header, 16, 0);
        let crc = crc32_ieee(&header[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut header, 16, crc);
        assert_eq!(
            validate_primary_gpt(&header, &entries, 512, TEST_LAST_LBA),
            Err(GptError::PartitionEntryArrayOverlapsUsableRange)
        );
    }

    #[test]
    fn rejects_duplicate_partition_guids_and_overlapping_partitions() {
        let (header, mut entries) = build_test_gpt();
        let first = entries[..128].to_vec();
        entries[128..256].copy_from_slice(&first);
        let mut header_with_duplicate = header.clone();
        write_u32(&mut header_with_duplicate, 88, crc32_ieee(&entries));
        write_u32(&mut header_with_duplicate, 16, 0);
        let crc = crc32_ieee(&header_with_duplicate[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut header_with_duplicate, 16, crc);
        assert_eq!(
            validate_primary_gpt(&header_with_duplicate, &entries, 512, TEST_LAST_LBA),
            Err(GptError::DuplicateUniquePartitionGuid)
        );

        let (header, mut entries) = build_test_gpt();
        let second = &mut entries[128..256];
        second[..16].copy_from_slice(&[0x44; 16]);
        second[16..32].copy_from_slice(&[0x55; 16]);
        write_u64(second, 32, 48);
        write_u64(second, 40, 70);
        let mut overlap_header = header;
        write_u32(&mut overlap_header, 88, crc32_ieee(&entries));
        write_u32(&mut overlap_header, 16, 0);
        let crc = crc32_ieee(&overlap_header[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut overlap_header, 16, crc);
        assert_eq!(
            validate_primary_gpt(&overlap_header, &entries, 512, TEST_LAST_LBA),
            Err(GptError::OverlappingPartitions)
        );
    }

    #[test]
    fn rejects_partitions_outside_usable_range_and_zero_guid() {
        let (header, mut entries) = build_test_gpt();
        write_u64(&mut entries, 32, 20);
        let mut updated = header;
        write_u32(&mut updated, 88, crc32_ieee(&entries));
        write_u32(&mut updated, 16, 0);
        let crc = crc32_ieee(&updated[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut updated, 16, crc);
        assert_eq!(
            validate_primary_gpt(&updated, &entries, 512, TEST_LAST_LBA),
            Err(GptError::PartitionOutsideUsableRange)
        );

        let (header, mut entries) = build_test_gpt();
        entries[16..32].fill(0);
        let mut updated = header;
        write_u32(&mut updated, 88, crc32_ieee(&entries));
        write_u32(&mut updated, 16, 0);
        let crc = crc32_ieee(&updated[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut updated, 16, crc);
        assert_eq!(
            validate_primary_gpt(&updated, &entries, 512, TEST_LAST_LBA),
            Err(GptError::ZeroUniquePartitionGuid)
        );
    }

    #[test]
    fn rejects_unsupported_entry_geometry_and_resource_limits() {
        let (mut header, entries) = build_test_gpt();
        write_u32(&mut header, 84, 192);
        write_u32(&mut header, 16, 0);
        let crc = crc32_ieee(&header[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut header, 16, crc);
        assert_eq!(
            validate_primary_gpt(&header, &entries, 512, TEST_LAST_LBA),
            Err(GptError::InvalidPartitionEntrySize)
        );

        let (mut header, entries) = build_test_gpt();
        write_u32(&mut header, 80, 257);
        write_u32(&mut header, 16, 0);
        let crc = crc32_ieee(&header[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut header, 16, crc);
        assert_eq!(
            validate_primary_gpt(&header, &entries, 512, TEST_LAST_LBA),
            Err(GptError::TooManyPartitionEntries)
        );
    }

    #[test]
    fn rejects_nonzero_reserved_entry_data() {
        let (header, mut entries) = build_test_gpt();
        entries[127] = 0x01; // byte 127 is still inside the minimum defined entry
        entries[200] = 0x01; // unused entry contains data
        let mut updated = header;
        write_u32(&mut updated, 88, crc32_ieee(&entries));
        write_u32(&mut updated, 16, 0);
        let crc = crc32_ieee(&updated[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut updated, 16, crc);
        assert_eq!(
            validate_primary_gpt(&updated, &entries, 512, TEST_LAST_LBA),
            Err(GptError::UnusedEntryContainsNonZeroData)
        );
    }
    #[test]
    fn header_inspection_returns_checked_aligned_read_geometry() {
        let (header, _) = build_test_gpt();
        let request = inspect_primary_gpt_header(&header, 512, TEST_LAST_LBA).unwrap();
        assert_eq!(request.header.partition_entry_lba, 2);
        assert_eq!(request.array_bytes, TEST_ARRAY_BYTES);
        assert_eq!(request.read_bytes, TEST_ARRAY_BYTES);
        assert_eq!(request.array_blocks, 32);
    }

    #[test]
    fn header_inspection_rejects_invalid_geometry_before_array_read() {
        let (mut header, _) = build_test_gpt();
        write_u32(&mut header, 80, u32::MAX);
        write_u32(&mut header, 16, 0);
        let crc = crc32_ieee(&header[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut header, 16, crc);
        assert_eq!(
            inspect_primary_gpt_header(&header, 512, TEST_LAST_LBA),
            Err(GptError::TooManyPartitionEntries)
        );
    }
    fn build_backup_header(primary_header: &[u8]) -> Vec<u8> {
        let mut backup = primary_header.to_vec();
        write_u64(&mut backup, 24, TEST_LAST_LBA);
        write_u64(&mut backup, 32, 1);
        write_u64(&mut backup, 72, TEST_LAST_LBA - 32);
        write_u32(&mut backup, 16, 0);
        let crc = crc32_ieee(&backup[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut backup, 16, crc);
        backup
    }

    #[test]
    fn validates_backup_gpt_and_primary_backup_consistency() {
        let (primary_header, entries) = build_test_gpt();
        let primary = validate_primary_gpt(&primary_header, &entries, 512, TEST_LAST_LBA).unwrap();
        let backup_header = build_backup_header(&primary_header);

        let result =
            validate_backup_gpt(&backup_header, &entries, 512, TEST_LAST_LBA, &primary).unwrap();

        assert_eq!(result.my_lba, TEST_LAST_LBA);
        assert_eq!(result.alternate_lba, 1);
        assert_eq!(result.disk_guid, [0x33; 16]);
    }

    #[test]
    fn rejects_backup_header_identity_mismatch() {
        let (primary_header, entries) = build_test_gpt();
        let primary = validate_primary_gpt(&primary_header, &entries, 512, TEST_LAST_LBA).unwrap();
        let mut backup_header = build_backup_header(&primary_header);
        backup_header[56] ^= 1;
        write_u32(&mut backup_header, 16, 0);
        let crc = crc32_ieee(&backup_header[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut backup_header, 16, crc);

        assert_eq!(
            validate_backup_gpt(&backup_header, &entries, 512, TEST_LAST_LBA, &primary),
            Err(GptError::BackupHeaderMismatch)
        );
    }

    #[test]
    fn rejects_backup_entry_array_that_differs_from_primary() {
        let (primary_header, entries) = build_test_gpt();
        let primary = validate_primary_gpt(&primary_header, &entries, 512, TEST_LAST_LBA).unwrap();
        let backup_header = build_backup_header(&primary_header);
        let mut backup_entries = entries.clone();
        backup_entries[100] ^= 1;

        assert_eq!(
            validate_backup_gpt(
                &backup_header,
                &backup_entries,
                512,
                TEST_LAST_LBA,
                &primary
            ),
            Err(GptError::PartitionEntryArrayCrcMismatch)
        );
    }

    #[test]
    fn backup_array_location_must_follow_last_usable_lba() {
        let (primary_header, entries) = build_test_gpt();
        let primary = validate_primary_gpt(&primary_header, &entries, 512, TEST_LAST_LBA).unwrap();
        let mut backup_header = build_backup_header(&primary_header);
        write_u64(&mut backup_header, 72, 2);
        write_u32(&mut backup_header, 16, 0);
        let crc = crc32_ieee(&backup_header[..GPT_HEADER_MIN_SIZE]);
        write_u32(&mut backup_header, 16, crc);

        assert_eq!(
            validate_backup_gpt(&backup_header, &entries, 512, TEST_LAST_LBA, &primary),
            Err(GptError::PartitionEntryArrayOverlapsUsableRange)
        );
    }
}
