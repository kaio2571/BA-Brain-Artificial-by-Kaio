// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, read-only PCI configuration-space inventory and topology evidence.
//!
//! This module is platform-independent. A platform adapter supplies validated
//! PCI bus windows and an accessor that can only read aligned configuration
//! DWORDs. BARs, device memory, I/O ports, DMA, interrupts, and driver binding
//! are deliberately outside this discovery contract.

pub const MAX_ROOT_RESOURCE_DESCRIPTORS: usize = 32;
pub const MAX_PCI_BUS_WINDOWS: usize = 8;
pub const MAX_PCI_ROOT_BRIDGES: usize = 8;
pub const MAX_PCI_ROOT_BRIDGES: usize = 8;
pub const MAX_PCI_FUNCTIONS: usize = 512;
pub const MAX_PCI_CONFIG_READS: u32 = 32_768;

/// An inclusive PCI bus-number interval advertised by one firmware root bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PciBusWindow {
    pub first_bus: u8,
    pub last_bus: u8,
}

impl PciBusWindow {
    pub const EMPTY: Self = Self {
        first_bus: 0,
        last_bus: 0,
    };

    #[must_use]
    pub const fn new(first_bus: u8, last_bus: u8) -> Option<Self> {
        if first_bus <= last_bus {
            Some(Self {
                first_bus,
                last_bus,
            })
        } else {
            None
        }
    }

    #[must_use]
    pub const fn contains(self, bus: u8) -> bool {
        self.first_bus <= bus && bus <= self.last_bus
    }

    #[must_use]
    pub const fn overlaps(self, other: Self) -> bool {
        self.first_bus <= other.last_bus && other.first_bus <= self.last_bus
    }

    #[must_use]
    pub const fn bus_count(self) -> u16 {
        self.last_bus as u16 - self.first_bus as u16 + 1
    }
}

/// Fixed-capacity list of non-overlapping root-bridge bus windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PciBusWindows {
    entries: [PciBusWindow; MAX_PCI_BUS_WINDOWS],
    len: usize,
}

impl Default for PciBusWindows {
    fn default() -> Self {
        Self {
            entries: [PciBusWindow::EMPTY; MAX_PCI_BUS_WINDOWS],
            len: 0,
        }
    }
}

impl PciBusWindows {
    fn push(&mut self, window: PciBusWindow) -> Result<(), PciResourceListError> {
        if self.entries[..self.len]
            .iter()
            .any(|existing| existing.overlaps(window))
        {
            return Err(PciResourceListError::OverlappingBusWindows);
        }
        if self.len == MAX_PCI_BUS_WINDOWS {
            return Err(PciResourceListError::TooManyBusWindows);
        }
        self.entries[self.len] = window;
        self.len += 1;
        Ok(())
    }

    #[must_use]
    pub fn as_slice(&self) -> &[PciBusWindow] {
        &self.entries[..self.len]
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn contains_bus(&self, bus: u8) -> bool {
        self.entries[..self.len]
            .iter()
            .any(|window| window.contains(bus))
    }

    #[must_use]
    pub fn total_bus_count(&self) -> u16 {
        self.entries[..self.len]
            .iter()
            .fold(0_u16, |total, window| {
                total.saturating_add(window.bus_count())
            })
    }
}

/// Errors while parsing the bounded ACPI-style resource list returned by
/// EFI_PCI_ROOT_BRIDGE_IO_PROTOCOL.Configuration().
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PciResourceListError {
    Empty,
    UnknownDescriptorTag,
    UnknownResourceType,
    InvalidDescriptorLength,
    TruncatedDescriptor,
    MissingEndTag,
    TrailingBytes,
    TooManyDescriptors,
    TooManyBusWindows,
    InvalidBusWindow,
    InvalidBusWindowLength,
    OverlappingBusWindows,
    NoBusWindows,
}

/// Parse a copied, length-bounded resource descriptor list.
///
/// Supported entries are QWORD Address Space Descriptors (tag 0x8A, payload
/// length 0x2B) and the End Tag (0x79). Memory and I/O descriptors are
/// validated structurally and skipped. Only Bus Number ranges are retained.
/// The supplied byte slice must already have been copied from the firmware
/// pointer by a bounded platform adapter.
pub fn parse_pci_root_bridge_resources(
    bytes: &[u8],
) -> Result<PciBusWindows, PciResourceListError> {
    const QWORD_ADDRESS_SPACE_TAG: u8 = 0x8A;
    const END_TAG: u8 = 0x79;
    const QWORD_PAYLOAD_LENGTH: usize = 0x2B;
    const QWORD_DESCRIPTOR_LENGTH: usize = 3 + QWORD_PAYLOAD_LENGTH;

    if bytes.is_empty() {
        return Err(PciResourceListError::Empty);
    }

    let mut offset = 0_usize;
    let mut descriptor_count = 0_usize;
    let mut windows = PciBusWindows::default();
    let mut found_end_tag = false;

    while offset < bytes.len() {
        let tag = bytes[offset];
        if tag == END_TAG {
            let end = offset
                .checked_add(2)
                .ok_or(PciResourceListError::TruncatedDescriptor)?;
            if end > bytes.len() {
                return Err(PciResourceListError::TruncatedDescriptor);
            }
            if end != bytes.len() {
                return Err(PciResourceListError::TrailingBytes);
            }
            found_end_tag = true;
            break;
        }

        if tag != QWORD_ADDRESS_SPACE_TAG {
            return Err(PciResourceListError::UnknownDescriptorTag);
        }

        let header_end = offset
            .checked_add(3)
            .ok_or(PciResourceListError::TruncatedDescriptor)?;
        if header_end > bytes.len() {
            return Err(PciResourceListError::TruncatedDescriptor);
        }

        let payload_length = u16::from_le_bytes([bytes[offset + 1], bytes[offset + 2]]) as usize;
        if payload_length != QWORD_PAYLOAD_LENGTH {
            return Err(PciResourceListError::InvalidDescriptorLength);
        }

        let descriptor_end = offset
            .checked_add(QWORD_DESCRIPTOR_LENGTH)
            .ok_or(PciResourceListError::TruncatedDescriptor)?;
        if descriptor_end > bytes.len() {
            return Err(PciResourceListError::TruncatedDescriptor);
        }

        descriptor_count += 1;
        if descriptor_count > MAX_ROOT_RESOURCE_DESCRIPTORS {
            return Err(PciResourceListError::TooManyDescriptors);
        }

        let descriptor = &bytes[offset..descriptor_end];
        let resource_type = descriptor[3];
        if resource_type > 2 {
            return Err(PciResourceListError::UnknownResourceType);
        }
        if resource_type == 2 {
            let first = read_u64_le(descriptor, 14)?;
            let last = read_u64_le(descriptor, 22)?;
            let length = read_u64_le(descriptor, 38)?;

            if first > u64::from(u8::MAX) || last > u64::from(u8::MAX) || first > last {
                return Err(PciResourceListError::InvalidBusWindow);
            }

            let expected_length = last - first + 1;
            if length != expected_length {
                return Err(PciResourceListError::InvalidBusWindowLength);
            }

            let window = PciBusWindow::new(first as u8, last as u8)
                .ok_or(PciResourceListError::InvalidBusWindow)?;
            windows.push(window)?;
        }

        offset = descriptor_end;
    }

    if !found_end_tag {
        return Err(PciResourceListError::MissingEndTag);
    }
    if windows.is_empty() {
        return Err(PciResourceListError::NoBusWindows);
    }

    Ok(windows)
}

fn read_u64_le(bytes: &[u8], offset: usize) -> Result<u64, PciResourceListError> {
    let end = offset
        .checked_add(8)
        .ok_or(PciResourceListError::TruncatedDescriptor)?;
    let field = bytes
        .get(offset..end)
        .ok_or(PciResourceListError::TruncatedDescriptor)?;
    let mut value = [0_u8; 8];
    value.copy_from_slice(field);
    Ok(u64::from_le_bytes(value))
}

/// Segment:Bus:Device.Function address scoped to the root bridge snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PciBdf {
    pub segment: u32,
    pub bus: u8,
    pub device: u8,
    pub function: u8,
}

impl PciBdf {
    #[must_use]
    pub const fn new(segment: u32, bus: u8, device: u8, function: u8) -> Self {
        Self {
            segment,
            bus,
            device,
            function,
        }
    }
}

/// Validated primary/secondary/subordinate bus numbers from a PCI-to-PCI bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PciBridgeBusRange {
    pub primary_bus: u8,
    pub secondary_bus: u8,
    pub subordinate_bus: u8,
}

impl PciBridgeBusRange {
    #[must_use]
    pub const fn span(self) -> u16 {
        (self.subordinate_bus as u16).saturating_sub(self.secondary_bus as u16)
    }

    #[must_use]
    pub const fn contains(self, bus: u8) -> bool {
        self.secondary_bus <= bus && bus <= self.subordinate_bus
    }
}

/// One PCI function's read-only configuration identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PciFunctionRecord {
    pub address: PciBdf,
    pub vendor_id: u16,
    pub device_id: u16,
    pub revision_id: u8,
    pub programming_interface: u8,
    pub subclass_code: u8,
    pub class_code: u8,
    pub header_type: u8,
    pub bridge_bus_range: Option<PciBridgeBusRange>,
}

impl PciFunctionRecord {
    pub const EMPTY: Self = Self {
        address: PciBdf::new(0, 0, 0, 0),
        vendor_id: 0xFFFF,
        device_id: 0,
        revision_id: 0,
        programming_interface: 0,
        subclass_code: 0,
        class_code: 0,
        header_type: 0,
        bridge_bus_range: None,
    };

    #[must_use]
    pub const fn is_multifunction(self) -> bool {
        self.header_type & 0x80 != 0
    }

    #[must_use]
    pub const fn is_pci_to_pci_bridge(self) -> bool {
        self.class_code == 0x06 && self.subclass_code == 0x04 && self.header_type & 0x7F == 0x01
    }
}

/// Bounded scan limits. Values above the compile-time maxima are rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PciDiscoveryPolicy {
    pub max_config_reads: u32,
    pub max_functions: usize,
}

impl PciDiscoveryPolicy {
    pub const DEFAULT: Self = Self {
        max_config_reads: MAX_PCI_CONFIG_READS,
        max_functions: MAX_PCI_FUNCTIONS,
    };
}

/// Read-only PCI configuration access. Implementations must never issue writes,
/// BAR sizing probes, memory-space reads, port-I/O reads, or DMA operations.
pub trait PciConfigAccess {
    type Error;

    fn read_config_u32(&mut self, address: PciBdf, register_offset: u8)
        -> Result<u32, Self::Error>;
}

/// Explicit failure causes. A partial inventory is never returned as complete.
#[derive(Debug, PartialEq, Eq)]
pub enum PciDiscoveryError<E> {
    NoBusWindows,
    InvalidPolicy,
    ReadBudgetExceeded,
    FunctionCapacityExceeded,
    ConfigReadFailed {
        address: PciBdf,
        register_offset: u8,
        source: E,
    },
}

/// Fixed-capacity PCI snapshot for one root bridge only.
#[derive(Debug, PartialEq, Eq)]
pub struct PciInventorySnapshot {
    segment: u32,
    bus_windows: PciBusWindows,
    records: [PciFunctionRecord; MAX_PCI_FUNCTIONS],
    function_count: usize,
    config_reads: u32,
    invalid_vendor_id_count: u32,
    invalid_bridge_range_count: u32,
}

impl PciInventorySnapshot {
    #[must_use]
    pub const fn segment(&self) -> u32 {
        self.segment
    }

    #[must_use]
    pub const fn bus_windows(&self) -> &PciBusWindows {
        &self.bus_windows
    }

    #[must_use]
    pub fn records(&self) -> &[PciFunctionRecord] {
        &self.records[..self.function_count]
    }

    #[must_use]
    pub const fn function_count(&self) -> usize {
        self.function_count
    }

    #[must_use]
    pub const fn config_reads(&self) -> u32 {
        self.config_reads
    }

    #[must_use]
    pub const fn invalid_vendor_id_count(&self) -> u32 {
        self.invalid_vendor_id_count
    }

    #[must_use]
    pub const fn invalid_bridge_range_count(&self) -> u32 {
        self.invalid_bridge_range_count
    }

    #[must_use]
    pub fn bridge_count(&self) -> usize {
        self.records()
            .iter()
            .filter(|record| record.is_pci_to_pci_bridge())
            .count()
    }

    /// Resolve the nearest observed upstream bridge by the narrowest containing
    /// secondary/subordinate bus interval. Equal-width matches fail closed.
    #[must_use]
    pub fn parent_of(&self, child: PciBdf) -> PciParentResolution {
        let Some(child_record) = self.records().iter().find(|record| record.address == child)
        else {
            return PciParentResolution::NotInSnapshot;
        };

        let mut best_span = u16::MAX;
        let mut best_parent = None;
        let mut best_count = 0_u16;

        for bridge in self.records() {
            if bridge.address == child || !bridge.is_pci_to_pci_bridge() {
                continue;
            }
            let Some(range) = bridge.bridge_bus_range else {
                continue;
            };
            if !range.contains(child_record.address.bus) {
                continue;
            }

            let span = range.span();
            if span < best_span {
                best_span = span;
                best_parent = Some(bridge.address);
                best_count = 1;
            } else if span == best_span {
                best_count = best_count.saturating_add(1);
            }
        }

        match (best_count, best_parent) {
            (0, _) => PciParentResolution::RootBus,
            (1, Some(parent)) => PciParentResolution::Unique(parent),
            (count, _) => PciParentResolution::Ambiguous(count),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PciParentResolution {
    NotInSnapshot,
    RootBus,
    Unique(PciBdf),
    Ambiguous(u16),
}

/// Scan every device/function in the firmware-advertised bus windows.
///
/// Only configuration DWORDs at offsets 0x00, 0x08, 0x0C, and (for PCI-to-PCI
/// bridges) 0x18 are read. The scan is bounded by both a configuration-read
/// budget and a fixed record capacity; exceeding either aborts the snapshot.
pub fn scan_pci_root_bridge<A: PciConfigAccess>(
    access: &mut A,
    segment: u32,
    bus_windows: PciBusWindows,
    policy: PciDiscoveryPolicy,
) -> Result<PciInventorySnapshot, PciDiscoveryError<A::Error>> {
    if bus_windows.is_empty() {
        return Err(PciDiscoveryError::NoBusWindows);
    }
    if policy.max_config_reads == 0
        || policy.max_config_reads > MAX_PCI_CONFIG_READS
        || policy.max_functions == 0
        || policy.max_functions > MAX_PCI_FUNCTIONS
    {
        return Err(PciDiscoveryError::InvalidPolicy);
    }

    let mut snapshot = PciInventorySnapshot {
        segment,
        bus_windows,
        records: [PciFunctionRecord::EMPTY; MAX_PCI_FUNCTIONS],
        function_count: 0,
        config_reads: 0,
        invalid_vendor_id_count: 0,
        invalid_bridge_range_count: 0,
    };

    let scan_windows = snapshot.bus_windows;
    for window in scan_windows.as_slice() {
        let mut bus = window.first_bus;
        loop {
            for device in 0_u8..32 {
                let function0 = PciBdf::new(segment, bus, device, 0);
                let Some(function0_header) =
                    scan_function(access, &mut snapshot, function0, policy)?
                else {
                    continue;
                };

                if function0_header & 0x80 != 0 {
                    for function in 1_u8..8 {
                        let address = PciBdf::new(segment, bus, device, function);
                        let _ = scan_function(access, &mut snapshot, address, policy)?;
                    }
                }
            }

            if bus == window.last_bus {
                break;
            }
            bus += 1;
        }
    }

    Ok(snapshot)
}

/// Return the function-0 header type when function zero exists; return None
/// when the slot is absent or has an invalid reserved vendor ID.
fn scan_function<A: PciConfigAccess>(
    access: &mut A,
    snapshot: &mut PciInventorySnapshot,
    address: PciBdf,
    policy: PciDiscoveryPolicy,
) -> Result<Option<u8>, PciDiscoveryError<A::Error>> {
    let id = read_config(access, snapshot, address, 0x00, policy)?;
    let vendor_id = (id & 0xFFFF) as u16;
    if vendor_id == 0xFFFF {
        return Ok(None);
    }
    if vendor_id == 0 {
        snapshot.invalid_vendor_id_count = snapshot.invalid_vendor_id_count.saturating_add(1);
        return Ok(None);
    }

    if snapshot.function_count == policy.max_functions {
        return Err(PciDiscoveryError::FunctionCapacityExceeded);
    }

    let class_register = read_config(access, snapshot, address, 0x08, policy)?;
    let header_register = read_config(access, snapshot, address, 0x0C, policy)?;
    let header_type = ((header_register >> 16) & 0xFF) as u8;

    let mut record = PciFunctionRecord {
        address,
        vendor_id,
        device_id: (id >> 16) as u16,
        revision_id: (class_register & 0xFF) as u8,
        programming_interface: ((class_register >> 8) & 0xFF) as u8,
        subclass_code: ((class_register >> 16) & 0xFF) as u8,
        class_code: ((class_register >> 24) & 0xFF) as u8,
        header_type,
        bridge_bus_range: None,
    };

    if record.is_pci_to_pci_bridge() {
        let buses = read_config(access, snapshot, address, 0x18, policy)?;
        let range = PciBridgeBusRange {
            primary_bus: (buses & 0xFF) as u8,
            secondary_bus: ((buses >> 8) & 0xFF) as u8,
            subordinate_bus: ((buses >> 16) & 0xFF) as u8,
        };
        let valid = range.primary_bus == address.bus
            && range.secondary_bus > range.primary_bus
            && range.secondary_bus <= range.subordinate_bus
            && snapshot.bus_windows.as_slice().iter().any(|window| {
                window.contains(range.secondary_bus) && window.contains(range.subordinate_bus)
            });
        if valid {
            record.bridge_bus_range = Some(range);
        } else {
            snapshot.invalid_bridge_range_count =
                snapshot.invalid_bridge_range_count.saturating_add(1);
        }
    }

    snapshot.records[snapshot.function_count] = record;
    snapshot.function_count += 1;

    Ok(Some(header_type))
}

fn read_config<A: PciConfigAccess>(
    access: &mut A,
    snapshot: &mut PciInventorySnapshot,
    address: PciBdf,
    register_offset: u8,
    policy: PciDiscoveryPolicy,
) -> Result<u32, PciDiscoveryError<A::Error>> {
    if snapshot.config_reads >= policy.max_config_reads {
        return Err(PciDiscoveryError::ReadBudgetExceeded);
    }
    snapshot.config_reads += 1;
    access
        .read_config_u32(address, register_offset)
        .map_err(|source| PciDiscoveryError::ConfigReadFailed {
            address,
            register_offset,
            source,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEGMENT: u32 = 0;
    #[derive(Debug, Clone, Copy)]
    struct FixtureFunction {
        address: PciBdf,
        vendor_id: u16,
        device_id: u16,
        revision_id: u8,
        programming_interface: u8,
        subclass_code: u8,
        class_code: u8,
        header_type: u8,
        primary_bus: u8,
        secondary_bus: u8,
        subordinate_bus: u8,
    }

    impl FixtureFunction {
        const EMPTY: Self = Self {
            address: PciBdf::new(0, 0, 0, 0),
            vendor_id: 0xFFFF,
            device_id: 0,
            revision_id: 0,
            programming_interface: 0,
            subclass_code: 0,
            class_code: 0,
            header_type: 0,
            primary_bus: 0,
            secondary_bus: 0,
            subordinate_bus: 0,
        };
    }

    struct FakePciConfig {
        functions: [FixtureFunction; 8],
        len: usize,
        reads: u32,
        fail_at_read: Option<u32>,
    }

    impl FakePciConfig {
        fn new(functions: &[FixtureFunction]) -> Self {
            let mut fixture = Self {
                functions: [FixtureFunction::EMPTY; 8],
                len: 0,
                reads: 0,
                fail_at_read: None,
            };
            for function in functions {
                fixture.functions[fixture.len] = *function;
                fixture.len += 1;
            }
            fixture
        }

        fn with_failure(mut self, read: u32) -> Self {
            self.fail_at_read = Some(read);
            self
        }
    }

    impl PciConfigAccess for FakePciConfig {
        type Error = u32;

        fn read_config_u32(
            &mut self,
            address: PciBdf,
            register_offset: u8,
        ) -> Result<u32, Self::Error> {
            self.reads += 1;
            if self.fail_at_read == Some(self.reads) {
                return Err(0x8000_0007);
            }
            let Some(function) = self.functions[..self.len]
                .iter()
                .find(|function| function.address == address)
            else {
                return Ok(0xFFFF_FFFF);
            };

            match register_offset {
                0x00 => Ok(u32::from(function.vendor_id) | (u32::from(function.device_id) << 16)),
                0x08 => Ok(u32::from(function.revision_id)
                    | (u32::from(function.programming_interface) << 8)
                    | (u32::from(function.subclass_code) << 16)
                    | (u32::from(function.class_code) << 24)),
                0x0C => Ok(u32::from(function.header_type) << 16),
                0x18 => Ok(u32::from(function.primary_bus)
                    | (u32::from(function.secondary_bus) << 8)
                    | (u32::from(function.subordinate_bus) << 16)),
                _ => Err(0x8000_0001),
            }
        }
    }

    fn endpoint(
        bus: u8,
        device: u8,
        function: u8,
        vendor_id: u16,
        device_id: u16,
    ) -> FixtureFunction {
        FixtureFunction {
            address: PciBdf::new(SEGMENT, bus, device, function),
            vendor_id,
            device_id,
            revision_id: 1,
            programming_interface: 0,
            subclass_code: 0,
            class_code: 0x02,
            header_type: 0x00,
            primary_bus: 0,
            secondary_bus: 0,
            subordinate_bus: 0,
        }
    }

    fn bridge(
        bus: u8,
        device: u8,
        primary_bus: u8,
        secondary_bus: u8,
        subordinate_bus: u8,
    ) -> FixtureFunction {
        FixtureFunction {
            address: PciBdf::new(SEGMENT, bus, device, 0),
            vendor_id: 0x1234,
            device_id: 0x5678,
            revision_id: 1,
            programming_interface: 0,
            subclass_code: 0x04,
            class_code: 0x06,
            header_type: 0x01,
            primary_bus,
            secondary_bus,
            subordinate_bus,
        }
    }

    fn windows(first: u8, last: u8) -> PciBusWindows {
        let mut ranges = PciBusWindows::default();
        ranges
            .push(PciBusWindow::new(first, last).unwrap())
            .unwrap();
        ranges
    }

    fn qword_descriptor(resource_type: u8, first: u64, last: u64) -> [u8; 46] {
        let mut bytes = [0_u8; 46];
        bytes[0] = 0x8A;
        bytes[1..3].copy_from_slice(&0x2B_u16.to_le_bytes());
        bytes[3] = resource_type;
        bytes[14..22].copy_from_slice(&first.to_le_bytes());
        bytes[22..30].copy_from_slice(&last.to_le_bytes());
        bytes[38..46].copy_from_slice(&last.saturating_sub(first).saturating_add(1).to_le_bytes());
        bytes
    }

    fn resource_list(descriptors: &[[u8; 46]]) -> std::vec::Vec<u8> {
        let mut bytes = std::vec::Vec::new();
        for descriptor in descriptors {
            bytes.extend_from_slice(descriptor);
        }
        bytes.extend_from_slice(&[0x79, 0]);
        bytes
    }

    #[test]
    fn parses_one_bus_window_and_skips_memory_and_io_windows() {
        let descriptors = [
            qword_descriptor(0, 0x8000_0000, 0x8FFF_FFFF),
            qword_descriptor(1, 0x1000, 0xFFFF),
            qword_descriptor(2, 0, 63),
        ];
        let parsed = parse_pci_root_bridge_resources(&resource_list(&descriptors)).unwrap();

        assert_eq!(parsed.len(), 1);
        assert_eq!(
            parsed.as_slice()[0],
            PciBusWindow {
                first_bus: 0,
                last_bus: 63
            }
        );
    }

    #[test]
    fn rejects_resource_list_without_end_tag() {
        assert_eq!(
            parse_pci_root_bridge_resources(&resource_list(&[qword_descriptor(2, 0, 3)])[..46]),
            Err(PciResourceListError::MissingEndTag)
        );
    }

    #[test]
    fn rejects_unknown_resource_descriptor_tags() {
        assert_eq!(
            parse_pci_root_bridge_resources(&[0x88, 0, 0x79, 0]),
            Err(PciResourceListError::UnknownDescriptorTag)
        );
    }

    #[test]
    fn rejects_qword_descriptors_with_unexpected_payload_lengths() {
        let mut bytes = qword_descriptor(2, 0, 3);
        bytes[1..3].copy_from_slice(&0x2A_u16.to_le_bytes());
        let mut list = bytes.to_vec();
        list.extend_from_slice(&[0x79, 0]);

        assert_eq!(
            parse_pci_root_bridge_resources(&list),
            Err(PciResourceListError::InvalidDescriptorLength)
        );
    }

    #[test]
    fn rejects_bus_windows_outside_u8_and_reversed_ranges() {
        let above_bus_space = resource_list(&[qword_descriptor(2, 0, 256)]);
        assert_eq!(
            parse_pci_root_bridge_resources(&above_bus_space),
            Err(PciResourceListError::InvalidBusWindow)
        );

        let reversed = resource_list(&[qword_descriptor(2, 5, 4)]);
        assert_eq!(
            parse_pci_root_bridge_resources(&reversed),
            Err(PciResourceListError::InvalidBusWindow)
        );
    }

    #[test]
    fn rejects_bus_window_lengths_that_do_not_match_the_inclusive_range() {
        let mut descriptor = qword_descriptor(2, 0, 3);
        descriptor[38..46].copy_from_slice(&3_u64.to_le_bytes());
        let list = resource_list(&[descriptor]);

        assert_eq!(
            parse_pci_root_bridge_resources(&list),
            Err(PciResourceListError::InvalidBusWindowLength)
        );
    }

    #[test]
    fn rejects_overlapping_bus_windows() {
        let descriptors = [qword_descriptor(2, 0, 127), qword_descriptor(2, 64, 255)];
        assert_eq!(
            parse_pci_root_bridge_resources(&resource_list(&descriptors)),
            Err(PciResourceListError::OverlappingBusWindows)
        );
    }

    #[test]
    fn rejects_resource_descriptors_with_reserved_resource_types() {
        let list = resource_list(&[qword_descriptor(3, 0, 3)]);
        assert_eq!(
            parse_pci_root_bridge_resources(&list),
            Err(PciResourceListError::UnknownResourceType)
        );
    }

    #[test]
    fn rejects_resource_lists_over_the_descriptor_limit() {
        let descriptors = [qword_descriptor(2, 0, 0); MAX_ROOT_RESOURCE_DESCRIPTORS + 1];
        assert_eq!(
            parse_pci_root_bridge_resources(&resource_list(&descriptors)),
            Err(PciResourceListError::TooManyDescriptors)
        );
    }

    #[test]
    fn rejects_resource_lists_without_bus_ranges() {
        let descriptors = [
            qword_descriptor(0, 0x8000_0000, 0x8FFF_FFFF),
            qword_descriptor(1, 0x1000, 0xFFFF),
        ];
        assert_eq!(
            parse_pci_root_bridge_resources(&resource_list(&descriptors)),
            Err(PciResourceListError::NoBusWindows)
        );
    }

    #[test]
    fn reports_present_functions_and_skips_absent_functions() {
        let functions = [
            endpoint(0, 1, 0, 0x1002, 0x731F),
            endpoint(1, 2, 0, 0x8086, 0x1234),
        ];
        let mut fake = FakePciConfig::new(&functions);
        let snapshot = scan_pci_root_bridge(
            &mut fake,
            SEGMENT,
            windows(0, 1),
            PciDiscoveryPolicy::DEFAULT,
        )
        .unwrap();

        assert_eq!(snapshot.function_count(), 2);
        assert_eq!(snapshot.records()[0].address, PciBdf::new(0, 0, 1, 0));
        assert_eq!(snapshot.records()[0].vendor_id, 0x1002);
        assert_eq!(snapshot.records()[0].device_id, 0x731F);
        assert_eq!(snapshot.records()[1].address, PciBdf::new(0, 1, 2, 0));
        assert_eq!(snapshot.config_reads(), fake.reads);
    }

    #[test]
    fn scans_additional_functions_only_when_function_zero_is_multifunction() {
        let mut function_zero = endpoint(0, 1, 0, 0x1002, 0x731F);
        function_zero.header_type = 0x80;
        let functions = [function_zero, endpoint(0, 1, 1, 0x1002, 0x731F)];
        let mut fake = FakePciConfig::new(&functions);
        let snapshot = scan_pci_root_bridge(
            &mut fake,
            SEGMENT,
            windows(0, 0),
            PciDiscoveryPolicy::DEFAULT,
        )
        .unwrap();

        assert_eq!(snapshot.function_count(), 2);
        assert_eq!(snapshot.records()[1].address.function, 1);
    }

    #[test]
    fn skips_additional_functions_when_function_zero_is_not_multifunction() {
        let function_zero = endpoint(0, 1, 0, 0x1002, 0x731F);
        let function_one = endpoint(0, 1, 1, 0x1002, 0x731F);
        let mut fake = FakePciConfig::new(&[function_zero, function_one]);
        let snapshot = scan_pci_root_bridge(
            &mut fake,
            SEGMENT,
            windows(0, 0),
            PciDiscoveryPolicy::DEFAULT,
        )
        .unwrap();

        assert_eq!(snapshot.function_count(), 1);
        assert_eq!(snapshot.records()[0].address.function, 0);
        assert!(!snapshot.records()[0].is_multifunction());
    }

    #[test]
    fn records_valid_bridge_bus_ranges_and_resolves_nearest_parent() {
        let functions = [
            bridge(0, 1, 0, 1, 3),
            bridge(1, 2, 1, 2, 2),
            endpoint(2, 3, 0, 0x8086, 0x1234),
        ];
        let mut fake = FakePciConfig::new(&functions);
        let snapshot = scan_pci_root_bridge(
            &mut fake,
            SEGMENT,
            windows(0, 3),
            PciDiscoveryPolicy::DEFAULT,
        )
        .unwrap();

        assert_eq!(snapshot.bridge_count(), 2);
        assert_eq!(
            snapshot.parent_of(PciBdf::new(0, 2, 3, 0)),
            PciParentResolution::Unique(PciBdf::new(0, 1, 2, 0))
        );
    }

    #[test]
    fn rejects_bridge_ranges_with_wrong_primary_or_outside_the_root_window() {
        let functions = [bridge(0, 1, 1, 2, 3), bridge(0, 2, 0, 4, 5)];
        let mut fake = FakePciConfig::new(&functions);
        let snapshot = scan_pci_root_bridge(
            &mut fake,
            SEGMENT,
            windows(0, 3),
            PciDiscoveryPolicy::DEFAULT,
        )
        .unwrap();

        assert_eq!(snapshot.invalid_bridge_range_count(), 2);
        assert_eq!(snapshot.records()[0].bridge_bus_range, None);
        assert_eq!(snapshot.records()[1].bridge_bus_range, None);
    }

    #[test]
    fn equal_width_parent_bridges_are_ambiguous() {
        let functions = [
            bridge(0, 1, 0, 1, 2),
            bridge(0, 2, 0, 1, 2),
            endpoint(1, 3, 0, 0x8086, 0x1234),
        ];
        let mut fake = FakePciConfig::new(&functions);
        let snapshot = scan_pci_root_bridge(
            &mut fake,
            SEGMENT,
            windows(0, 2),
            PciDiscoveryPolicy::DEFAULT,
        )
        .unwrap();

        assert_eq!(
            snapshot.parent_of(PciBdf::new(0, 1, 3, 0)),
            PciParentResolution::Ambiguous(2)
        );
    }

    #[test]
    fn root_bus_functions_have_no_parent_bridge() {
        let functions = [endpoint(0, 1, 0, 0x1002, 0x731F)];
        let mut fake = FakePciConfig::new(&functions);
        let snapshot = scan_pci_root_bridge(
            &mut fake,
            SEGMENT,
            windows(0, 0),
            PciDiscoveryPolicy::DEFAULT,
        )
        .unwrap();

        assert_eq!(
            snapshot.parent_of(PciBdf::new(0, 0, 1, 0)),
            PciParentResolution::RootBus
        );
    }

    #[test]
    fn config_read_failures_abort_instead_of_returning_a_partial_snapshot() {
        let functions = [endpoint(0, 1, 0, 0x1002, 0x731F)];
        let mut fake = FakePciConfig::new(&functions).with_failure(3);
        let result = scan_pci_root_bridge(
            &mut fake,
            SEGMENT,
            windows(0, 0),
            PciDiscoveryPolicy::DEFAULT,
        );

        assert!(matches!(
            result,
            Err(PciDiscoveryError::ConfigReadFailed {
                address: PciBdf {
                    segment: 0,
                    bus: 0,
                    device: 1,
                    function: 0
                },
                register_offset: 0x08,
                source: 0x8000_0007
            })
        ));
    }

    #[test]
    fn read_budget_is_enforced_before_issuing_an_extra_config_read() {
        let functions = [endpoint(0, 1, 0, 0x1002, 0x731F)];
        let mut fake = FakePciConfig::new(&functions);
        let policy = PciDiscoveryPolicy {
            max_config_reads: 1,
            max_functions: MAX_PCI_FUNCTIONS,
        };
        let result = scan_pci_root_bridge(&mut fake, SEGMENT, windows(0, 0), policy);

        assert_eq!(result, Err(PciDiscoveryError::ReadBudgetExceeded));
        assert_eq!(fake.reads, 1);
    }

    #[test]
    fn function_capacity_is_enforced() {
        let functions = [
            endpoint(0, 1, 0, 0x1002, 0x731F),
            endpoint(0, 2, 0, 0x8086, 0x1234),
        ];
        let mut fake = FakePciConfig::new(&functions);
        let policy = PciDiscoveryPolicy {
            max_config_reads: MAX_PCI_CONFIG_READS,
            max_functions: 1,
        };
        let result = scan_pci_root_bridge(&mut fake, SEGMENT, windows(0, 0), policy);

        assert_eq!(result, Err(PciDiscoveryError::FunctionCapacityExceeded));
    }

    #[test]
    fn invalid_policies_are_rejected() {
        let mut fake = FakePciConfig::new(&[]);
        assert_eq!(
            scan_pci_root_bridge(
                &mut fake,
                SEGMENT,
                windows(0, 0),
                PciDiscoveryPolicy {
                    max_config_reads: MAX_PCI_CONFIG_READS + 1,
                    max_functions: MAX_PCI_FUNCTIONS,
                }
            ),
            Err(PciDiscoveryError::InvalidPolicy)
        );
    }

    #[test]
    fn empty_root_bus_windows_are_rejected() {
        let mut fake = FakePciConfig::new(&[]);
        assert_eq!(
            scan_pci_root_bridge(
                &mut fake,
                SEGMENT,
                PciBusWindows::default(),
                PciDiscoveryPolicy::DEFAULT
            ),
            Err(PciDiscoveryError::NoBusWindows)
        );
    }
}
