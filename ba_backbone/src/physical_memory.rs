// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Ownership and lifecycle contract for bounded, read-only firmware mappings.
//!
//! H0.4.1 separates range validation from the mechanism that creates a CPU
//! mapping. This module prepares page-aligned requests and validates a
//! provider's mapping receipt; it does not map physical memory itself.
//! A platform adapter must implement the unsafe mapping contract below.

use core::num::NonZeroU64;

use crate::firmware_memory::{
    validate_firmware_memory_range, FirmwareMemoryRegion, FirmwareRangeCoverage,
    FirmwareRangeError, FirmwareRangePurpose,
};
use crate::firmware_tables::MAX_SMBIOS_TABLE_BYTES;
use crate::UEFI_PAGE_SIZE_BYTES;

/// Maximum page-aligned mapping size, including the largest firmware table
/// and its worst-case leading page offset.
pub const MAX_FIRMWARE_MAPPING_WINDOW_BYTES: usize =
    MAX_SMBIOS_TABLE_BYTES + UEFI_PAGE_SIZE_BYTES as usize;

/// Identifies one immutable UEFI memory-map snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemoryMapRevision(NonZeroU64);

impl MemoryMapRevision {
    #[must_use]
    pub fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(Self)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

/// Errors while preparing a physical mapping request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappingRequestError {
    FirmwareRange(FirmwareRangeError),
    WindowOutsideValidatedDescriptor,
    WindowTooLarge,
    AddressOverflow,
}

/// A validated request for one exact, page-aligned, read-only mapping window.
///
/// Fields are private so callers cannot fabricate a request without passing
/// the UEFI memory-map range validator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedFirmwareMappingRequest {
    coverage: FirmwareRangeCoverage,
    snapshot_revision: MemoryMapRevision,
    window_physical_start: u64,
    window_length: usize,
    table_offset: usize,
}

impl ValidatedFirmwareMappingRequest {
    #[must_use]
    pub const fn coverage(&self) -> FirmwareRangeCoverage {
        self.coverage
    }

    #[must_use]
    pub const fn snapshot_revision(&self) -> MemoryMapRevision {
        self.snapshot_revision
    }

    #[must_use]
    pub const fn window_physical_start(&self) -> u64 {
        self.window_physical_start
    }

    #[must_use]
    pub const fn window_length(&self) -> usize {
        self.window_length
    }

    #[must_use]
    pub const fn table_offset(&self) -> usize {
        self.table_offset
    }

    #[must_use]
    pub const fn table_length(&self) -> usize {
        self.coverage.length as usize
    }
}

/// Prepare a request after proving that the complete table interval fits
/// inside one allowed descriptor in the supplied memory-map snapshot.
///
/// The mapping window is rounded outward to 4 KiB pages, but it may not extend
/// beyond the descriptor that validated the table interval. Adjacent
/// descriptors are never joined.
pub fn prepare_read_only_mapping<I>(
    physical_start: u64,
    table_length: usize,
    purpose: FirmwareRangePurpose,
    snapshot_revision: MemoryMapRevision,
    descriptors: I,
) -> Result<ValidatedFirmwareMappingRequest, MappingRequestError>
where
    I: IntoIterator<Item = FirmwareMemoryRegion>,
{
    let coverage =
        validate_firmware_memory_range(physical_start, table_length, purpose, descriptors)
            .map_err(MappingRequestError::FirmwareRange)?;

    let page_size = u128::from(UEFI_PAGE_SIZE_BYTES);
    let table_start = u128::from(physical_start);
    let table_end = table_start
        .checked_add(u128::from(coverage.length))
        .ok_or(MappingRequestError::AddressOverflow)?;

    let window_start = table_start - (table_start % page_size);
    let window_end = align_up(table_end, page_size).ok_or(MappingRequestError::AddressOverflow)?;

    if window_start < u128::from(coverage.descriptor_start)
        || window_end > coverage.descriptor_end_exclusive
    {
        return Err(MappingRequestError::WindowOutsideValidatedDescriptor);
    }

    let window_length = usize::try_from(
        window_end
            .checked_sub(window_start)
            .ok_or(MappingRequestError::AddressOverflow)?,
    )
    .map_err(|_| MappingRequestError::WindowTooLarge)?;

    if window_length == 0 || window_length > MAX_FIRMWARE_MAPPING_WINDOW_BYTES {
        return Err(MappingRequestError::WindowTooLarge);
    }

    let window_physical_start =
        u64::try_from(window_start).map_err(|_| MappingRequestError::AddressOverflow)?;
    let table_offset = usize::try_from(table_start - window_start)
        .map_err(|_| MappingRequestError::AddressOverflow)?;

    Ok(ValidatedFirmwareMappingRequest {
        coverage,
        snapshot_revision,
        window_physical_start,
        window_length,
        table_offset,
    })
}

fn align_up(value: u128, alignment: u128) -> Option<u128> {
    let remainder = value % alignment;
    if remainder == 0 {
        Some(value)
    } else {
        value.checked_add(alignment - remainder)
    }
}

/// Runtime contract failures after a mapping provider returns a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappingContractError {
    PhysicalStartMismatch,
    WindowLengthMismatch,
    SnapshotRevisionMismatch,
    TableSliceOutsideWindow,
}

/// Failure from the provider or from validation of its mapping receipt.
#[derive(Debug, PartialEq, Eq)]
pub enum MappingAcquireError<E> {
    Provider(E),
    Contract(MappingContractError),
}

/// A provider-owned, immutable view of a mapped physical window.
///
/// # Safety
///
/// An implementation must uphold all of the following for the entire
/// lifetime of each returned reference:
///
/// - physical_start identifies the physical byte represented by bytes()[0],
///   and the bytes are physically contiguous for their full length;
/// - bytes() is backed by the mapping described by this object, is stable,
///   valid to read, and has no writable alias while this object is alive;
/// - the mapping covers exactly the reported physical window and is removed
///   or made inaccessible when the mapping object is dropped;
/// - snapshot_revision identifies the exact memory-map snapshot used to
///   validate the mapping, and the provider rejects stale snapshots;
/// - the mapping does not target MMIO, device registers, or memory outside
///   the descriptor and purpose validated by the request;
/// - mapping and reading do not modify firmware table bytes.
pub unsafe trait ReadOnlyMappedWindow {
    fn physical_start(&self) -> u64;
    fn snapshot_revision(&self) -> MemoryMapRevision;
    fn bytes(&self) -> &[u8];
}

/// Platform-specific mechanism that acquires bounded read-only mappings.
///
/// Implementations must revalidate that the request's snapshot is still the
/// current snapshot at acquisition time. The returned guard must own the
/// mapping lifetime; dropping it releases the mapping and its resources.
/// Implementations must not silently widen a mapping request.
pub trait PhysicalMemoryMapper {
    type Error;
    type Mapping<'a>: ReadOnlyMappedWindow
    where
        Self: 'a;

    fn map_read_only<'a>(
        &'a self,
        request: &ValidatedFirmwareMappingRequest,
    ) -> Result<Self::Mapping<'a>, Self::Error>;
}

/// RAII lease for one verified read-only physical mapping.
///
/// The provider's mapping guard is owned by this lease. Dropping the lease
/// releases the mapping. Only the exact table interval is exposed; page
/// padding remains inaccessible through this API.
pub struct ReadOnlyMappingLease<M> {
    mapping: M,
    request: ValidatedFirmwareMappingRequest,
}

/// Acquire and verify a provider mapping. On any contract mismatch, the
/// provider guard is dropped before the error is returned.
pub fn acquire_read_only_mapping<'a, P>(
    mapper: &'a P,
    request: ValidatedFirmwareMappingRequest,
) -> Result<ReadOnlyMappingLease<P::Mapping<'a>>, MappingAcquireError<P::Error>>
where
    P: PhysicalMemoryMapper,
{
    let mapping = mapper
        .map_read_only(&request)
        .map_err(MappingAcquireError::Provider)?;

    if mapping.physical_start() != request.window_physical_start {
        return Err(MappingAcquireError::Contract(
            MappingContractError::PhysicalStartMismatch,
        ));
    }

    if mapping.bytes().len() != request.window_length {
        return Err(MappingAcquireError::Contract(
            MappingContractError::WindowLengthMismatch,
        ));
    }

    if mapping.snapshot_revision() != request.snapshot_revision {
        return Err(MappingAcquireError::Contract(
            MappingContractError::SnapshotRevisionMismatch,
        ));
    }

    let table_end = request
        .table_offset
        .checked_add(request.table_length())
        .ok_or(MappingAcquireError::Contract(
            MappingContractError::TableSliceOutsideWindow,
        ))?;
    if table_end > mapping.bytes().len() {
        return Err(MappingAcquireError::Contract(
            MappingContractError::TableSliceOutsideWindow,
        ));
    }

    Ok(ReadOnlyMappingLease { mapping, request })
}

impl<M> ReadOnlyMappingLease<M>
where
    M: ReadOnlyMappedWindow,
{
    #[must_use]
    pub const fn request(&self) -> &ValidatedFirmwareMappingRequest {
        &self.request
    }

    #[must_use]
    pub fn table_bytes(&self) -> &[u8] {
        let start = self.request.table_offset;
        let end = start + self.request.table_length();
        &self.mapping.bytes()[start..end]
    }

    /// Explicitly release the mapping before the surrounding boot phase ends.
    pub fn release(self) {
        drop(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firmware_tables::MAX_ACPI_TABLE_BYTES;
    use core::cell::Cell;
    use std::vec::Vec;

    const TEST_START: u64 = 0x10_0000;
    const TEST_REVISION: u64 = 7;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Fault {
        None,
        PhysicalStart,
        WindowLength,
        SnapshotRevision,
    }

    struct FakeMapper {
        fault: Fault,
        drops: Cell<usize>,
    }

    struct FakeMapping<'a> {
        physical_start: u64,
        revision: MemoryMapRevision,
        bytes: Vec<u8>,
        drops: &'a Cell<usize>,
    }

    impl Drop for FakeMapping<'_> {
        fn drop(&mut self) {
            self.drops.set(self.drops.get() + 1);
        }
    }

    // SAFETY: the test mapping owns an immutable Vec for its full lifetime,
    // reports the exact synthetic physical window, and has no writable alias.
    unsafe impl ReadOnlyMappedWindow for FakeMapping<'_> {
        fn physical_start(&self) -> u64 {
            self.physical_start
        }

        fn snapshot_revision(&self) -> MemoryMapRevision {
            self.revision
        }

        fn bytes(&self) -> &[u8] {
            &self.bytes
        }
    }

    impl PhysicalMemoryMapper for FakeMapper {
        type Error = ();
        type Mapping<'a>
            = FakeMapping<'a>
        where
            Self: 'a;

        fn map_read_only<'a>(
            &'a self,
            request: &ValidatedFirmwareMappingRequest,
        ) -> Result<Self::Mapping<'a>, Self::Error> {
            let physical_start = match self.fault {
                Fault::PhysicalStart => request.window_physical_start + UEFI_PAGE_SIZE_BYTES,
                _ => request.window_physical_start,
            };
            let length = match self.fault {
                Fault::WindowLength => request.window_length.saturating_sub(1),
                _ => request.window_length,
            };
            let revision = match self.fault {
                Fault::SnapshotRevision => MemoryMapRevision::new(TEST_REVISION + 1).unwrap(),
                _ => request.snapshot_revision,
            };

            let bytes = (0..length)
                .map(|index| u8::try_from(index % 251).unwrap())
                .collect();

            Ok(FakeMapping {
                physical_start,
                revision,
                bytes,
                drops: &self.drops,
            })
        }
    }

    fn descriptors() -> [FirmwareMemoryRegion; 1] {
        [FirmwareMemoryRegion::new(
            TEST_START,
            4,
            crate::firmware_memory::EFI_MEMORY_TYPE_ACPI_RECLAIM,
        )]
    }

    fn request(physical_start: u64, length: usize) -> ValidatedFirmwareMappingRequest {
        prepare_read_only_mapping(
            physical_start,
            length,
            FirmwareRangePurpose::AcpiTable,
            MemoryMapRevision::new(TEST_REVISION).unwrap(),
            descriptors(),
        )
        .unwrap()
    }

    fn mapper(fault: Fault) -> FakeMapper {
        FakeMapper {
            fault,
            drops: Cell::new(0),
        }
    }

    #[test]
    fn rounds_the_mapping_window_outward_to_page_boundaries() {
        let request = request(TEST_START + 0x123, 0x456);

        assert_eq!(request.window_physical_start(), TEST_START);
        assert_eq!(request.window_length(), UEFI_PAGE_SIZE_BYTES as usize);
        assert_eq!(request.table_offset(), 0x123);
        assert_eq!(request.table_length(), 0x456);
        assert_eq!(request.snapshot_revision().get(), TEST_REVISION);
    }

    #[test]
    fn maps_a_table_crossing_one_page_without_crossing_its_descriptor() {
        let request = request(TEST_START + 0xff0, 64);

        assert_eq!(request.window_physical_start(), TEST_START);
        assert_eq!(request.window_length(), 2 * UEFI_PAGE_SIZE_BYTES as usize);
        assert_eq!(request.table_offset(), 0xff0);
    }

    #[test]
    fn rejects_a_zero_snapshot_revision() {
        assert!(MemoryMapRevision::new(0).is_none());
    }

    #[test]
    fn exact_table_bytes_are_exposed_without_page_padding() {
        let mapper = mapper(Fault::None);
        let request = request(TEST_START + 0x120, 48);
        let lease = acquire_read_only_mapping(&mapper, request).unwrap();

        let expected: Vec<u8> = (0x120..0x120 + 48)
            .map(|index| u8::try_from(index % 251).unwrap())
            .collect();
        assert_eq!(lease.table_bytes(), expected.as_slice());
        assert_eq!(lease.table_bytes().len(), 48);
        assert_eq!(
            lease.request().coverage().physical_start,
            TEST_START + 0x120
        );
    }

    #[test]
    fn a_valid_lease_releases_its_mapping_when_dropped() {
        let mapper = mapper(Fault::None);
        let lease = acquire_read_only_mapping(&mapper, request(TEST_START + 8, 16)).unwrap();

        assert_eq!(mapper.drops.get(), 0);
        drop(lease);
        assert_eq!(mapper.drops.get(), 1);
    }

    #[test]
    fn explicit_release_drops_the_mapping_guard() {
        let mapper = mapper(Fault::None);
        let lease = acquire_read_only_mapping(&mapper, request(TEST_START + 8, 16)).unwrap();

        lease.release();
        assert_eq!(mapper.drops.get(), 1);
    }

    #[test]
    fn mismatched_physical_start_fails_closed_and_releases_mapping() {
        let mapper = mapper(Fault::PhysicalStart);
        let result = acquire_read_only_mapping(&mapper, request(TEST_START + 8, 16));

        assert!(matches!(
            result,
            Err(MappingAcquireError::Contract(
                MappingContractError::PhysicalStartMismatch
            ))
        ));
        assert_eq!(mapper.drops.get(), 1);
    }

    #[test]
    fn mismatched_window_length_fails_closed_and_releases_mapping() {
        let mapper = mapper(Fault::WindowLength);
        let result = acquire_read_only_mapping(&mapper, request(TEST_START + 8, 16));

        assert!(matches!(
            result,
            Err(MappingAcquireError::Contract(
                MappingContractError::WindowLengthMismatch
            ))
        ));
        assert_eq!(mapper.drops.get(), 1);
    }

    #[test]
    fn mismatched_snapshot_revision_fails_closed_and_releases_mapping() {
        let mapper = mapper(Fault::SnapshotRevision);
        let result = acquire_read_only_mapping(&mapper, request(TEST_START + 8, 16));

        assert!(matches!(
            result,
            Err(MappingAcquireError::Contract(
                MappingContractError::SnapshotRevisionMismatch
            ))
        ));
        assert_eq!(mapper.drops.get(), 1);
    }

    #[test]
    fn accepts_a_page_ending_exactly_at_the_u64_address_space_boundary() {
        let final_page = u64::MAX & !(UEFI_PAGE_SIZE_BYTES - 1);
        let descriptor = [FirmwareMemoryRegion::new(
            final_page,
            1,
            crate::firmware_memory::EFI_MEMORY_TYPE_ACPI_RECLAIM,
        )];
        let request = prepare_read_only_mapping(
            u64::MAX - 15,
            16,
            FirmwareRangePurpose::AcpiTable,
            MemoryMapRevision::new(TEST_REVISION).unwrap(),
            descriptor,
        )
        .unwrap();

        assert_eq!(request.window_physical_start(), final_page);
        assert_eq!(request.window_length(), UEFI_PAGE_SIZE_BYTES as usize);
        assert_eq!(request.table_offset(), UEFI_PAGE_SIZE_BYTES as usize - 16);
    }

    #[test]
    fn mapping_request_rejects_ranges_crossing_adjacent_descriptors() {
        let adjacent = [
            FirmwareMemoryRegion::new(
                TEST_START,
                1,
                crate::firmware_memory::EFI_MEMORY_TYPE_ACPI_RECLAIM,
            ),
            FirmwareMemoryRegion::new(
                TEST_START + UEFI_PAGE_SIZE_BYTES,
                1,
                crate::firmware_memory::EFI_MEMORY_TYPE_ACPI_RECLAIM,
            ),
        ];
        let result = prepare_read_only_mapping(
            TEST_START + UEFI_PAGE_SIZE_BYTES - 8,
            16,
            FirmwareRangePurpose::AcpiTable,
            MemoryMapRevision::new(TEST_REVISION).unwrap(),
            adjacent,
        );

        assert!(matches!(
            result,
            Err(MappingRequestError::FirmwareRange(
                FirmwareRangeError::RangeCrossesDescriptorBoundary
            ))
        ));
    }

    #[test]
    fn provider_failure_is_preserved_without_fabricating_a_lease() {
        struct FailedMapper;

        impl PhysicalMemoryMapper for FailedMapper {
            type Error = &'static str;
            type Mapping<'a>
                = FakeMapping<'a>
            where
                Self: 'a;

            fn map_read_only<'a>(
                &'a self,
                _request: &ValidatedFirmwareMappingRequest,
            ) -> Result<Self::Mapping<'a>, Self::Error> {
                Err("mapping unavailable")
            }
        }

        let result = acquire_read_only_mapping(&FailedMapper, request(TEST_START + 8, 16));

        assert!(matches!(
            result,
            Err(MappingAcquireError::Provider("mapping unavailable"))
        ));
    }

    #[test]
    fn table_window_never_exceeds_the_documented_global_limit() {
        let descriptor = [FirmwareMemoryRegion::new(
            TEST_START,
            (MAX_ACPI_TABLE_BYTES as u64 / UEFI_PAGE_SIZE_BYTES) + 2,
            crate::firmware_memory::EFI_MEMORY_TYPE_ACPI_RECLAIM,
        )];
        let request = prepare_read_only_mapping(
            TEST_START + 1,
            MAX_ACPI_TABLE_BYTES,
            FirmwareRangePurpose::AcpiTable,
            MemoryMapRevision::new(TEST_REVISION).unwrap(),
            descriptor,
        )
        .unwrap();

        assert_eq!(
            request.window_length(),
            MAX_ACPI_TABLE_BYTES + UEFI_PAGE_SIZE_BYTES as usize
        );
        assert!(request.window_length() <= MAX_FIRMWARE_MAPPING_WINDOW_BYTES);
    }

    #[test]
    fn largest_smbios_table_at_last_page_offset_fits_the_window_limit() {
        let descriptor = [FirmwareMemoryRegion::new(
            TEST_START,
            (MAX_SMBIOS_TABLE_BYTES as u64 / UEFI_PAGE_SIZE_BYTES) + 1,
            crate::firmware_memory::EFI_MEMORY_TYPE_BOOT_SERVICES_DATA,
        )];
        let request = prepare_read_only_mapping(
            TEST_START + UEFI_PAGE_SIZE_BYTES - 1,
            MAX_SMBIOS_TABLE_BYTES,
            FirmwareRangePurpose::SmbiosTable,
            MemoryMapRevision::new(TEST_REVISION).unwrap(),
            descriptor,
        )
        .unwrap();

        assert_eq!(
            request.window_length(),
            MAX_SMBIOS_TABLE_BYTES + UEFI_PAGE_SIZE_BYTES as usize
        );
        assert!(request.window_length() <= MAX_FIRMWARE_MAPPING_WINDOW_BYTES);
    }

    #[test]
    fn mapping_window_length_is_never_zero() {
        let request = request(TEST_START, 1);
        assert!(request.window_length() > 0);
        assert_eq!(request.table_length(), 1);
    }
}
