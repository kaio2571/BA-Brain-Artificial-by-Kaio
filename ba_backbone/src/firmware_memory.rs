// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Memory-map-backed range validation for firmware-advertised tables.
//!
//! This module proves only that a bounded physical-address interval is fully
//! contained in one UEFI memory descriptor whose type is permitted for the
//! requested table class. It does not create a virtual mapping, read bytes,
//! validate a checksum, retain a pointer, or grant authority to dereference it.

use crate::firmware_tables::{MAX_ACPI_TABLE_BYTES, MAX_SMBIOS_TABLE_BYTES};
use crate::UEFI_PAGE_SIZE_BYTES;

pub const EFI_MEMORY_TYPE_BOOT_SERVICES_DATA: u32 = 4;
pub const EFI_MEMORY_TYPE_RUNTIME_SERVICES_DATA: u32 = 6;
pub const EFI_MEMORY_TYPE_ACPI_RECLAIM: u32 = 9;
pub const EFI_MEMORY_TYPE_ACPI_NON_VOLATILE: u32 = 10;

pub const MAX_FIRMWARE_MEMORY_DESCRIPTORS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirmwareRangePurpose {
    /// ACPI RSDP and System Description Tables.
    AcpiTable,
    /// UEFI SMBIOS Configuration Table entry point and structure table.
    SmbiosTable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareMemoryRegion {
    pub physical_start: u64,
    pub page_count: u64,
    pub memory_type: u32,
}

impl FirmwareMemoryRegion {
    #[must_use]
    pub const fn new(physical_start: u64, page_count: u64, memory_type: u32) -> Self {
        Self {
            physical_start,
            page_count,
            memory_type,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareRangeCoverage {
    pub physical_start: u64,
    pub length: u32,
    pub descriptor_start: u64,
    /// Exclusive end of the descriptor; u128 represents the valid 2^64 endpoint.
    pub descriptor_end_exclusive: u128,
    pub memory_type: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirmwareRangeError {
    NullAddress,
    ZeroLength,
    LengthLimitExceeded,
    AddressOverflow,
    TooManyDescriptors,
    InvalidDescriptor,
    NotMapped,
    DisallowedMemoryType,
    RangeCrossesDescriptorBoundary,
    OverlappingDescriptors,
}

fn memory_type_allowed(purpose: FirmwareRangePurpose, memory_type: u32) -> bool {
    match purpose {
        FirmwareRangePurpose::AcpiTable => {
            memory_type == EFI_MEMORY_TYPE_ACPI_RECLAIM
                || memory_type == EFI_MEMORY_TYPE_ACPI_NON_VOLATILE
        }
        FirmwareRangePurpose::SmbiosTable => {
            memory_type == EFI_MEMORY_TYPE_BOOT_SERVICES_DATA
                || memory_type == EFI_MEMORY_TYPE_RUNTIME_SERVICES_DATA
                || memory_type == EFI_MEMORY_TYPE_ACPI_RECLAIM
                || memory_type == EFI_MEMORY_TYPE_ACPI_NON_VOLATILE
        }
    }
}

/// Prove complete coverage of a physical range using one permitted UEFI
/// memory-map descriptor.
///
/// Requiring one descriptor is intentionally conservative: H0.4 does not
/// join adjacent regions or infer a compatible mapping across descriptor
/// boundaries. The caller must capture and keep the memory-map snapshot alive
/// for the duration of this check. The returned value is metadata only.
pub fn validate_firmware_memory_range<I>(
    physical_start: u64,
    length: usize,
    purpose: FirmwareRangePurpose,
    descriptors: I,
) -> Result<FirmwareRangeCoverage, FirmwareRangeError>
where
    I: IntoIterator<Item = FirmwareMemoryRegion>,
{
    if physical_start == 0 {
        return Err(FirmwareRangeError::NullAddress);
    }
    if length == 0 {
        return Err(FirmwareRangeError::ZeroLength);
    }

    let maximum_length = match purpose {
        FirmwareRangePurpose::AcpiTable => MAX_ACPI_TABLE_BYTES,
        FirmwareRangePurpose::SmbiosTable => MAX_SMBIOS_TABLE_BYTES,
    };
    if length > maximum_length {
        return Err(FirmwareRangeError::LengthLimitExceeded);
    }

    // A valid interval may end exactly at 2^64 (the final byte-addressable
    // page). Use u128 for exclusive endpoints so that boundary is representable.
    let address_space_end = u128::from(u64::MAX) + 1;
    let range_end = u128::from(physical_start)
        .checked_add(u128::try_from(length).map_err(|_| FirmwareRangeError::LengthLimitExceeded)?)
        .filter(|end| *end <= address_space_end)
        .ok_or(FirmwareRangeError::AddressOverflow)?;

    let mut descriptor_count = 0_usize;
    let mut matching: Option<FirmwareRangeCoverage> = None;

    for descriptor in descriptors {
        descriptor_count = descriptor_count.saturating_add(1);
        if descriptor_count > MAX_FIRMWARE_MEMORY_DESCRIPTORS {
            return Err(FirmwareRangeError::TooManyDescriptors);
        }

        if descriptor.page_count == 0 || descriptor.physical_start % UEFI_PAGE_SIZE_BYTES != 0 {
            return Err(FirmwareRangeError::InvalidDescriptor);
        }

        let descriptor_bytes = u128::from(descriptor.page_count)
            .checked_mul(u128::from(UEFI_PAGE_SIZE_BYTES))
            .ok_or(FirmwareRangeError::InvalidDescriptor)?;
        let descriptor_start = u128::from(descriptor.physical_start);
        let descriptor_end = descriptor_start
            .checked_add(descriptor_bytes)
            .filter(|end| *end <= address_space_end)
            .ok_or(FirmwareRangeError::InvalidDescriptor)?;

        let intersects = descriptor_start < range_end
            && u128::from(physical_start) < descriptor_end;
        if !intersects {
            continue;
        }

        if descriptor_start > u128::from(physical_start) || descriptor_end < range_end {
            return Err(FirmwareRangeError::RangeCrossesDescriptorBoundary);
        }

        if !memory_type_allowed(purpose, descriptor.memory_type) {
            return Err(FirmwareRangeError::DisallowedMemoryType);
        }

        if matching.is_some() {
            return Err(FirmwareRangeError::OverlappingDescriptors);
        }

        matching = Some(FirmwareRangeCoverage {
            physical_start,
            length: u32::try_from(length).map_err(|_| FirmwareRangeError::LengthLimitExceeded)?,
            descriptor_start: descriptor.physical_start,
            descriptor_end_exclusive: descriptor_end,
            memory_type: descriptor.memory_type,
        });
    }

    matching.ok_or(FirmwareRangeError::NotMapped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn region(start: u64, pages: u64, memory_type: u32) -> FirmwareMemoryRegion {
        FirmwareMemoryRegion::new(start, pages, memory_type)
    }

    #[test]
    fn acpi_range_requires_acpi_reclaim_or_nvs_memory() {
        let start = 0x10_0000;
        let reclaim = [region(start, 2, EFI_MEMORY_TYPE_ACPI_RECLAIM)];
        let nvs = [region(start, 2, EFI_MEMORY_TYPE_ACPI_NON_VOLATILE)];

        assert_eq!(
            validate_firmware_memory_range(
                start + 0x100,
                36,
                FirmwareRangePurpose::AcpiTable,
                reclaim
            )
            .unwrap()
            .memory_type,
            EFI_MEMORY_TYPE_ACPI_RECLAIM
        );
        assert_eq!(
            validate_firmware_memory_range(start + 0x100, 36, FirmwareRangePurpose::AcpiTable, nvs)
                .unwrap()
                .memory_type,
            EFI_MEMORY_TYPE_ACPI_NON_VOLATILE
        );
    }

    #[test]
    fn smbios_range_accepts_only_uefi_configuration_table_memory_types() {
        let start = 0x20_0000;
        for memory_type in [
            EFI_MEMORY_TYPE_BOOT_SERVICES_DATA,
            EFI_MEMORY_TYPE_RUNTIME_SERVICES_DATA,
            EFI_MEMORY_TYPE_ACPI_RECLAIM,
            EFI_MEMORY_TYPE_ACPI_NON_VOLATILE,
        ] {
            let map = [region(start, 2, memory_type)];
            assert_eq!(
                validate_firmware_memory_range(
                    start + 0x80,
                    31,
                    FirmwareRangePurpose::SmbiosTable,
                    map
                )
                .unwrap()
                .memory_type,
                memory_type
            );
        }
    }

    #[test]
    fn acpi_rejects_smbios_only_and_general_ram_types() {
        for memory_type in [
            EFI_MEMORY_TYPE_BOOT_SERVICES_DATA,
            EFI_MEMORY_TYPE_RUNTIME_SERVICES_DATA,
            7,  // conventional
            11, // MMIO
            0,  // reserved
        ] {
            let map = [region(0x30_0000, 2, memory_type)];
            assert_eq!(
                validate_firmware_memory_range(0x30_0100, 20, FirmwareRangePurpose::AcpiTable, map),
                Err(FirmwareRangeError::DisallowedMemoryType)
            );
        }
    }

    #[test]
    fn rejects_null_zero_length_and_oversized_requests() {
        let map = [region(0x40_0000, 2048, EFI_MEMORY_TYPE_ACPI_RECLAIM)];
        assert_eq!(
            validate_firmware_memory_range(0, 20, FirmwareRangePurpose::AcpiTable, map),
            Err(FirmwareRangeError::NullAddress)
        );
        assert_eq!(
            validate_firmware_memory_range(0x40_0000, 0, FirmwareRangePurpose::AcpiTable, map),
            Err(FirmwareRangeError::ZeroLength)
        );
        assert_eq!(
            validate_firmware_memory_range(
                0x40_0000,
                MAX_ACPI_TABLE_BYTES + 1,
                FirmwareRangePurpose::AcpiTable,
                map
            ),
            Err(FirmwareRangeError::LengthLimitExceeded)
        );
        assert_eq!(
            validate_firmware_memory_range(
                0x40_0000,
                MAX_SMBIOS_TABLE_BYTES + 1,
                FirmwareRangePurpose::SmbiosTable,
                map
            ),
            Err(FirmwareRangeError::LengthLimitExceeded)
        );
    }

    #[test]
    fn rejects_physical_address_overflow() {
        let map = [region(
            u64::MAX & !(UEFI_PAGE_SIZE_BYTES - 1),
            1,
            EFI_MEMORY_TYPE_ACPI_RECLAIM,
        )];
        assert_eq!(
            validate_firmware_memory_range(u64::MAX - 7, 20, FirmwareRangePurpose::AcpiTable, map),
            Err(FirmwareRangeError::AddressOverflow)
        );
    }

    #[test]
    fn requires_the_entire_range_to_be_covered_by_one_descriptor() {
        let start = 0x50_0000;
        let adjacent = [
            region(start, 1, EFI_MEMORY_TYPE_ACPI_RECLAIM),
            region(
                start + UEFI_PAGE_SIZE_BYTES,
                1,
                EFI_MEMORY_TYPE_ACPI_RECLAIM,
            ),
        ];
        assert_eq!(
            validate_firmware_memory_range(
                start + UEFI_PAGE_SIZE_BYTES - 8,
                36,
                FirmwareRangePurpose::AcpiTable,
                adjacent
            ),
            Err(FirmwareRangeError::RangeCrossesDescriptorBoundary)
        );
    }

    #[test]
    fn rejects_gaps_and_unmapped_ranges() {
        let map = [region(0x60_0000, 1, EFI_MEMORY_TYPE_ACPI_RECLAIM)];
        assert_eq!(
            validate_firmware_memory_range(0x60_1000, 16, FirmwareRangePurpose::AcpiTable, map),
            Err(FirmwareRangeError::NotMapped)
        );
    }

    #[test]
    fn rejects_overlapping_descriptors_that_cover_the_same_pointer() {
        let map = [
            region(0x70_0000, 2, EFI_MEMORY_TYPE_ACPI_RECLAIM),
            region(0x70_0000, 1, EFI_MEMORY_TYPE_ACPI_RECLAIM),
        ];
        assert_eq!(
            validate_firmware_memory_range(0x70_0100, 32, FirmwareRangePurpose::AcpiTable, map),
            Err(FirmwareRangeError::OverlappingDescriptors)
        );
    }

    #[test]
    fn rejects_invalid_descriptor_geometry_and_overflow() {
        let zero_pages = [region(0x80_0000, 0, EFI_MEMORY_TYPE_ACPI_RECLAIM)];
        assert_eq!(
            validate_firmware_memory_range(
                0x80_0000,
                16,
                FirmwareRangePurpose::AcpiTable,
                zero_pages
            ),
            Err(FirmwareRangeError::InvalidDescriptor)
        );

        let unaligned = [region(0x80_0001, 1, EFI_MEMORY_TYPE_ACPI_RECLAIM)];
        assert_eq!(
            validate_firmware_memory_range(
                0x80_0001,
                16,
                FirmwareRangePurpose::AcpiTable,
                unaligned
            ),
            Err(FirmwareRangeError::InvalidDescriptor)
        );

        let overflow = [region(
            0xffff_ffff_ffff_f000,
            2,
            EFI_MEMORY_TYPE_ACPI_RECLAIM,
        )];
        assert_eq!(
            validate_firmware_memory_range(
                0xffff_ffff_ffff_f000,
                16,
                FirmwareRangePurpose::AcpiTable,
                overflow
            ),
            Err(FirmwareRangeError::InvalidDescriptor)
        );
    }

    #[test]
    fn refuses_unbounded_memory_map_descriptor_counts() {
        let descriptors: Vec<_> = (0..=MAX_FIRMWARE_MEMORY_DESCRIPTORS)
            .map(|index| {
                region(
                    0x90_0000 + u64::try_from(index).unwrap() * UEFI_PAGE_SIZE_BYTES,
                    1,
                    EFI_MEMORY_TYPE_ACPI_RECLAIM,
                )
            })
            .collect();
        assert_eq!(
            validate_firmware_memory_range(
                0x90_0000,
                16,
                FirmwareRangePurpose::AcpiTable,
                descriptors
            ),
            Err(FirmwareRangeError::TooManyDescriptors)
        );
    }

    #[test]
    fn accepts_a_valid_range_ending_exactly_at_the_u64_address_space_boundary() {
        let descriptor_start = u64::MAX & !(UEFI_PAGE_SIZE_BYTES - 1);
        let map = [region(
            descriptor_start,
            1,
            EFI_MEMORY_TYPE_ACPI_RECLAIM,
        )];
        let range_start = u64::MAX - 15;
        let coverage = validate_firmware_memory_range(
            range_start,
            16,
            FirmwareRangePurpose::AcpiTable,
            map,
        )
        .unwrap();

        assert_eq!(coverage.physical_start, range_start);
        assert_eq!(coverage.length, 16);
        assert_eq!(coverage.descriptor_start, descriptor_start);
        assert_eq!(coverage.descriptor_end_exclusive, u128::from(u64::MAX) + 1);
    }

    #[test]
    fn result_reports_descriptor_coverage_not_a_dereference_capability() {
        let start = 0xa0_0000;
        let map = [region(start, 4, EFI_MEMORY_TYPE_ACPI_NON_VOLATILE)];
        let coverage =
            validate_firmware_memory_range(start + 0x200, 36, FirmwareRangePurpose::AcpiTable, map)
                .unwrap();

        assert_eq!(coverage.physical_start, start + 0x200);
        assert_eq!(coverage.length, 36);
        assert_eq!(coverage.descriptor_start, start);
        assert_eq!(
            coverage.descriptor_end_exclusive,
            start + 4 * UEFI_PAGE_SIZE_BYTES
        );
        assert_eq!(coverage.memory_type, EFI_MEMORY_TYPE_ACPI_NON_VOLATILE);
    }

    #[test]
    fn adjacent_descriptors_do_not_get_joined_even_when_types_match() {
        let start = 0xb0_0000;
        let map = [
            region(start, 1, EFI_MEMORY_TYPE_ACPI_RECLAIM),
            region(
                start + UEFI_PAGE_SIZE_BYTES,
                1,
                EFI_MEMORY_TYPE_ACPI_RECLAIM,
            ),
        ];
        assert_eq!(
            validate_firmware_memory_range(
                start + UEFI_PAGE_SIZE_BYTES - 4,
                16,
                FirmwareRangePurpose::AcpiTable,
                map
            ),
            Err(FirmwareRangeError::RangeCrossesDescriptorBoundary)
        );
    }
}
