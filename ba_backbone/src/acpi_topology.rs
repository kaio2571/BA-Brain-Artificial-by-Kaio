// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, read-only ACPI platform-topology table validation.
//!
//! This module consumes caller-supplied byte slices only. It never maps,
//! dereferences, retains, or reads a physical firmware address and it does not
//! program APICs, PCI configuration space, memory controllers, or devices.
//! The resulting summaries are observations, not authority grants.

use crate::firmware_tables::{
    parse_acpi_table_header, AcpiTableHeader, FirmwareTableError, ACPI_SDT_HEADER_LEN,
};

pub const MADT_FIXED_LEN: usize = ACPI_SDT_HEADER_LEN + 8;
pub const SRAT_FIXED_LEN: usize = ACPI_SDT_HEADER_LEN + 12;
pub const SLIT_FIXED_LEN: usize = ACPI_SDT_HEADER_LEN + 8;
pub const MCFG_FIXED_LEN: usize = ACPI_SDT_HEADER_LEN + 8;

pub const MAX_ACPI_SUBTABLES: usize = 1024;
pub const MAX_SLIT_LOCALITIES: u64 = 256;
pub const MAX_MCFG_ALLOCATIONS: usize = 256;

const MPS_INTI_FLAGS_MASK: u16 = 0x000f;
const MCFG_BUS_WINDOW_BYTES: u128 = 1 << 20;
const U64_ADDRESS_SPACE_END: u128 = u64::MAX as u128 + 1;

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

fn all_zero(bytes: &[u8]) -> bool {
    bytes.iter().all(|byte| *byte == 0)
}

fn acpi_table(
    bytes: &[u8],
    signature: [u8; 4],
    minimum_length: usize,
) -> Result<(&[u8], AcpiTableHeader), FirmwareTableError> {
    let header = parse_acpi_table_header(bytes, Some(signature))?;
    let length = usize::try_from(header.length).map_err(|_| FirmwareTableError::InvalidLength)?;
    if length < minimum_length {
        return Err(FirmwareTableError::InvalidLength);
    }
    let table = bytes.get(..length).ok_or(FirmwareTableError::Truncated)?;
    Ok((table, header))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcpiSubtable<'a> {
    pub kind: u8,
    bytes: &'a [u8],
}

impl<'a> AcpiSubtable<'a> {
    /// Complete record, including its type and length bytes.
    #[must_use]
    pub const fn bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

fn subtable_at<'a>(
    bytes: &'a [u8],
    offset: usize,
) -> Result<Option<(AcpiSubtable<'a>, usize)>, FirmwareTableError> {
    if offset == bytes.len() {
        return Ok(None);
    }

    let header_end = offset
        .checked_add(2)
        .ok_or(FirmwareTableError::InvalidLength)?;
    let header = bytes
        .get(offset..header_end)
        .ok_or(FirmwareTableError::Truncated)?;
    let length = usize::from(header[1]);
    if length < 2 {
        return Err(FirmwareTableError::InvalidStructureLength);
    }
    let end = offset
        .checked_add(length)
        .ok_or(FirmwareTableError::InvalidLength)?;
    let record = bytes
        .get(offset..end)
        .ok_or(FirmwareTableError::Truncated)?;
    Ok(Some((
        AcpiSubtable {
            kind: header[0],
            bytes: record,
        },
        length,
    )))
}

/// Iterator over records after a successful full-table validation.
#[derive(Debug, Clone)]
pub struct AcpiSubtableIter<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> AcpiSubtableIter<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }
}

impl<'a> Iterator for AcpiSubtableIter<'a> {
    type Item = AcpiSubtable<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let (record, length) = subtable_at(self.bytes, self.offset).ok()??;
        self.offset = self.offset.checked_add(length)?;
        Some(record)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MadtSummary {
    pub local_apic_address: u32,
    pub flags: u32,
    pub subtable_count: u16,
    pub local_apic_processor_count: u16,
    pub io_apic_count: u16,
    pub interrupt_source_override_count: u16,
    pub nmi_source_count: u16,
    pub local_apic_nmi_count: u16,
    pub local_apic_address_override: Option<u64>,
    pub x2apic_processor_count: u16,
    pub x2apic_nmi_count: u16,
    pub unknown_subtable_count: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MadtTable<'a> {
    subtables: &'a [u8],
    pub summary: MadtSummary,
}

impl<'a> MadtTable<'a> {
    #[must_use]
    pub fn subtables(&self) -> AcpiSubtableIter<'a> {
        AcpiSubtableIter::new(self.subtables)
    }
}

fn validate_mps_inti_flags(flags: u16) -> Result<(), FirmwareTableError> {
    if flags & !MPS_INTI_FLAGS_MASK != 0 {
        return Err(FirmwareTableError::InvalidReservedField);
    }
    let polarity = flags & 0b11;
    let trigger = (flags >> 2) & 0b11;
    if polarity == 0b10 || trigger == 0b10 {
        return Err(FirmwareTableError::InvalidReservedField);
    }
    Ok(())
}

fn validate_local_apic_flags(flags: u32) -> Result<(), FirmwareTableError> {
    if flags & !0b11 != 0 || (flags & 0b01 != 0 && flags & 0b10 != 0) {
        return Err(FirmwareTableError::InvalidReservedField);
    }
    Ok(())
}

fn increment(value: &mut u16) -> Result<(), FirmwareTableError> {
    *value = value
        .checked_add(1)
        .ok_or(FirmwareTableError::TooManyEntries)?;
    Ok(())
}

fn validate_madt_record(
    record: AcpiSubtable<'_>,
    summary: &mut MadtSummary,
) -> Result<(), FirmwareTableError> {
    let bytes = record.bytes;
    let expected_length = match record.kind {
        0 => Some(8),
        1 => Some(12),
        2 => Some(10),
        3 => Some(8),
        4 => Some(6),
        5 => Some(12),
        9 => Some(16),
        10 => Some(12),
        _ => None,
    };
    if let Some(expected) = expected_length {
        if bytes.len() != expected {
            return Err(FirmwareTableError::InvalidStructureLength);
        }
    } else {
        increment(&mut summary.unknown_subtable_count)?;
        return Ok(());
    }

    match record.kind {
        0 => {
            validate_local_apic_flags(read_u32(bytes, 4)?)?;
            increment(&mut summary.local_apic_processor_count)?;
        }
        1 => {
            if bytes[3] != 0 || read_u32(bytes, 4)? == 0 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            increment(&mut summary.io_apic_count)?;
        }
        2 => {
            if bytes[2] != 0 || bytes[3] > 15 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            validate_mps_inti_flags(read_u16(bytes, 8)?)?;
            increment(&mut summary.interrupt_source_override_count)?;
        }
        3 => {
            validate_mps_inti_flags(read_u16(bytes, 2)?)?;
            increment(&mut summary.nmi_source_count)?;
        }
        4 => {
            validate_mps_inti_flags(read_u16(bytes, 3)?)?;
            if bytes[5] > 1 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            increment(&mut summary.local_apic_nmi_count)?;
        }
        5 => {
            if !all_zero(&bytes[2..4]) || read_u64(bytes, 4)? == 0 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            if summary.local_apic_address_override.is_some() {
                return Err(FirmwareTableError::InvalidStructureLength);
            }
            summary.local_apic_address_override = Some(read_u64(bytes, 4)?);
        }
        9 => {
            if !all_zero(&bytes[2..4]) {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            validate_local_apic_flags(read_u32(bytes, 8)?)?;
            increment(&mut summary.x2apic_processor_count)?;
        }
        10 => {
            validate_mps_inti_flags(read_u16(bytes, 2)?)?;
            if bytes[8] > 1 || !all_zero(&bytes[9..12]) {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            increment(&mut summary.x2apic_nmi_count)?;
        }
        _ => return Err(FirmwareTableError::InvalidStructureLength),
    }
    Ok(())
}

/// Validate the MADT fixed header and bounded APIC subtable stream.
///
/// Unknown record types are skipped only after their two-byte header and
/// complete declared length have been checked. Their contents remain opaque.
pub fn parse_madt(bytes: &[u8]) -> Result<MadtTable<'_>, FirmwareTableError> {
    let (table, header) = acpi_table(bytes, *b"APIC", MADT_FIXED_LEN)?;
    if header.revision == 0 {
        return Err(FirmwareTableError::UnsupportedRevision);
    }
    let local_apic_address = read_u32(table, ACPI_SDT_HEADER_LEN)?;
    let flags = read_u32(table, ACPI_SDT_HEADER_LEN + 4)?;
    if flags & !1 != 0 {
        return Err(FirmwareTableError::InvalidReservedField);
    }

    let subtables = &table[MADT_FIXED_LEN..];
    let mut summary = MadtSummary {
        local_apic_address,
        flags,
        ..MadtSummary::default()
    };
    let mut offset = 0_usize;
    while let Some((record, length)) = subtable_at(subtables, offset)? {
        if usize::from(summary.subtable_count) >= MAX_ACPI_SUBTABLES {
            return Err(FirmwareTableError::TooManyEntries);
        }
        validate_madt_record(record, &mut summary)?;
        increment(&mut summary.subtable_count)?;
        offset = offset
            .checked_add(length)
            .ok_or(FirmwareTableError::InvalidLength)?;
    }
    if local_apic_address == 0 && summary.local_apic_address_override.is_none() {
        return Err(FirmwareTableError::InvalidAddress);
    }

    Ok(MadtTable { subtables, summary })
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SratSummary {
    pub subtable_count: u16,
    pub processor_local_apic_affinity_count: u16,
    pub memory_affinity_count: u16,
    pub processor_x2apic_affinity_count: u16,
    pub gicc_affinity_count: u16,
    pub its_affinity_count: u16,
    pub generic_initiator_count: u16,
    pub generic_port_count: u16,
    pub unknown_subtable_count: u16,
    pub maximum_proximity_domain: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SratTable<'a> {
    subtables: &'a [u8],
    pub summary: SratSummary,
}

impl<'a> SratTable<'a> {
    #[must_use]
    pub fn subtables(&self) -> AcpiSubtableIter<'a> {
        AcpiSubtableIter::new(self.subtables)
    }
}

fn update_max_proximity_domain(summary: &mut SratSummary, domain: u32) {
    summary.maximum_proximity_domain = Some(
        summary
            .maximum_proximity_domain
            .map_or(domain, |current| current.max(domain)),
    );
}

fn validate_srat_record(
    record: AcpiSubtable<'_>,
    summary: &mut SratSummary,
) -> Result<(), FirmwareTableError> {
    let bytes = record.bytes;
    let expected_length = match record.kind {
        0 => Some(16),
        1 => Some(40),
        2 => Some(24),
        3 => Some(18),
        4 => Some(12),
        5 | 6 => Some(32),
        _ => None,
    };
    if let Some(expected) = expected_length {
        if bytes.len() != expected {
            return Err(FirmwareTableError::InvalidStructureLength);
        }
    } else {
        increment(&mut summary.unknown_subtable_count)?;
        return Ok(());
    }

    match record.kind {
        0 => {
            let domain = u32::from(bytes[2])
                | (u32::from(bytes[9]) << 8)
                | (u32::from(bytes[10]) << 16)
                | (u32::from(bytes[11]) << 24);
            if read_u32(bytes, 4)? & !1 != 0 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            update_max_proximity_domain(summary, domain);
            increment(&mut summary.processor_local_apic_affinity_count)?;
        }
        1 => {
            if !all_zero(&bytes[6..8]) || !all_zero(&bytes[24..28]) || !all_zero(&bytes[32..40]) {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            let domain = read_u32(bytes, 2)?;
            let base = read_u64(bytes, 8)?;
            let length = read_u64(bytes, 16)?;
            let flags = read_u32(bytes, 28)?;
            if flags & !0b111 != 0 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            if length > 0 {
                let end = u128::from(base) + u128::from(length);
                if end > U64_ADDRESS_SPACE_END {
                    return Err(FirmwareTableError::AddressOverflow);
                }
            } else if flags & 1 != 0 {
                return Err(FirmwareTableError::InvalidLength);
            }
            update_max_proximity_domain(summary, domain);
            increment(&mut summary.memory_affinity_count)?;
        }
        2 => {
            if !all_zero(&bytes[2..4]) || !all_zero(&bytes[20..24]) {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            let flags = read_u32(bytes, 12)?;
            if flags & !1 != 0 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            update_max_proximity_domain(summary, read_u32(bytes, 4)?);
            increment(&mut summary.processor_x2apic_affinity_count)?;
        }
        3 => {
            let flags = read_u32(bytes, 10)?;
            if flags & !1 != 0 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            update_max_proximity_domain(summary, read_u32(bytes, 2)?);
            increment(&mut summary.gicc_affinity_count)?;
        }
        4 => {
            if !all_zero(&bytes[6..8]) {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            update_max_proximity_domain(summary, read_u32(bytes, 2)?);
            increment(&mut summary.its_affinity_count)?;
        }
        5 | 6 => {
            if bytes[2] != 0 || !all_zero(&bytes[28..32]) {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            let handle_type = bytes[3];
            if handle_type > 1 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            if handle_type == 0 {
                if !all_zero(&bytes[20..24]) {
                    return Err(FirmwareTableError::InvalidReservedField);
                }
            } else if !all_zero(&bytes[12..24]) {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            let flags = read_u32(bytes, 24)?;
            if flags & !0b11 != 0 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
            update_max_proximity_domain(summary, read_u32(bytes, 4)?);
            if record.kind == 5 {
                increment(&mut summary.generic_initiator_count)?;
            } else {
                increment(&mut summary.generic_port_count)?;
            }
        }
        _ => return Err(FirmwareTableError::InvalidStructureLength),
    }
    Ok(())
}

/// Validate SRAT reserved fields and bounded processor/memory affinity records.
///
/// The returned maximum proximity-domain value is descriptive only; it does
/// not prove that processor IDs, devices, or memory ranges are usable.
pub fn parse_srat(bytes: &[u8]) -> Result<SratTable<'_>, FirmwareTableError> {
    let (table, header) = acpi_table(bytes, *b"SRAT", SRAT_FIXED_LEN)?;
    if header.revision == 0 {
        return Err(FirmwareTableError::UnsupportedRevision);
    }
    if read_u32(table, ACPI_SDT_HEADER_LEN)? != 1
        || !all_zero(&table[ACPI_SDT_HEADER_LEN + 4..SRAT_FIXED_LEN])
    {
        return Err(FirmwareTableError::InvalidReservedField);
    }

    let subtables = &table[SRAT_FIXED_LEN..];
    let mut summary = SratSummary::default();
    let mut offset = 0_usize;
    while let Some((record, length)) = subtable_at(subtables, offset)? {
        if usize::from(summary.subtable_count) >= MAX_ACPI_SUBTABLES {
            return Err(FirmwareTableError::TooManyEntries);
        }
        validate_srat_record(record, &mut summary)?;
        increment(&mut summary.subtable_count)?;
        offset = offset
            .checked_add(length)
            .ok_or(FirmwareTableError::InvalidLength)?;
    }

    Ok(SratTable { subtables, summary })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlitTable<'a> {
    pub locality_count: u64,
    distances: &'a [u8],
}

impl<'a> SlitTable<'a> {
    /// Return the asymmetric relative distance from one locality index to another.
    #[must_use]
    pub fn relative_distance(&self, from: u64, to: u64) -> Option<u8> {
        if from >= self.locality_count || to >= self.locality_count {
            return None;
        }
        let index = from.checked_mul(self.locality_count)?.checked_add(to)?;
        self.distances.get(usize::try_from(index).ok()?).copied()
    }

    #[must_use]
    pub const fn distances(&self) -> &'a [u8] {
        self.distances
    }
}

/// Validate the complete SLIT matrix with a bounded locality count.
///
/// The specification permits asymmetric distances and uses 255 for an
/// unreachable locality. Diagonal entries must be 10; off-diagonal values
/// below 10 are reserved.
pub fn parse_slit(bytes: &[u8]) -> Result<SlitTable<'_>, FirmwareTableError> {
    let (table, header) = acpi_table(bytes, *b"SLIT", SLIT_FIXED_LEN)?;
    if header.revision != 1 {
        return Err(FirmwareTableError::UnsupportedRevision);
    }
    let locality_count = read_u64(table, ACPI_SDT_HEADER_LEN)?;
    if locality_count == 0 {
        return Err(FirmwareTableError::InvalidLength);
    }
    if locality_count > MAX_SLIT_LOCALITIES {
        return Err(FirmwareTableError::LengthLimitExceeded);
    }
    let matrix_length = locality_count
        .checked_mul(locality_count)
        .ok_or(FirmwareTableError::LengthLimitExceeded)?;
    let matrix_length =
        usize::try_from(matrix_length).map_err(|_| FirmwareTableError::LengthLimitExceeded)?;
    let expected_length = SLIT_FIXED_LEN
        .checked_add(matrix_length)
        .ok_or(FirmwareTableError::LengthLimitExceeded)?;
    if table.len() != expected_length {
        return Err(FirmwareTableError::InvalidLength);
    }
    let distances = &table[SLIT_FIXED_LEN..];
    let locality_count_usize =
        usize::try_from(locality_count).map_err(|_| FirmwareTableError::LengthLimitExceeded)?;
    for row in 0..locality_count_usize {
        for column in 0..locality_count_usize {
            let value = distances[row * locality_count_usize + column];
            if row == column {
                if value != 10 {
                    return Err(FirmwareTableError::InvalidReservedField);
                }
            } else if value < 10 {
                return Err(FirmwareTableError::InvalidReservedField);
            }
        }
    }

    Ok(SlitTable {
        locality_count,
        distances,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McfgAllocation {
    pub base_address: u64,
    pub segment_group: u16,
    pub start_bus: u8,
    pub end_bus: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McfgTable<'a> {
    allocations: &'a [u8],
    pub allocation_count: u16,
}

impl<'a> McfgTable<'a> {
    /// Read a previously validated allocation record without accessing ECAM.
    #[must_use]
    pub fn allocation(&self, index: usize) -> Option<McfgAllocation> {
        if index >= usize::from(self.allocation_count) {
            return None;
        }
        let offset = index.checked_mul(16)?;
        let bytes = self.allocations.get(offset..offset.checked_add(16)?)?;
        Some(McfgAllocation {
            base_address: u64::from_le_bytes(bytes.get(0..8)?.try_into().ok()?),
            segment_group: u16::from_le_bytes(bytes.get(8..10)?.try_into().ok()?),
            start_bus: *bytes.get(10)?,
            end_bus: *bytes.get(11)?,
        })
    }
}

fn allocation_start(allocation: McfgAllocation) -> Result<u128, FirmwareTableError> {
    let offset = u128::from(allocation.start_bus)
        .checked_mul(MCFG_BUS_WINDOW_BYTES)
        .ok_or(FirmwareTableError::AddressOverflow)?;
    u128::from(allocation.base_address)
        .checked_add(offset)
        .filter(|value| *value <= U64_ADDRESS_SPACE_END)
        .ok_or(FirmwareTableError::AddressOverflow)
}

fn allocation_end_exclusive(allocation: McfgAllocation) -> Result<u128, FirmwareTableError> {
    let bus_count = u128::from(allocation.end_bus) + 1;
    let bytes = bus_count
        .checked_mul(MCFG_BUS_WINDOW_BYTES)
        .ok_or(FirmwareTableError::AddressOverflow)?;
    let end = u128::from(allocation.base_address)
        .checked_add(bytes)
        .filter(|value| *value <= U64_ADDRESS_SPACE_END)
        .ok_or(FirmwareTableError::AddressOverflow)?;
    Ok(end)
}

/// Validate MCFG allocation windows. This records ECAM metadata only; it never
/// reads or writes PCI configuration space.
pub fn parse_mcfg(bytes: &[u8]) -> Result<McfgTable<'_>, FirmwareTableError> {
    let (table, header) = acpi_table(bytes, *b"MCFG", MCFG_FIXED_LEN)?;
    if header.revision != 1 {
        return Err(FirmwareTableError::UnsupportedRevision);
    }
    if !all_zero(&table[ACPI_SDT_HEADER_LEN..MCFG_FIXED_LEN]) {
        return Err(FirmwareTableError::InvalidReservedField);
    }
    let allocations = &table[MCFG_FIXED_LEN..];
    if allocations.is_empty() || !allocations.len().is_multiple_of(16) {
        return Err(FirmwareTableError::InvalidEntryWidth);
    }
    let allocation_count = allocations.len() / 16;
    if allocation_count > MAX_MCFG_ALLOCATIONS {
        return Err(FirmwareTableError::TooManyEntries);
    }

    let mut previous = [None; MAX_MCFG_ALLOCATIONS];
    for index in 0..allocation_count {
        let offset = index
            .checked_mul(16)
            .ok_or(FirmwareTableError::InvalidLength)?;
        let record = allocations
            .get(offset..offset + 16)
            .ok_or(FirmwareTableError::Truncated)?;
        let allocation = McfgAllocation {
            base_address: read_u64(record, 0)?,
            segment_group: read_u16(record, 8)?,
            start_bus: record[10],
            end_bus: record[11],
        };
        if !all_zero(&record[12..16]) {
            return Err(FirmwareTableError::InvalidReservedField);
        }
        if allocation.base_address == 0
            || !allocation
                .base_address
                .is_multiple_of(MCFG_BUS_WINDOW_BYTES as u64)
            || allocation.start_bus > allocation.end_bus
        {
            return Err(FirmwareTableError::InvalidAddress);
        }
        let current_end = allocation_end_exclusive(allocation)?;
        for prior in previous[..index].iter().flatten().copied() {
            let prior_end = allocation_end_exclusive(prior)?;
            if prior.segment_group == allocation.segment_group {
                return Err(FirmwareTableError::InvalidStructureLength);
            }
            let current_start = allocation_start(allocation)?;
            let prior_start = allocation_start(prior)?;
            if current_start < prior_end && prior_start < current_end {
                return Err(FirmwareTableError::InvalidAddress);
            }
        }
        previous[index] = Some(allocation);
    }

    Ok(McfgTable {
        allocations,
        allocation_count: u16::try_from(allocation_count)
            .map_err(|_| FirmwareTableError::TooManyEntries)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn make_table(signature: [u8; 4], revision: u8, body: &[u8]) -> Vec<u8> {
        let length = ACPI_SDT_HEADER_LEN + body.len();
        let mut table = vec![0_u8; length];
        table[..4].copy_from_slice(&signature);
        table[4..8].copy_from_slice(&u32::try_from(length).unwrap().to_le_bytes());
        table[8] = revision;
        table[ACPI_SDT_HEADER_LEN..].copy_from_slice(body);
        let sum = table
            .iter()
            .fold(0_u8, |total, byte| total.wrapping_add(*byte));
        table[9] = 0_u8.wrapping_sub(sum);
        table
    }

    fn madt(entries: &[u8], local_apic_address: u32) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&local_apic_address.to_le_bytes());
        body.extend_from_slice(&1_u32.to_le_bytes());
        body.extend_from_slice(entries);
        make_table(*b"APIC", 5, &body)
    }

    fn srat(entries: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&1_u32.to_le_bytes());
        body.extend_from_slice(&[0; 8]);
        body.extend_from_slice(entries);
        make_table(*b"SRAT", 3, &body)
    }

    fn slit(localities: u64, distances: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&localities.to_le_bytes());
        body.extend_from_slice(distances);
        make_table(*b"SLIT", 1, &body)
    }

    fn mcfg(records: &[u8]) -> Vec<u8> {
        let mut body = vec![0_u8; 8];
        body.extend_from_slice(records);
        make_table(*b"MCFG", 1, &body)
    }

    fn record(kind: u8, length: u8) -> Vec<u8> {
        let mut bytes = vec![0_u8; usize::from(length)];
        bytes[0] = kind;
        bytes[1] = length;
        bytes
    }

    #[test]
    fn madt_validates_and_summarizes_apic_records() {
        let mut entries = record(0, 8);
        entries[2] = 3;
        entries[3] = 7;
        entries[4] = 1;
        let mut io_apic = record(1, 12);
        io_apic[2] = 2;
        io_apic[4..8].copy_from_slice(&0xfec0_0000_u32.to_le_bytes());
        entries.extend_from_slice(&io_apic);
        let mut x2apic = record(9, 16);
        x2apic[4..8].copy_from_slice(&256_u32.to_le_bytes());
        x2apic[8..12].copy_from_slice(&1_u32.to_le_bytes());
        x2apic[12..16].copy_from_slice(&9_u32.to_le_bytes());
        entries.extend_from_slice(&x2apic);
        entries.extend_from_slice(&[0xfe, 2]);

        let table = madt(&entries, 0xfee0_0000);
        let parsed = parse_madt(&table).unwrap();
        assert_eq!(parsed.summary.local_apic_processor_count, 1);
        assert_eq!(parsed.summary.io_apic_count, 1);
        assert_eq!(parsed.summary.x2apic_processor_count, 1);
        assert_eq!(parsed.summary.unknown_subtable_count, 1);
        assert_eq!(parsed.subtables().count(), 4);
    }

    #[test]
    fn madt_accepts_zero_legacy_apic_address_only_with_one_override() {
        let mut override_record = record(5, 12);
        override_record[4..12].copy_from_slice(&0x1_0000_0000_u64.to_le_bytes());
        let table = madt(&override_record, 0);
        let parsed = parse_madt(&table).unwrap();
        assert_eq!(
            parsed.summary.local_apic_address_override,
            Some(0x1_0000_0000)
        );
    }

    #[test]
    fn madt_rejects_missing_apic_address_without_override() {
        assert_eq!(
            parse_madt(&madt(&[], 0)).unwrap_err(),
            FirmwareTableError::InvalidAddress
        );
    }

    #[test]
    fn madt_rejects_duplicate_address_overrides() {
        let mut entries = record(5, 12);
        entries[4..12].copy_from_slice(&0xfee0_0000_u64.to_le_bytes());
        let duplicate = entries.clone();
        entries.extend_from_slice(&duplicate);
        assert_eq!(
            parse_madt(&madt(&entries, 0xfee0_0000)).unwrap_err(),
            FirmwareTableError::InvalidStructureLength
        );
    }

    #[test]
    fn madt_rejects_reserved_flags_and_invalid_mps_polarity() {
        let mut processor = record(0, 8);
        processor[4..8].copy_from_slice(&4_u32.to_le_bytes());
        assert_eq!(
            parse_madt(&madt(&processor, 0xfee0_0000)).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );

        let mut interrupt_override = record(2, 10);
        interrupt_override[8..10].copy_from_slice(&2_u16.to_le_bytes());
        assert_eq!(
            parse_madt(&madt(&interrupt_override, 0xfee0_0000)).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );
    }

    #[test]
    fn madt_rejects_truncated_and_zero_length_records() {
        assert_eq!(
            parse_madt(&madt(&[0, 8, 0, 0], 0xfee0_0000)).unwrap_err(),
            FirmwareTableError::Truncated
        );
        assert_eq!(
            parse_madt(&madt(&[0, 0], 0xfee0_0000)).unwrap_err(),
            FirmwareTableError::InvalidStructureLength
        );
    }

    #[test]
    fn madt_validates_interrupt_overrides_and_nmi_records() {
        let mut entries = record(2, 10);
        entries[3] = 9;
        entries[4..8].copy_from_slice(&33_u32.to_le_bytes());
        entries[8..10].copy_from_slice(&5_u16.to_le_bytes());

        let mut nmi_source = record(3, 8);
        nmi_source[2..4].copy_from_slice(&5_u16.to_le_bytes());
        nmi_source[4..8].copy_from_slice(&44_u32.to_le_bytes());
        entries.extend_from_slice(&nmi_source);

        let mut local_nmi = record(4, 6);
        local_nmi[2] = 7;
        local_nmi[3..5].copy_from_slice(&5_u16.to_le_bytes());
        local_nmi[5] = 1;
        entries.extend_from_slice(&local_nmi);

        let mut x2apic_nmi = record(10, 12);
        x2apic_nmi[2..4].copy_from_slice(&5_u16.to_le_bytes());
        x2apic_nmi[4..8].copy_from_slice(&0xffff_ffff_u32.to_le_bytes());
        x2apic_nmi[8] = 1;
        entries.extend_from_slice(&x2apic_nmi);

        let table = madt(&entries, 0xfee0_0000);
        let parsed = parse_madt(&table).unwrap();
        assert_eq!(parsed.summary.interrupt_source_override_count, 1);
        assert_eq!(parsed.summary.nmi_source_count, 1);
        assert_eq!(parsed.summary.local_apic_nmi_count, 1);
        assert_eq!(parsed.summary.x2apic_nmi_count, 1);
        assert_eq!(parsed.subtables().count(), 4);
    }

    #[test]
    fn madt_rejects_more_than_the_subtable_cap() {
        let mut entries = Vec::new();
        for _ in 0..=MAX_ACPI_SUBTABLES {
            entries.extend_from_slice(&[0xfe, 2]);
        }
        assert_eq!(
            parse_madt(&madt(&entries, 0xfee0_0000)).unwrap_err(),
            FirmwareTableError::TooManyEntries
        );
    }

    #[test]
    fn srat_validates_processor_memory_and_generic_affinity_records() {
        let mut entries = record(0, 16);
        entries[2] = 2;
        entries[4..8].copy_from_slice(&1_u32.to_le_bytes());

        let mut memory = record(1, 40);
        memory[2..6].copy_from_slice(&3_u32.to_le_bytes());
        memory[8..16].copy_from_slice(&0x1_0000_0000_u64.to_le_bytes());
        memory[16..24].copy_from_slice(&0x20_0000_u64.to_le_bytes());
        memory[28..32].copy_from_slice(&5_u32.to_le_bytes());
        entries.extend_from_slice(&memory);

        let mut x2apic = record(2, 24);
        x2apic[4..8].copy_from_slice(&4_u32.to_le_bytes());
        x2apic[12..16].copy_from_slice(&1_u32.to_le_bytes());
        entries.extend_from_slice(&x2apic);

        let table = srat(&entries);
        let parsed = parse_srat(&table).unwrap();
        assert_eq!(parsed.summary.processor_local_apic_affinity_count, 1);
        assert_eq!(parsed.summary.memory_affinity_count, 1);
        assert_eq!(parsed.summary.processor_x2apic_affinity_count, 1);
        assert_eq!(parsed.summary.maximum_proximity_domain, Some(4));
        assert_eq!(parsed.subtables().count(), 3);
    }

    #[test]
    fn srat_validates_gicc_its_and_generic_device_affinities() {
        let mut entries = record(3, 18);
        entries[2..6].copy_from_slice(&7_u32.to_le_bytes());
        entries[10..14].copy_from_slice(&1_u32.to_le_bytes());
        entries[14..18].copy_from_slice(&2_u32.to_le_bytes());

        let mut its = record(4, 12);
        its[2..6].copy_from_slice(&8_u32.to_le_bytes());
        its[8..12].copy_from_slice(&3_u32.to_le_bytes());
        entries.extend_from_slice(&its);

        let mut initiator = record(5, 32);
        initiator[3] = 0;
        initiator[4..8].copy_from_slice(&9_u32.to_le_bytes());
        initiator[8..16].copy_from_slice(b"ACPI0001");
        initiator[16..20].copy_from_slice(&1_u32.to_le_bytes());
        initiator[24..28].copy_from_slice(&3_u32.to_le_bytes());
        entries.extend_from_slice(&initiator);

        let mut port = record(6, 32);
        port[3] = 1;
        port[4..8].copy_from_slice(&10_u32.to_le_bytes());
        port[8..10].copy_from_slice(&2_u16.to_le_bytes());
        port[10..12].copy_from_slice(&0x1234_u16.to_le_bytes());
        port[24..28].copy_from_slice(&1_u32.to_le_bytes());
        entries.extend_from_slice(&port);

        let table = srat(&entries);
        let parsed = parse_srat(&table).unwrap();
        assert_eq!(parsed.summary.gicc_affinity_count, 1);
        assert_eq!(parsed.summary.its_affinity_count, 1);
        assert_eq!(parsed.summary.generic_initiator_count, 1);
        assert_eq!(parsed.summary.generic_port_count, 1);
        assert_eq!(parsed.summary.maximum_proximity_domain, Some(10));
        assert_eq!(parsed.subtables().count(), 4);
    }

    #[test]
    fn srat_rejects_invalid_generic_handle_type_reserved_bytes_and_flags() {
        let mut invalid_type = record(5, 32);
        invalid_type[3] = 2;
        assert_eq!(
            parse_srat(&srat(&invalid_type)).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );

        let mut invalid_acpi_handle = record(5, 32);
        invalid_acpi_handle[20] = 1;
        assert_eq!(
            parse_srat(&srat(&invalid_acpi_handle)).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );

        let mut invalid_pci_handle = record(6, 32);
        invalid_pci_handle[3] = 1;
        invalid_pci_handle[12] = 1;
        assert_eq!(
            parse_srat(&srat(&invalid_pci_handle)).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );

        let mut invalid_flags = record(6, 32);
        invalid_flags[24..28].copy_from_slice(&4_u32.to_le_bytes());
        assert_eq!(
            parse_srat(&srat(&invalid_flags)).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );
    }

    #[test]
    fn srat_rejects_invalid_fixed_header_reserved_fields() {
        let mut table = srat(&[]);
        table[ACPI_SDT_HEADER_LEN..ACPI_SDT_HEADER_LEN + 4].copy_from_slice(&0_u32.to_le_bytes());
        let sum = table
            .iter()
            .fold(0_u8, |total, byte| total.wrapping_add(*byte));
        table[9] = table[9].wrapping_sub(sum);
        assert_eq!(
            parse_srat(&table).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );
    }

    #[test]
    fn srat_rejects_reserved_processor_and_memory_fields() {
        let mut processor = record(2, 24);
        processor[2] = 1;
        assert_eq!(
            parse_srat(&srat(&processor)).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );

        let mut memory = record(1, 40);
        memory[24] = 1;
        assert_eq!(
            parse_srat(&srat(&memory)).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );
    }

    #[test]
    fn srat_rejects_reserved_flags_and_memory_range_overflow() {
        let mut memory_flags = record(1, 40);
        memory_flags[28..32].copy_from_slice(&8_u32.to_le_bytes());
        assert_eq!(
            parse_srat(&srat(&memory_flags)).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );

        let mut overflow = record(1, 40);
        overflow[8..16].copy_from_slice(&u64::MAX.to_le_bytes());
        overflow[16..24].copy_from_slice(&2_u64.to_le_bytes());
        assert_eq!(
            parse_srat(&srat(&overflow)).unwrap_err(),
            FirmwareTableError::AddressOverflow
        );
    }

    #[test]
    fn srat_rejects_enabled_zero_length_memory_affinity() {
        let mut memory = record(1, 40);
        memory[28..32].copy_from_slice(&1_u32.to_le_bytes());
        assert_eq!(
            parse_srat(&srat(&memory)).unwrap_err(),
            FirmwareTableError::InvalidLength
        );
    }

    #[test]
    fn srat_skips_bounded_unknown_records() {
        let entries = [0xee, 3, 0xaa];
        let table = srat(&entries);
        let parsed = parse_srat(&table).unwrap();
        assert_eq!(parsed.summary.unknown_subtable_count, 1);
        assert_eq!(parsed.subtables().count(), 1);
    }

    #[test]
    fn srat_rejects_more_than_the_subtable_cap() {
        let mut entries = Vec::new();
        for _ in 0..=MAX_ACPI_SUBTABLES {
            entries.extend_from_slice(&[0xee, 2]);
        }
        assert_eq!(
            parse_srat(&srat(&entries)).unwrap_err(),
            FirmwareTableError::TooManyEntries
        );
    }

    #[test]
    fn slit_preserves_asymmetric_distances_and_unreachable_values() {
        let table = slit(3, &[10, 20, 255, 21, 10, 30, 40, 31, 10]);
        let parsed = parse_slit(&table).unwrap();
        assert_eq!(parsed.locality_count, 3);
        assert_eq!(parsed.relative_distance(0, 1), Some(20));
        assert_eq!(parsed.relative_distance(1, 0), Some(21));
        assert_eq!(parsed.relative_distance(0, 2), Some(255));
        assert_eq!(parsed.relative_distance(3, 0), None);
    }

    #[test]
    fn slit_rejects_non_ten_diagonal_values_and_reserved_distances() {
        assert_eq!(
            parse_slit(&slit(2, &[9, 20, 20, 10])).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );
        assert_eq!(
            parse_slit(&slit(2, &[10, 9, 20, 10])).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );
    }

    #[test]
    fn slit_rejects_zero_or_excessive_localities() {
        assert_eq!(
            parse_slit(&slit(0, &[])).unwrap_err(),
            FirmwareTableError::InvalidLength
        );
        assert_eq!(
            parse_slit(&slit(MAX_SLIT_LOCALITIES + 1, &[])).unwrap_err(),
            FirmwareTableError::LengthLimitExceeded
        );
    }

    #[test]
    fn slit_rejects_matrix_length_mismatch_and_unsupported_revision() {
        assert_eq!(
            parse_slit(&slit(2, &[10, 20, 20])).unwrap_err(),
            FirmwareTableError::InvalidLength
        );
        let mut table = slit(1, &[10]);
        table[8] = 2;
        let sum = table
            .iter()
            .fold(0_u8, |total, byte| total.wrapping_add(*byte));
        table[9] = table[9].wrapping_sub(sum);
        assert_eq!(
            parse_slit(&table).unwrap_err(),
            FirmwareTableError::UnsupportedRevision
        );
    }

    fn mcfg_record(base: u64, segment: u16, start_bus: u8, end_bus: u8) -> Vec<u8> {
        let mut record = vec![0_u8; 16];
        record[..8].copy_from_slice(&base.to_le_bytes());
        record[8..10].copy_from_slice(&segment.to_le_bytes());
        record[10] = start_bus;
        record[11] = end_bus;
        record
    }

    #[test]
    fn mcfg_validates_and_exposes_allocation_metadata_without_ecam_access() {
        let mut entries = mcfg_record(0xe000_0000, 0, 0, 63);
        entries.extend_from_slice(&mcfg_record(0xe400_0000, 1, 0, 15));
        let table = mcfg(&entries);
        let parsed = parse_mcfg(&table).unwrap();
        assert_eq!(parsed.allocation_count, 2);
        assert_eq!(
            parsed.allocation(0),
            Some(McfgAllocation {
                base_address: 0xe000_0000,
                segment_group: 0,
                start_bus: 0,
                end_bus: 63,
            })
        );
        assert_eq!(parsed.allocation(2), None);
    }

    #[test]
    fn mcfg_rejects_reserved_header_or_record_bytes() {
        let mut table = mcfg(&mcfg_record(0xe000_0000, 0, 0, 1));
        table[ACPI_SDT_HEADER_LEN] = 1;
        let sum = table
            .iter()
            .fold(0_u8, |total, byte| total.wrapping_add(*byte));
        table[9] = table[9].wrapping_sub(sum);
        assert_eq!(
            parse_mcfg(&table).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );

        let mut entry = mcfg_record(0xe000_0000, 0, 0, 1);
        entry[12] = 1;
        assert_eq!(
            parse_mcfg(&mcfg(&entry)).unwrap_err(),
            FirmwareTableError::InvalidReservedField
        );
    }

    #[test]
    fn mcfg_rejects_unaligned_base_and_reversed_bus_range() {
        assert_eq!(
            parse_mcfg(&mcfg(&mcfg_record(0xe000_0001, 0, 0, 1))).unwrap_err(),
            FirmwareTableError::InvalidAddress
        );
        assert_eq!(
            parse_mcfg(&mcfg(&mcfg_record(0xe000_0000, 0, 2, 1))).unwrap_err(),
            FirmwareTableError::InvalidAddress
        );
    }

    #[test]
    fn mcfg_rejects_overlapping_bus_ranges_in_the_same_segment() {
        let mut entries = mcfg_record(0xe000_0000, 0, 0, 63);
        entries.extend_from_slice(&mcfg_record(0xe100_0000, 0, 32, 127));
        assert_eq!(
            parse_mcfg(&mcfg(&entries)).unwrap_err(),
            FirmwareTableError::InvalidStructureLength
        );
    }

    #[test]
    fn mcfg_rejects_duplicate_segment_groups_even_with_disjoint_bus_ranges() {
        let base = 0xe000_0000;
        let mut entries = mcfg_record(base, 0, 0, 63);
        entries.extend_from_slice(&mcfg_record(base, 0, 64, 127));
        assert_eq!(
            parse_mcfg(&mcfg(&entries)).unwrap_err(),
            FirmwareTableError::InvalidStructureLength
        );
    }

    #[test]
    fn mcfg_rejects_overlapping_ecam_physical_windows() {
        let mut entries = mcfg_record(0xe000_0000, 0, 0, 63);
        entries.extend_from_slice(&mcfg_record(0xe020_0000, 1, 0, 63));
        assert_eq!(
            parse_mcfg(&mcfg(&entries)).unwrap_err(),
            FirmwareTableError::InvalidAddress
        );
    }

    #[test]
    fn mcfg_rejects_ecam_window_overflow_and_empty_table() {
        let base = u64::MAX & !((MCFG_BUS_WINDOW_BYTES as u64) - 1);
        assert_eq!(
            parse_mcfg(&mcfg(&mcfg_record(base, 0, 0, 1))).unwrap_err(),
            FirmwareTableError::AddressOverflow
        );
        assert_eq!(
            parse_mcfg(&mcfg(&[])).unwrap_err(),
            FirmwareTableError::InvalidEntryWidth
        );
    }

    #[test]
    fn madt_parser_rejects_bad_acpi_checksum() {
        let mut table = madt(&[], 0xfee0_0000);
        table[20] ^= 1;
        assert_eq!(
            parse_madt(&table).unwrap_err(),
            FirmwareTableError::InvalidChecksum
        );
    }
}
