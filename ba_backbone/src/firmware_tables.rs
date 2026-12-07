// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Pure, bounded ACPI and SMBIOS validators for the UEFI BACKBONE.
//!
//! These routines consume caller-supplied byte slices only. They do not map,
//! dereference, retain, or read physical firmware addresses. A validated
//! pointer remains an untrusted locator until a later memory-map/mapping gate
//! proves that the complete target range can be read safely.

pub const ACPI_RSDP_V1_LEN: usize = 20;
pub const ACPI_RSDP_V2_MIN_LEN: usize = 36;
pub const ACPI_SDT_HEADER_LEN: usize = 36;
pub const MAX_ACPI_TABLE_BYTES: usize = 1024 * 1024;
pub const MAX_ACPI_ROOT_ENTRIES: usize = 256;

pub const SMBIOS_32_ENTRY_POINT_MIN_LEN: usize = 0x1f;
pub const SMBIOS_64_ENTRY_POINT_MIN_LEN: usize = 0x18;
pub const MAX_SMBIOS_ENTRY_POINT_BYTES: usize = 64;
pub const MAX_SMBIOS_TABLE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_SMBIOS_STRUCTURES: usize = 1024;
pub const MAX_SMBIOS_STRUCTURE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirmwareTableError {
    Truncated,
    InvalidSignature,
    UnsupportedRevision,
    InvalidLength,
    LengthLimitExceeded,
    InvalidChecksum,
    InvalidAddress,
    AddressOverflow,
    InvalidEntryWidth,
    TooManyEntries,
    InvalidReservedField,
    InvalidEntryPointRevision,
    InvalidStructureLength,
    MissingStringTerminator,
    MissingEndOfTable,
    StructureCountMismatch,
    DuplicateHandle,
    TrailingBytes,
    StructureTooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcpiRsdpInfo {
    pub revision: u8,
    pub length: u32,
    pub rsdt_address: u32,
    pub xsdt_address: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcpiTableHeader {
    pub signature: [u8; 4],
    pub length: u32,
    pub revision: u8,
    pub checksum: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcpiRootTableSummary {
    pub signature: [u8; 4],
    pub entry_count: u16,
    pub duplicate_address_count: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmbiosEntryPointKind {
    V2_32Bit,
    V3_64Bit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmbiosEntryPointInfo {
    pub kind: SmbiosEntryPointKind,
    pub major_version: u8,
    pub minor_version: u8,
    pub document_revision: u8,
    pub entry_point_revision: u8,
    pub table_address: u64,
    /// Exact table length for SMBIOS 2.x; maximum table size for 3.x.
    pub table_size_limit: u32,
    /// SMBIOS 2.x supplies a structure count; SMBIOS 3.x does not.
    pub structure_count: Option<u16>,
    pub maximum_structure_size: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmbiosTableSummary {
    pub kind: SmbiosEntryPointKind,
    pub structure_count: u16,
    pub consumed_bytes: u32,
    /// Bytes inside the declared table buffer after the end-of-table marker.
    pub trailing_bytes: u32,
    /// SMBIOS 2.1 predates the type-127 end-of-table structure.
    pub end_marker_present: bool,
    pub maximum_structure_bytes: u32,
}

fn checksum_is_zero(bytes: &[u8]) -> bool {
    bytes.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte)) == 0
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, FirmwareTableError> {
    let end = offset
        .checked_add(2)
        .ok_or(FirmwareTableError::InvalidLength)?;
    let value = bytes
        .get(offset..end)
        .ok_or(FirmwareTableError::Truncated)?;
    Ok(u16::from_le_bytes([value[0], value[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, FirmwareTableError> {
    let end = offset
        .checked_add(4)
        .ok_or(FirmwareTableError::InvalidLength)?;
    let value = bytes
        .get(offset..end)
        .ok_or(FirmwareTableError::Truncated)?;
    Ok(u32::from_le_bytes([value[0], value[1], value[2], value[3]]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, FirmwareTableError> {
    let end = offset
        .checked_add(8)
        .ok_or(FirmwareTableError::InvalidLength)?;
    let value = bytes
        .get(offset..end)
        .ok_or(FirmwareTableError::Truncated)?;
    Ok(u64::from_le_bytes([
        value[0], value[1], value[2], value[3], value[4], value[5], value[6], value[7],
    ]))
}

/// Validate an ACPI Root System Description Pointer from already mapped bytes.
///
/// Revision 0 uses the 20-byte ACPI 1.0 form. Revision 2 or later uses the
/// extended form and validates both the legacy 20-byte checksum and the
/// checksum over the declared complete structure. Revision 1 is reserved.
pub fn parse_acpi_rsdp(bytes: &[u8]) -> Result<AcpiRsdpInfo, FirmwareTableError> {
    if bytes.len() < ACPI_RSDP_V1_LEN {
        return Err(FirmwareTableError::Truncated);
    }
    if bytes.get(0..8) != Some(b"RSD PTR ") {
        return Err(FirmwareTableError::InvalidSignature);
    }
    if !checksum_is_zero(&bytes[..ACPI_RSDP_V1_LEN]) {
        return Err(FirmwareTableError::InvalidChecksum);
    }

    let revision = bytes[15];
    let rsdt_address = read_u32(bytes, 16)?;
    match revision {
        0 => {
            if rsdt_address == 0 {
                return Err(FirmwareTableError::InvalidAddress);
            }
            Ok(AcpiRsdpInfo {
                revision,
                length: ACPI_RSDP_V1_LEN as u32,
                rsdt_address,
                xsdt_address: None,
            })
        }
        1 => Err(FirmwareTableError::UnsupportedRevision),
        _ => {
            if bytes.len() < ACPI_RSDP_V2_MIN_LEN {
                return Err(FirmwareTableError::Truncated);
            }
            let length = read_u32(bytes, 20)?;
            let length_usize =
                usize::try_from(length).map_err(|_| FirmwareTableError::InvalidLength)?;
            if length_usize < ACPI_RSDP_V2_MIN_LEN {
                return Err(FirmwareTableError::InvalidLength);
            }
            if length_usize > MAX_ACPI_TABLE_BYTES {
                return Err(FirmwareTableError::LengthLimitExceeded);
            }
            if length_usize > bytes.len() {
                return Err(FirmwareTableError::Truncated);
            }
            if bytes[33..36].iter().any(|byte| *byte != 0) {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            if !checksum_is_zero(&bytes[..length_usize]) {
                return Err(FirmwareTableError::InvalidChecksum);
            }
            let xsdt_address = read_u64(bytes, 24)?;
            if rsdt_address == 0 && xsdt_address == 0 {
                return Err(FirmwareTableError::InvalidAddress);
            }
            Ok(AcpiRsdpInfo {
                revision,
                length,
                rsdt_address,
                xsdt_address: (xsdt_address != 0).then_some(xsdt_address),
            })
        }
    }
}

/// Validate one complete ACPI System Description Table header and checksum.
///
/// Extra bytes after the declared table length are ignored. The returned
/// length is the exact bounded prefix that callers may parse.
pub fn parse_acpi_table_header(
    bytes: &[u8],
    expected_signature: Option<[u8; 4]>,
) -> Result<AcpiTableHeader, FirmwareTableError> {
    if bytes.len() < ACPI_SDT_HEADER_LEN {
        return Err(FirmwareTableError::Truncated);
    }
    let mut signature = [0_u8; 4];
    signature.copy_from_slice(&bytes[..4]);
    if expected_signature.is_some_and(|expected| expected != signature) {
        return Err(FirmwareTableError::InvalidSignature);
    }
    let length = read_u32(bytes, 4)?;
    let length_usize = usize::try_from(length).map_err(|_| FirmwareTableError::InvalidLength)?;
    if length_usize < ACPI_SDT_HEADER_LEN {
        return Err(FirmwareTableError::InvalidLength);
    }
    if length_usize > MAX_ACPI_TABLE_BYTES {
        return Err(FirmwareTableError::LengthLimitExceeded);
    }
    if length_usize > bytes.len() {
        return Err(FirmwareTableError::Truncated);
    }
    if !checksum_is_zero(&bytes[..length_usize]) {
        return Err(FirmwareTableError::InvalidChecksum);
    }
    Ok(AcpiTableHeader {
        signature,
        length,
        revision: bytes[8],
        checksum: bytes[9],
    })
}

/// Validate an RSDT or XSDT payload without dereferencing its table addresses.
///
/// Address zero is rejected. Repeated addresses are counted so a later policy
/// can report aliases without treating the values as physical identity.
pub fn validate_acpi_root_table(bytes: &[u8]) -> Result<AcpiRootTableSummary, FirmwareTableError> {
    let header = parse_acpi_table_header(bytes, None)?;
    let entry_width = match &header.signature {
        b"RSDT" => 4,
        b"XSDT" => 8,
        _ => return Err(FirmwareTableError::InvalidSignature),
    };
    let table_length =
        usize::try_from(header.length).map_err(|_| FirmwareTableError::InvalidLength)?;
    let payload_length = table_length - ACPI_SDT_HEADER_LEN;
    if !payload_length.is_multiple_of(entry_width) {
        return Err(FirmwareTableError::InvalidEntryWidth);
    }
    let entry_count = payload_length / entry_width;
    if entry_count > MAX_ACPI_ROOT_ENTRIES {
        return Err(FirmwareTableError::TooManyEntries);
    }

    let mut duplicate_address_count = 0_u16;
    for index in 0..entry_count {
        let offset = ACPI_SDT_HEADER_LEN + index * entry_width;
        let address = if entry_width == 4 {
            u64::from(read_u32(bytes, offset)?)
        } else {
            read_u64(bytes, offset)?
        };
        if address == 0 {
            return Err(FirmwareTableError::InvalidAddress);
        }
        for previous in 0..index {
            let previous_offset = ACPI_SDT_HEADER_LEN + previous * entry_width;
            let previous_address = if entry_width == 4 {
                u64::from(read_u32(bytes, previous_offset)?)
            } else {
                read_u64(bytes, previous_offset)?
            };
            if previous_address == address {
                duplicate_address_count = duplicate_address_count.saturating_add(1);
                break;
            }
        }
    }

    Ok(AcpiRootTableSummary {
        signature: header.signature,
        entry_count: u16::try_from(entry_count).map_err(|_| FirmwareTableError::TooManyEntries)?,
        duplicate_address_count,
    })
}

/// Parse the 32-bit SMBIOS 2.x or 64-bit SMBIOS 3.x entry point.
///
/// This validates signatures, declared lengths, checksums, reserved bytes and
/// table bounds. The table address is returned as metadata only and is never
/// dereferenced by this module.
pub fn parse_smbios_entry_point(bytes: &[u8]) -> Result<SmbiosEntryPointInfo, FirmwareTableError> {
    if bytes.len() < 5 {
        return Err(FirmwareTableError::Truncated);
    }

    if bytes.get(0..5) == Some(b"_SM3_") {
        if bytes.len() < SMBIOS_64_ENTRY_POINT_MIN_LEN {
            return Err(FirmwareTableError::Truncated);
        }
        let major_version = bytes[7];
        if major_version < 3 {
            return Err(FirmwareTableError::UnsupportedRevision);
        }
        let length = usize::from(bytes[6]);
        if length < SMBIOS_64_ENTRY_POINT_MIN_LEN {
            return Err(FirmwareTableError::InvalidLength);
        }
        if length > MAX_SMBIOS_ENTRY_POINT_BYTES {
            return Err(FirmwareTableError::LengthLimitExceeded);
        }
        if length > bytes.len() {
            return Err(FirmwareTableError::Truncated);
        }
        if !checksum_is_zero(&bytes[..length]) {
            return Err(FirmwareTableError::InvalidChecksum);
        }
        if bytes[10] != 1 {
            return Err(FirmwareTableError::InvalidEntryPointRevision);
        }
        if bytes[11] != 0 {
            return Err(FirmwareTableError::InvalidReservedField);
        }
        let table_size_limit = read_u32(bytes, 12)?;
        let table_address = read_u64(bytes, 16)?;
        if table_size_limit == 0 || table_size_limit as usize > MAX_SMBIOS_TABLE_BYTES {
            return Err(FirmwareTableError::LengthLimitExceeded);
        }
        if table_address == 0 {
            return Err(FirmwareTableError::InvalidAddress);
        }
        return Ok(SmbiosEntryPointInfo {
            kind: SmbiosEntryPointKind::V3_64Bit,
            major_version,
            minor_version: bytes[8],
            document_revision: bytes[9],
            entry_point_revision: bytes[10],
            table_address,
            table_size_limit,
            structure_count: None,
            maximum_structure_size: None,
        });
    }

    if bytes.get(0..4) != Some(b"_SM_") {
        return Err(FirmwareTableError::InvalidSignature);
    }
    if bytes.len() < SMBIOS_32_ENTRY_POINT_MIN_LEN {
        return Err(FirmwareTableError::Truncated);
    }
    let major_version = bytes[6];
    if major_version < 2 {
        return Err(FirmwareTableError::UnsupportedRevision);
    }
    let length = usize::from(bytes[5]);
    if length < SMBIOS_32_ENTRY_POINT_MIN_LEN {
        return Err(FirmwareTableError::InvalidLength);
    }
    if length > MAX_SMBIOS_ENTRY_POINT_BYTES {
        return Err(FirmwareTableError::LengthLimitExceeded);
    }
    if length > bytes.len() {
        return Err(FirmwareTableError::Truncated);
    }
    if !checksum_is_zero(&bytes[..length]) {
        return Err(FirmwareTableError::InvalidChecksum);
    }
    if bytes.get(16..21) != Some(b"_DMI_") {
        return Err(FirmwareTableError::InvalidSignature);
    }
    if !checksum_is_zero(&bytes[16..31]) {
        return Err(FirmwareTableError::InvalidChecksum);
    }
    if bytes[10] != 0 {
        return Err(FirmwareTableError::InvalidEntryPointRevision);
    }
    if bytes[11..16].iter().any(|byte| *byte != 0) {
        return Err(FirmwareTableError::InvalidReservedField);
    }

    let maximum_structure_size = read_u16(bytes, 8)?;
    let table_size_limit = u32::from(read_u16(bytes, 22)?);
    let table_address = u64::from(read_u32(bytes, 24)?);
    let structure_count = read_u16(bytes, 28)?;
    if maximum_structure_size < 4
        || usize::from(maximum_structure_size) > MAX_SMBIOS_STRUCTURE_BYTES
    {
        return Err(FirmwareTableError::StructureTooLarge);
    }
    if table_size_limit == 0 || table_size_limit as usize > MAX_SMBIOS_TABLE_BYTES {
        return Err(FirmwareTableError::LengthLimitExceeded);
    }
    if structure_count == 0 || usize::from(structure_count) > MAX_SMBIOS_STRUCTURES {
        return Err(FirmwareTableError::TooManyEntries);
    }
    if table_address == 0 {
        return Err(FirmwareTableError::InvalidAddress);
    }

    Ok(SmbiosEntryPointInfo {
        kind: SmbiosEntryPointKind::V2_32Bit,
        major_version,
        minor_version: bytes[7],
        document_revision: bytes[30],
        entry_point_revision: bytes[10],
        table_address,
        table_size_limit,
        structure_count: Some(structure_count),
        maximum_structure_size: Some(maximum_structure_size),
    })
}

/// Walk an SMBIOS structure table up to its declared bounded size.
///
/// Each structure must have a valid four-byte header and double-NUL string-set
/// terminator. Handles must be unique. The type-127 end marker is mandatory;
/// SMBIOS 2.x additionally requires the exact structure count and table length.
pub fn validate_smbios_table(
    bytes: &[u8],
    entry_point: &SmbiosEntryPointInfo,
) -> Result<SmbiosTableSummary, FirmwareTableError> {
    let limit = usize::try_from(entry_point.table_size_limit)
        .map_err(|_| FirmwareTableError::InvalidLength)?;
    if limit == 0 || limit > MAX_SMBIOS_TABLE_BYTES {
        return Err(FirmwareTableError::LengthLimitExceeded);
    }
    let scan_limit = match entry_point.kind {
        SmbiosEntryPointKind::V2_32Bit => {
            if bytes.len() < limit {
                return Err(FirmwareTableError::Truncated);
            }
            limit
        }
        SmbiosEntryPointKind::V3_64Bit => bytes.len().min(limit),
    };
    if scan_limit == 0 {
        return Err(FirmwareTableError::Truncated);
    }

    let mut seen_handles = [u16::MAX; MAX_SMBIOS_STRUCTURES];
    let mut structure_count = 0_usize;
    let mut cursor = 0_usize;
    let mut maximum_structure_bytes = 0_usize;
    let legacy_smbios_pre_22 = entry_point.kind == SmbiosEntryPointKind::V2_32Bit
        && (entry_point.major_version < 2
            || (entry_point.major_version == 2 && entry_point.minor_version < 2));

    while cursor < scan_limit {
        if scan_limit - cursor < 4 {
            return Err(FirmwareTableError::Truncated);
        }
        if structure_count >= MAX_SMBIOS_STRUCTURES {
            return Err(FirmwareTableError::TooManyEntries);
        }

        let structure_type = bytes[cursor];
        let formatted_length = usize::from(bytes[cursor + 1]);
        if formatted_length < 4 {
            return Err(FirmwareTableError::InvalidStructureLength);
        }
        if formatted_length > MAX_SMBIOS_STRUCTURE_BYTES {
            return Err(FirmwareTableError::StructureTooLarge);
        }
        let formatted_end = cursor
            .checked_add(formatted_length)
            .ok_or(FirmwareTableError::InvalidLength)?;
        if formatted_end > scan_limit {
            return Err(FirmwareTableError::Truncated);
        }

        let handle = read_u16(bytes, cursor + 2)?;
        if seen_handles[..structure_count].contains(&handle) {
            return Err(FirmwareTableError::DuplicateHandle);
        }
        seen_handles[structure_count] = handle;

        let mut string_end = formatted_end;
        let mut terminator_found = false;
        while string_end
            .checked_add(1)
            .is_some_and(|end| end < scan_limit)
        {
            if bytes[string_end] == 0 && bytes[string_end + 1] == 0 {
                string_end += 2;
                terminator_found = true;
                break;
            }
            string_end += 1;
        }
        if !terminator_found {
            return Err(FirmwareTableError::MissingStringTerminator);
        }

        let structure_bytes = string_end - cursor;
        if structure_bytes > MAX_SMBIOS_STRUCTURE_BYTES
            || entry_point
                .maximum_structure_size
                .is_some_and(|maximum| structure_bytes > usize::from(maximum))
        {
            return Err(FirmwareTableError::StructureTooLarge);
        }
        maximum_structure_bytes = maximum_structure_bytes.max(structure_bytes);
        structure_count += 1;

        cursor = string_end;
        if structure_type == 127 && !legacy_smbios_pre_22 {
            if let Some(expected_count) = entry_point.structure_count {
                if usize::from(expected_count) != structure_count {
                    return Err(FirmwareTableError::StructureCountMismatch);
                }
            }
            // SMBIOS 3.8 permits the end marker to precede the final byte of
            // the fixed-size table buffer. Keep the remainder bounded but do
            // not reinterpret it as additional structures.
            return Ok(SmbiosTableSummary {
                kind: entry_point.kind,
                structure_count: u16::try_from(structure_count)
                    .map_err(|_| FirmwareTableError::TooManyEntries)?,
                consumed_bytes: u32::try_from(cursor)
                    .map_err(|_| FirmwareTableError::LengthLimitExceeded)?,
                trailing_bytes: u32::try_from(scan_limit - cursor)
                    .map_err(|_| FirmwareTableError::LengthLimitExceeded)?,
                end_marker_present: true,
                maximum_structure_bytes: u32::try_from(maximum_structure_bytes)
                    .map_err(|_| FirmwareTableError::LengthLimitExceeded)?,
            });
        }
    }

    if legacy_smbios_pre_22 {
        let expected_count = entry_point
            .structure_count
            .ok_or(FirmwareTableError::StructureCountMismatch)?;
        if usize::from(expected_count) != structure_count {
            return Err(FirmwareTableError::StructureCountMismatch);
        }
        if cursor != limit {
            return Err(FirmwareTableError::TrailingBytes);
        }
        return Ok(SmbiosTableSummary {
            kind: entry_point.kind,
            structure_count: u16::try_from(structure_count)
                .map_err(|_| FirmwareTableError::TooManyEntries)?,
            consumed_bytes: u32::try_from(cursor)
                .map_err(|_| FirmwareTableError::LengthLimitExceeded)?,
            trailing_bytes: 0,
            end_marker_present: false,
            maximum_structure_bytes: u32::try_from(maximum_structure_bytes)
                .map_err(|_| FirmwareTableError::LengthLimitExceeded)?,
        });
    }

    Err(FirmwareTableError::MissingEndOfTable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn set_checksum(bytes: &mut [u8], checksum_offset: usize, range: core::ops::Range<usize>) {
        bytes[checksum_offset] = 0;
        let sum = bytes[range]
            .iter()
            .fold(0_u8, |acc, byte| acc.wrapping_add(*byte));
        bytes[checksum_offset] = 0_u8.wrapping_sub(sum);
    }

    fn make_rsdp_v1() -> Vec<u8> {
        let mut bytes = vec![0_u8; ACPI_RSDP_V1_LEN];
        bytes[..8].copy_from_slice(b"RSD PTR ");
        bytes[9..15].copy_from_slice(b"OEMID!");
        bytes[15] = 0;
        bytes[16..20].copy_from_slice(&0x1234_5000_u32.to_le_bytes());
        set_checksum(&mut bytes, 8, 0..20);
        bytes
    }

    fn make_rsdp_v2() -> Vec<u8> {
        let mut bytes = vec![0_u8; ACPI_RSDP_V2_MIN_LEN];
        bytes[..8].copy_from_slice(b"RSD PTR ");
        bytes[9..15].copy_from_slice(b"OEMID!");
        bytes[15] = 2;
        bytes[16..20].copy_from_slice(&0x1234_5000_u32.to_le_bytes());
        bytes[20..24].copy_from_slice(&(ACPI_RSDP_V2_MIN_LEN as u32).to_le_bytes());
        bytes[24..32].copy_from_slice(&0x0000_0001_2345_6000_u64.to_le_bytes());
        set_checksum(&mut bytes, 8, 0..20);
        set_checksum(&mut bytes, 32, 0..ACPI_RSDP_V2_MIN_LEN);
        bytes
    }

    fn make_acpi_root(signature: &[u8; 4], addresses: &[u64]) -> Vec<u8> {
        let width = if signature == b"RSDT" { 4 } else { 8 };
        let length = ACPI_SDT_HEADER_LEN + addresses.len() * width;
        let mut bytes = vec![0_u8; length];
        bytes[..4].copy_from_slice(signature);
        bytes[4..8].copy_from_slice(&(length as u32).to_le_bytes());
        bytes[8] = 1;
        bytes[10..16].copy_from_slice(b"BAACPI");
        for (index, address) in addresses.iter().enumerate() {
            let offset = ACPI_SDT_HEADER_LEN + index * width;
            if width == 4 {
                bytes[offset..offset + 4].copy_from_slice(&(*address as u32).to_le_bytes());
            } else {
                bytes[offset..offset + 8].copy_from_slice(&address.to_le_bytes());
            }
        }
        set_checksum(&mut bytes, 9, 0..length);
        bytes
    }

    fn make_smbios_v2_entry(table_size: u16, count: u16) -> Vec<u8> {
        let mut bytes = vec![0_u8; SMBIOS_32_ENTRY_POINT_MIN_LEN];
        bytes[..4].copy_from_slice(b"_SM_");
        bytes[5] = SMBIOS_32_ENTRY_POINT_MIN_LEN as u8;
        bytes[6] = 3;
        bytes[7] = 7;
        bytes[8..10].copy_from_slice(&64_u16.to_le_bytes());
        bytes[10] = 0;
        bytes[16..21].copy_from_slice(b"_DMI_");
        bytes[22..24].copy_from_slice(&table_size.to_le_bytes());
        bytes[24..28].copy_from_slice(&0x0012_3000_u32.to_le_bytes());
        bytes[28..30].copy_from_slice(&count.to_le_bytes());
        bytes[30] = 0x37;
        set_checksum(&mut bytes, 21, 16..31);
        set_checksum(&mut bytes, 4, 0..31);
        bytes
    }

    fn make_smbios_v3_entry(max_size: u32) -> Vec<u8> {
        let mut bytes = vec![0_u8; SMBIOS_64_ENTRY_POINT_MIN_LEN];
        bytes[..5].copy_from_slice(b"_SM3_");
        bytes[6] = SMBIOS_64_ENTRY_POINT_MIN_LEN as u8;
        bytes[7] = 3;
        bytes[8] = 9;
        bytes[9] = 0;
        bytes[10] = 1;
        bytes[11] = 0;
        bytes[12..16].copy_from_slice(&max_size.to_le_bytes());
        bytes[16..24].copy_from_slice(&0x0000_0001_2345_6000_u64.to_le_bytes());
        let bytes_len = bytes.len();
        set_checksum(&mut bytes, 5, 0..bytes_len);
        bytes
    }

    fn make_smbios_table(handles: &[u16]) -> Vec<u8> {
        let mut table = Vec::new();
        for (index, handle) in handles.iter().enumerate() {
            table.extend_from_slice(&[index as u8, 4]);
            table.extend_from_slice(&handle.to_le_bytes());
            table.extend_from_slice(&[0, 0]);
        }
        table.extend_from_slice(&[127, 4, 0xff, 0xff, 0, 0]);
        table
    }

    #[test]
    fn parses_acpi_v1_rsdp_with_legacy_checksum() {
        let bytes = make_rsdp_v1();
        let parsed = parse_acpi_rsdp(&bytes).expect("valid RSDP");
        assert_eq!(parsed.revision, 0);
        assert_eq!(parsed.rsdt_address, 0x1234_5000);
        assert_eq!(parsed.xsdt_address, None);
    }

    #[test]
    fn parses_acpi_v2_rsdp_and_extended_checksum() {
        let bytes = make_rsdp_v2();
        let parsed = parse_acpi_rsdp(&bytes).expect("valid extended RSDP");
        assert_eq!(parsed.revision, 2);
        assert_eq!(parsed.length, 36);
        assert_eq!(parsed.xsdt_address, Some(0x0000_0001_2345_6000));
    }

    #[test]
    fn rejects_truncated_and_bad_checksum_rsdp() {
        assert_eq!(
            parse_acpi_rsdp(&[0; 12]),
            Err(FirmwareTableError::Truncated)
        );
        let mut bytes = make_rsdp_v1();
        bytes[9] ^= 1;
        assert_eq!(
            parse_acpi_rsdp(&bytes),
            Err(FirmwareTableError::InvalidChecksum)
        );
    }

    #[test]
    fn rejects_reserved_rsdp_revision() {
        let mut bytes = make_rsdp_v1();
        bytes[15] = 1;
        set_checksum(&mut bytes, 8, 0..20);
        assert_eq!(
            parse_acpi_rsdp(&bytes),
            Err(FirmwareTableError::UnsupportedRevision)
        );
    }

    #[test]
    fn validates_xsdt_and_counts_duplicate_addresses() {
        let bytes = make_acpi_root(b"XSDT", &[0x1000, 0x2000, 0x1000]);
        let result = validate_acpi_root_table(&bytes).expect("valid XSDT");
        assert_eq!(result.entry_count, 3);
        assert_eq!(result.duplicate_address_count, 1);
    }

    #[test]
    fn rejects_invalid_root_width_zero_addresses_and_bad_checksum() {
        let mut malformed = make_acpi_root(b"XSDT", &[0x1000]);
        malformed.pop();
        let malformed_declared_len = malformed.len() as u32;
        malformed[4..8].copy_from_slice(&malformed_declared_len.to_le_bytes());
        let malformed_len = malformed.len();
        set_checksum(&mut malformed, 9, 0..malformed_len);
        assert_eq!(
            validate_acpi_root_table(&malformed),
            Err(FirmwareTableError::InvalidEntryWidth)
        );

        let zero = make_acpi_root(b"RSDT", &[0]);
        assert_eq!(
            validate_acpi_root_table(&zero),
            Err(FirmwareTableError::InvalidAddress)
        );

        let mut bad_checksum = make_acpi_root(b"RSDT", &[0x1000]);
        bad_checksum[9] ^= 1;
        assert_eq!(
            validate_acpi_root_table(&bad_checksum),
            Err(FirmwareTableError::InvalidChecksum)
        );
    }

    #[test]
    fn parses_smbios_32_bit_entry_point_and_validates_intermediate_checksum() {
        let bytes = make_smbios_v2_entry(12, 2);
        let parsed = parse_smbios_entry_point(&bytes).expect("valid SMBIOS 2.x entry point");
        assert_eq!(parsed.kind, SmbiosEntryPointKind::V2_32Bit);
        assert_eq!(parsed.table_address, 0x0012_3000);
        assert_eq!(parsed.structure_count, Some(2));

        let mut bad_intermediate = bytes;
        bad_intermediate[21] ^= 1;
        set_checksum(&mut bad_intermediate, 4, 0..31);
        assert_eq!(
            parse_smbios_entry_point(&bad_intermediate),
            Err(FirmwareTableError::InvalidChecksum)
        );
    }

    #[test]
    fn parses_smbios_64_bit_entry_point_and_enforces_bounds() {
        let bytes = make_smbios_v3_entry(1024);
        let parsed = parse_smbios_entry_point(&bytes).expect("valid SMBIOS 3.x entry point");
        assert_eq!(parsed.kind, SmbiosEntryPointKind::V3_64Bit);
        assert_eq!(parsed.table_size_limit, 1024);

        let mut too_large = make_smbios_v3_entry((MAX_SMBIOS_TABLE_BYTES + 1) as u32);
        let too_large_len = too_large.len();
        set_checksum(&mut too_large, 5, 0..too_large_len);
        assert_eq!(
            parse_smbios_entry_point(&too_large),
            Err(FirmwareTableError::LengthLimitExceeded)
        );
    }

    #[test]
    fn rejects_invalid_smbios_signatures_reserved_and_addresses() {
        let mut bad_signature = make_smbios_v2_entry(12, 2);
        bad_signature[16] = b'X';
        let bad_signature_len = bad_signature.len();
        set_checksum(&mut bad_signature, 4, 0..bad_signature_len);
        assert_eq!(
            parse_smbios_entry_point(&bad_signature),
            Err(FirmwareTableError::InvalidSignature)
        );

        let mut reserved = make_smbios_v3_entry(64);
        reserved[11] = 1;
        let reserved_len = reserved.len();
        set_checksum(&mut reserved, 5, 0..reserved_len);
        assert_eq!(
            parse_smbios_entry_point(&reserved),
            Err(FirmwareTableError::InvalidReservedField)
        );

        let mut zero_address = make_smbios_v3_entry(64);
        zero_address[16..24].fill(0);
        let zero_address_len = zero_address.len();
        set_checksum(&mut zero_address, 5, 0..zero_address_len);
        assert_eq!(
            parse_smbios_entry_point(&zero_address),
            Err(FirmwareTableError::InvalidAddress)
        );
    }

    #[test]
    fn validates_smbios_table_count_handles_and_end_marker() {
        let table = make_smbios_table(&[0x0100]);
        let eps = parse_smbios_entry_point(&make_smbios_v2_entry(table.len() as u16, 2))
            .expect("valid EPS");
        let summary = validate_smbios_table(&table, &eps).expect("valid SMBIOS table");
        assert_eq!(summary.structure_count, 2);
        assert_eq!(summary.consumed_bytes as usize, table.len());
        assert_eq!(summary.trailing_bytes, 0);
        assert!(summary.end_marker_present);
    }

    #[test]
    fn rejects_duplicate_smbios_handles_and_count_mismatch() {
        let duplicate = make_smbios_table(&[0x0100, 0x0100]);
        let eps = parse_smbios_entry_point(&make_smbios_v2_entry(duplicate.len() as u16, 3))
            .expect("valid EPS");
        assert_eq!(
            validate_smbios_table(&duplicate, &eps),
            Err(FirmwareTableError::DuplicateHandle)
        );

        let table = make_smbios_table(&[0x0100]);
        let wrong_count = parse_smbios_entry_point(&make_smbios_v2_entry(table.len() as u16, 3))
            .expect("valid EPS");
        assert_eq!(
            validate_smbios_table(&table, &wrong_count),
            Err(FirmwareTableError::StructureCountMismatch)
        );
    }

    #[test]
    fn rejects_missing_smbios_string_terminator_and_end_marker() {
        let no_strings_terminator = [0_u8, 4, 0, 1, 0];
        let eps = parse_smbios_entry_point(&make_smbios_v2_entry(5, 1)).expect("valid EPS");
        assert_eq!(
            validate_smbios_table(&no_strings_terminator, &eps),
            Err(FirmwareTableError::MissingStringTerminator)
        );

        let no_end = vec![0_u8, 4, 0, 1, 0, 0];
        let no_end_eps = parse_smbios_entry_point(&make_smbios_v2_entry(6, 1)).expect("valid EPS");
        assert_eq!(
            validate_smbios_table(&no_end, &no_end_eps),
            Err(FirmwareTableError::MissingEndOfTable)
        );
    }

    #[test]
    fn smbios_2x_accepts_fixed_table_padding_after_end_marker() {
        let mut table = make_smbios_table(&[0x0300]);
        table.extend_from_slice(&[0xaa, 0xbb, 0xcc]);
        let eps = parse_smbios_entry_point(&make_smbios_v2_entry(
            u16::try_from(table.len()).unwrap(),
            2,
        ))
        .expect("valid EPS");
        let summary = validate_smbios_table(&table, &eps)
            .expect("SMBIOS type-127 marker may precede the fixed table-buffer end");

        assert_eq!(summary.structure_count, 2);
        assert_eq!(summary.consumed_bytes as usize, table.len() - 3);
        assert_eq!(summary.trailing_bytes, 3);
        assert!(summary.end_marker_present);
    }

    #[test]
    fn smbios_2_0_and_2_1_use_declared_count_and_length_without_type_127() {
        let table = vec![0x04, 0x04, 0x00, 0x03, 0x00, 0x00];
        for minor_version in [0, 1] {
            let mut eps = make_smbios_v2_entry(u16::try_from(table.len()).unwrap(), 1);
            eps[6] = 2;
            eps[7] = minor_version;
            let eps_len = eps.len();
            set_checksum(&mut eps, 4, 0..eps_len);
            let parsed = parse_smbios_entry_point(&eps).expect("valid pre-2.2 SMBIOS EPS");
            let summary = validate_smbios_table(&table, &parsed)
                .expect("SMBIOS versions before 2.2 predate the type-127 end marker");

            assert_eq!(summary.structure_count, 1);
            assert_eq!(summary.consumed_bytes as usize, table.len());
            assert_eq!(summary.trailing_bytes, 0);
            assert!(!summary.end_marker_present);
        }
    }

    #[test]
    fn smbios_end_marker_accepts_a_larger_formatted_area() {
        let mut table = make_smbios_table(&[0x0400]);
        let marker_offset = table.len() - 6;
        table[marker_offset + 1] = 5;
        table.insert(marker_offset + 4, 0x5a);
        let eps =
            parse_smbios_entry_point(&make_smbios_v3_entry(1024)).expect("valid SMBIOS 3.x EPS");
        let summary = validate_smbios_table(&table, &eps)
            .expect("Type 127 has a variable length in the SMBIOS specification");

        assert!(summary.end_marker_present);
        assert_eq!(summary.trailing_bytes, 0);
    }

    #[test]
    fn smbios_3_table_stops_at_end_marker_within_declared_maximum() {
        let table = make_smbios_table(&[0x0200]);
        let eps = parse_smbios_entry_point(&make_smbios_v3_entry(1024)).expect("valid EPS");
        let summary = validate_smbios_table(&table, &eps).expect("valid SMBIOS 3 table");
        assert_eq!(summary.structure_count, 2);
        assert_eq!(summary.consumed_bytes as usize, table.len());
        assert_eq!(summary.trailing_bytes, 0);
        assert!(summary.end_marker_present);
    }
}
