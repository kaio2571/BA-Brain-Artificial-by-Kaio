// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, read-only platform discovery primitives for the UEFI BACKBONE.
//!
//! This module intentionally reports observations, not authority. It does not
//! dereference firmware configuration-table payloads or modify platform state.

use crate::firmware_memory::{FirmwareRangeCoverage, FirmwareRangeError, FirmwareRangePurpose};
use crate::firmware_tables::{
    ACPI_RSDP_V1_LEN, ACPI_RSDP_V2_MIN_LEN, SMBIOS_32_ENTRY_POINT_MIN_LEN,
    SMBIOS_64_ENTRY_POINT_MIN_LEN,
};
use uefi::table::cfg::ConfigTableEntry;

/// Count of one known UEFI configuration-table GUID and its non-null pointers.
///
/// A non-null pointer is only presence evidence. The pointed-to bytes are not
/// validated, checksummed, parsed, retained, or exposed by this type.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ConfigTableObservation {
    pub entries: u32,
    pub non_null_addresses: u32,
    /// Entries beyond the first occurrence of this GUID, forbidden by UEFI.
    pub duplicate_entries: u32,
}

impl ConfigTableObservation {
    fn observe(&mut self, address_is_non_null: bool) {
        if self.entries > 0 {
            self.duplicate_entries = self.duplicate_entries.saturating_add(1);
        }
        self.entries = self.entries.saturating_add(1);
        if address_is_non_null {
            self.non_null_addresses = self.non_null_addresses.saturating_add(1);
        }
    }
}

/// Summary of ACPI/SMBIOS GUID entries advertised by UEFI.
///
/// This is deliberately a GUID-presence inventory, not an ACPI or SMBIOS
/// parser. Unknown vendor GUIDs are counted but never interpreted.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareConfigTableSummary {
    pub entry_count: u64,
    pub unknown_entry_count: u64,
    pub acpi_1_0: ConfigTableObservation,
    pub acpi_2_0: ConfigTableObservation,
    pub smbios_legacy: ConfigTableObservation,
    pub smbios_3: ConfigTableObservation,
}

/// Summarize UEFI Configuration Table entries without dereferencing their payloads.
#[must_use]
pub fn summarize_firmware_config_tables(
    entries: &[ConfigTableEntry],
) -> FirmwareConfigTableSummary {
    let mut summary = FirmwareConfigTableSummary {
        entry_count: u64::try_from(entries.len()).unwrap_or(u64::MAX),
        ..FirmwareConfigTableSummary::default()
    };

    for entry in entries {
        let address_is_non_null = !entry.address.is_null();
        match entry.guid {
            ConfigTableEntry::ACPI_GUID => summary.acpi_1_0.observe(address_is_non_null),
            ConfigTableEntry::ACPI2_GUID => summary.acpi_2_0.observe(address_is_non_null),
            ConfigTableEntry::SMBIOS_GUID => {
                summary.smbios_legacy.observe(address_is_non_null);
            }
            ConfigTableEntry::SMBIOS3_GUID => summary.smbios_3.observe(address_is_non_null),
            _ => {
                summary.unknown_entry_count = summary.unknown_entry_count.saturating_add(1);
            }
        }
    }

    summary
}

/// Per-GUID outcome counts for memory-map coverage checks.
///
/// A covered range is still only metadata evidence. It does not prove that the
/// bytes were read, mapped, parsed, or authorized for a later dereference.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareConfigTableRangeObservation {
    pub entries: u32,
    pub covered_ranges: u32,
    pub rejected_ranges: u32,
    /// Entries beyond the first occurrence of this GUID, forbidden by UEFI.
    pub duplicate_entries: u32,
}

impl FirmwareConfigTableRangeObservation {
    fn observe(&mut self, result: Result<FirmwareRangeCoverage, FirmwareRangeError>) {
        self.entries = self.entries.saturating_add(1);
        if result.is_ok() {
            self.covered_ranges = self.covered_ranges.saturating_add(1);
        } else {
            self.rejected_ranges = self.rejected_ranges.saturating_add(1);
        }
    }
}

/// Memory-map range coverage results for the known UEFI ACPI/SMBIOS GUIDs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareConfigTableRangeSummary {
    pub acpi_1_0: FirmwareConfigTableRangeObservation,
    pub acpi_2_0: FirmwareConfigTableRangeObservation,
    pub smbios_legacy: FirmwareConfigTableRangeObservation,
    pub smbios_3: FirmwareConfigTableRangeObservation,
}

/// Validate only the minimum entry-point prefix ranges advertised by known
/// Configuration Table GUIDs. The validator must inspect the same live memory-map
/// snapshot for each entry and must never dereference the supplied address.
pub fn summarize_firmware_config_table_ranges<F>(
    entries: &[ConfigTableEntry],
    mut validate: F,
) -> FirmwareConfigTableRangeSummary
where
    F: FnMut(u64, usize, FirmwareRangePurpose) -> Result<FirmwareRangeCoverage, FirmwareRangeError>,
{
    let mut summary = FirmwareConfigTableRangeSummary::default();

    fn count_guid(entries: &[ConfigTableEntry], guid: uefi::Guid) -> u32 {
        entries
            .iter()
            .filter(|entry| entry.guid == guid)
            .fold(0_u32, |count, _| count.saturating_add(1))
    }

    fn reject_duplicate_guid(observation: &mut FirmwareConfigTableRangeObservation, count: u32) {
        if count > 1 {
            observation.entries = count;
            observation.rejected_ranges = count;
            observation.duplicate_entries = count.saturating_sub(1);
        }
    }

    let acpi_1_count = count_guid(entries, ConfigTableEntry::ACPI_GUID);
    let acpi_2_count = count_guid(entries, ConfigTableEntry::ACPI2_GUID);
    let smbios_legacy_count = count_guid(entries, ConfigTableEntry::SMBIOS_GUID);
    let smbios_3_count = count_guid(entries, ConfigTableEntry::SMBIOS3_GUID);

    reject_duplicate_guid(&mut summary.acpi_1_0, acpi_1_count);
    reject_duplicate_guid(&mut summary.acpi_2_0, acpi_2_count);
    reject_duplicate_guid(&mut summary.smbios_legacy, smbios_legacy_count);
    reject_duplicate_guid(&mut summary.smbios_3, smbios_3_count);

    // UEFI 2.11 §4.6 permits at most one instance of each configuration-table
    // type. When a known GUID is duplicated, reject every candidate for that
    // type and do not let enumeration order select a pointer.
    for entry in entries {
        let address = entry.address as usize as u64;
        match entry.guid {
            ConfigTableEntry::ACPI_GUID if acpi_1_count == 1 => summary.acpi_1_0.observe(validate(
                address,
                ACPI_RSDP_V1_LEN,
                FirmwareRangePurpose::AcpiTable,
            )),
            ConfigTableEntry::ACPI2_GUID if acpi_2_count == 1 => {
                summary.acpi_2_0.observe(validate(
                    address,
                    ACPI_RSDP_V2_MIN_LEN,
                    FirmwareRangePurpose::AcpiTable,
                ));
            }
            ConfigTableEntry::SMBIOS_GUID if smbios_legacy_count == 1 => {
                summary.smbios_legacy.observe(validate(
                    address,
                    SMBIOS_32_ENTRY_POINT_MIN_LEN,
                    FirmwareRangePurpose::SmbiosTable,
                ));
            }
            ConfigTableEntry::SMBIOS3_GUID if smbios_3_count == 1 => {
                summary.smbios_3.observe(validate(
                    address,
                    SMBIOS_64_ENTRY_POINT_MIN_LEN,
                    FirmwareRangePurpose::SmbiosTable,
                ));
            }
            _ => {}
        }
    }

    summary
}

/// Raw register result from one CPUID leaf/subleaf 0 query.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CpuidRegisters {
    pub eax: u32,
    pub ebx: u32,
    pub ecx: u32,
    pub edx: u32,
}

/// Decoded processor signature from CPUID leaf 1.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct X86ProcessorSignature {
    pub display_family: u16,
    pub display_model: u16,
    pub stepping: u8,
}

/// Features advertised by CPUID.
///
/// These flags are hardware declarations only. In particular, AVX/AVX2 and
/// XSAVE/OSXSAVE do not prove that the current firmware execution context has
/// enabled the necessary extended state in XCR0.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct X86ProcessorFeatures {
    pub apic: bool,
    pub mmx: bool,
    pub sse: bool,
    pub sse2: bool,
    pub sse3: bool,
    pub ssse3: bool,
    pub sse41: bool,
    pub sse42: bool,
    pub aes: bool,
    pub fma: bool,
    pub xsave: bool,
    pub osxsave: bool,
    pub avx: bool,
    pub avx2: bool,
    pub bmi1: bool,
    pub bmi2: bool,
    pub rdseed: bool,
    pub adx: bool,
    pub hypervisor_present: bool,
    pub nx: bool,
    pub long_mode: bool,
    pub svm: bool,
}

/// Snapshot from the logical processor currently executing BA Setup.
///
/// No multi-processor startup, topology enumeration, cache enumeration, or
/// affinity change is performed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct X86ProcessorInventory {
    /// CPUID vendor bytes in architectural EBX, EDX, ECX order.
    pub vendor: [u8; 12],
    pub max_basic_leaf: u32,
    pub max_extended_leaf: u32,
    pub signature: Option<X86ProcessorSignature>,
    pub features: X86ProcessorFeatures,
    pub physical_address_bits: Option<u8>,
}

impl X86ProcessorInventory {
    /// Return the vendor identifier when the 12 bytes are valid UTF-8.
    #[must_use]
    pub fn vendor_str(&self) -> Option<&str> {
        core::str::from_utf8(&self.vendor).ok()
    }
}

/// Decode captured CPUID register values. Unsupported leaves are ignored even
/// if a caller accidentally supplies register values for them.
#[must_use]
pub fn decode_cpuid_snapshot(
    basic_leaf_0: CpuidRegisters,
    basic_leaf_1: Option<CpuidRegisters>,
    structured_leaf_7_subleaf_0: Option<CpuidRegisters>,
    extended_leaf_0: CpuidRegisters,
    extended_leaf_1: Option<CpuidRegisters>,
    extended_leaf_8: Option<CpuidRegisters>,
) -> X86ProcessorInventory {
    let mut vendor = [0_u8; 12];
    vendor[0..4].copy_from_slice(&basic_leaf_0.ebx.to_le_bytes());
    vendor[4..8].copy_from_slice(&basic_leaf_0.edx.to_le_bytes());
    vendor[8..12].copy_from_slice(&basic_leaf_0.ecx.to_le_bytes());

    let max_extended_leaf = if extended_leaf_0.eax >= 0x8000_0000 {
        extended_leaf_0.eax
    } else {
        0
    };
    let leaf_1 = if basic_leaf_0.eax >= 1 {
        basic_leaf_1
    } else {
        None
    };
    let leaf_7 = if basic_leaf_0.eax >= 7 {
        structured_leaf_7_subleaf_0
    } else {
        None
    };
    let extended_1 = if max_extended_leaf >= 0x8000_0001 {
        extended_leaf_1
    } else {
        None
    };
    let extended_8 = if max_extended_leaf >= 0x8000_0008 {
        extended_leaf_8
    } else {
        None
    };

    let signature = leaf_1.map(|registers| {
        let base_family = ((registers.eax >> 8) & 0x0f) as u8;
        let base_model = ((registers.eax >> 4) & 0x0f) as u8;
        let extended_family = ((registers.eax >> 20) & 0xff) as u8;
        let extended_model = ((registers.eax >> 16) & 0x0f) as u8;
        let display_family = if base_family == 0x0f {
            u16::from(base_family) + u16::from(extended_family)
        } else {
            u16::from(base_family)
        };
        let display_model = if matches!(base_family, 0x06 | 0x0f) {
            (u16::from(extended_model) << 4) | u16::from(base_model)
        } else {
            u16::from(base_model)
        };

        X86ProcessorSignature {
            display_family,
            display_model,
            stepping: (registers.eax & 0x0f) as u8,
        }
    });

    let leaf_1_ecx = leaf_1.map_or(0, |registers| registers.ecx);
    let leaf_1_edx = leaf_1.map_or(0, |registers| registers.edx);
    let leaf_7_ebx = leaf_7.map_or(0, |registers| registers.ebx);
    let extended_1_ecx = extended_1.map_or(0, |registers| registers.ecx);
    let extended_1_edx = extended_1.map_or(0, |registers| registers.edx);

    let features = X86ProcessorFeatures {
        apic: (leaf_1_edx & (1 << 9)) != 0,
        mmx: (leaf_1_edx & (1 << 23)) != 0,
        sse: (leaf_1_edx & (1 << 25)) != 0,
        sse2: (leaf_1_edx & (1 << 26)) != 0,
        sse3: (leaf_1_ecx & (1 << 0)) != 0,
        ssse3: (leaf_1_ecx & (1 << 9)) != 0,
        fma: (leaf_1_ecx & (1 << 12)) != 0,
        sse41: (leaf_1_ecx & (1 << 19)) != 0,
        sse42: (leaf_1_ecx & (1 << 20)) != 0,
        aes: (leaf_1_ecx & (1 << 25)) != 0,
        xsave: (leaf_1_ecx & (1 << 26)) != 0,
        osxsave: (leaf_1_ecx & (1 << 27)) != 0,
        avx: (leaf_1_ecx & (1 << 28)) != 0,
        hypervisor_present: (leaf_1_ecx & (1 << 31)) != 0,
        bmi1: (leaf_7_ebx & (1 << 3)) != 0,
        avx2: (leaf_7_ebx & (1 << 5)) != 0,
        bmi2: (leaf_7_ebx & (1 << 8)) != 0,
        rdseed: (leaf_7_ebx & (1 << 18)) != 0,
        adx: (leaf_7_ebx & (1 << 19)) != 0,
        nx: (extended_1_edx & (1 << 20)) != 0,
        long_mode: (extended_1_edx & (1 << 29)) != 0,
        svm: (extended_1_ecx & (1 << 2)) != 0,
    };

    let physical_address_bits = extended_8
        .map(|registers| (registers.eax & 0xff) as u8)
        .filter(|bits| *bits != 0);

    X86ProcessorInventory {
        vendor,
        max_basic_leaf: basic_leaf_0.eax,
        max_extended_leaf,
        signature,
        features,
        physical_address_bits,
    }
}

/// Query CPUID on the current x86_64 logical processor.
///
/// CPUID is executed with subleaf zero only. The maximum supported leaf is
/// checked before optional leaves are queried.
#[cfg(target_arch = "x86_64")]
#[must_use]
pub fn discover_current_processor() -> X86ProcessorInventory {
    let basic_0 = read_cpuid_leaf(0);
    let extended_0 = read_cpuid_leaf(0x8000_0000);
    let basic_1 = (basic_0.eax >= 1).then(|| read_cpuid_leaf(1));
    let basic_7 = (basic_0.eax >= 7).then(|| read_cpuid_leaf(7));
    let extended_1 = (extended_0.eax >= 0x8000_0001).then(|| read_cpuid_leaf(0x8000_0001));
    let extended_8 = (extended_0.eax >= 0x8000_0008).then(|| read_cpuid_leaf(0x8000_0008));

    decode_cpuid_snapshot(
        basic_0, basic_1, basic_7, extended_0, extended_1, extended_8,
    )
}

#[cfg(target_arch = "x86_64")]
fn read_cpuid_leaf(leaf: u32) -> CpuidRegisters {
    use core::arch::x86_64::__cpuid;

    // SAFETY: CPUID is part of the x86_64 ISA. This helper is compiled only
    // for x86_64; callers query leaf 0 first and check the reported maximum
    // before requesting any optional basic or extended leaf. CPUID is read-only.
    cpuid_registers(unsafe { __cpuid(leaf) })
}

#[cfg(target_arch = "x86_64")]
fn cpuid_registers(result: core::arch::x86_64::CpuidResult) -> CpuidRegisters {
    CpuidRegisters {
        eax: result.eax,
        ebx: result.ebx,
        ecx: result.ecx,
        edx: result.edx,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registers(eax: u32, ebx: u32, ecx: u32, edx: u32) -> CpuidRegisters {
        CpuidRegisters { eax, ebx, ecx, edx }
    }

    #[test]
    fn cpuid_vendor_uses_ebx_edx_ecx_order() {
        let inventory = decode_cpuid_snapshot(
            registers(
                0,
                u32::from_le_bytes(*b"Genu"),
                u32::from_le_bytes(*b"ntel"),
                u32::from_le_bytes(*b"ineI"),
            ),
            None,
            None,
            registers(0, 0, 0, 0),
            None,
            None,
        );
        assert_eq!(inventory.vendor, *b"GenuineIntel");
        assert_eq!(inventory.vendor_str(), Some("GenuineIntel"));
    }

    #[test]
    fn cpuid_signature_decodes_extended_model_for_family_six() {
        let eax = 2 | (0x0a << 4) | (0x06 << 8) | (0x03 << 16);
        let inventory = decode_cpuid_snapshot(
            registers(7, 0, 0, 0),
            Some(registers(eax, 0, 0, 0)),
            None,
            registers(0x8000_0008, 0, 0, 0),
            None,
            Some(registers(48, 0, 0, 0)),
        );
        assert_eq!(
            inventory.signature,
            Some(X86ProcessorSignature {
                display_family: 6,
                display_model: 0x3a,
                stepping: 2,
            })
        );
        assert_eq!(inventory.physical_address_bits, Some(48));
    }

    #[test]
    fn cpuid_signature_adds_extended_family_for_base_family_f() {
        let eax = 5 | (0x04 << 4) | (0x0f << 8) | (0x03 << 20);
        let inventory = decode_cpuid_snapshot(
            registers(1, 0, 0, 0),
            Some(registers(eax, 0, 0, 0)),
            None,
            registers(0, 0, 0, 0),
            None,
            None,
        );
        assert_eq!(
            inventory.signature,
            Some(X86ProcessorSignature {
                display_family: 0x12,
                display_model: 4,
                stepping: 5,
            })
        );
    }

    #[test]
    fn cpuid_features_decode_advertised_bits_only() {
        let leaf1 = registers(
            0,
            0,
            (1 << 0)
                | (1 << 9)
                | (1 << 12)
                | (1 << 19)
                | (1 << 20)
                | (1 << 25)
                | (1 << 26)
                | (1 << 27)
                | (1 << 28)
                | (1 << 31),
            (1 << 9) | (1 << 23) | (1 << 25) | (1 << 26),
        );
        let leaf7 = registers(
            0,
            (1 << 3) | (1 << 5) | (1 << 8) | (1 << 18) | (1 << 19),
            0,
            0,
        );
        let extended1 = registers(0, 0, 1 << 2, (1 << 20) | (1 << 29));
        let inventory = decode_cpuid_snapshot(
            registers(7, 0, 0, 0),
            Some(leaf1),
            Some(leaf7),
            registers(0x8000_0008, 0, 0, 0),
            Some(extended1),
            Some(registers(52, 0, 0, 0)),
        );
        assert!(inventory.features.apic);
        assert!(inventory.features.mmx);
        assert!(inventory.features.sse);
        assert!(inventory.features.sse2);
        assert!(inventory.features.sse3);
        assert!(inventory.features.ssse3);
        assert!(inventory.features.fma);
        assert!(inventory.features.sse41);
        assert!(inventory.features.sse42);
        assert!(inventory.features.aes);
        assert!(inventory.features.xsave);
        assert!(inventory.features.osxsave);
        assert!(inventory.features.avx);
        assert!(inventory.features.avx2);
        assert!(inventory.features.bmi1);
        assert!(inventory.features.bmi2);
        assert!(inventory.features.rdseed);
        assert!(inventory.features.adx);
        assert!(inventory.features.hypervisor_present);
        assert!(inventory.features.nx);
        assert!(inventory.features.long_mode);
        assert!(inventory.features.svm);
    }

    #[test]
    fn cpuid_ignores_values_for_unsupported_leaves() {
        let all_bits = registers(u32::MAX, u32::MAX, u32::MAX, u32::MAX);
        let inventory = decode_cpuid_snapshot(
            registers(0, 0, 0, 0),
            Some(all_bits),
            Some(all_bits),
            registers(0, 0, 0, 0),
            Some(all_bits),
            Some(all_bits),
        );
        assert_eq!(inventory.signature, None);
        assert_eq!(inventory.max_extended_leaf, 0);
        assert_eq!(inventory.physical_address_bits, None);
        assert_eq!(inventory.features, X86ProcessorFeatures::default());
    }

    fn config_entry(guid: uefi::Guid, address_is_non_null: bool) -> ConfigTableEntry {
        let address = if address_is_non_null {
            core::ptr::NonNull::<u8>::dangling().as_ptr().cast()
        } else {
            core::ptr::null()
        };
        ConfigTableEntry { guid, address }
    }

    #[test]
    fn firmware_table_summary_counts_known_guids_and_pointer_nullness() {
        let entries = [
            config_entry(ConfigTableEntry::ACPI_GUID, true),
            config_entry(ConfigTableEntry::ACPI2_GUID, false),
            config_entry(ConfigTableEntry::SMBIOS_GUID, true),
            config_entry(ConfigTableEntry::SMBIOS3_GUID, true),
            config_entry(ConfigTableEntry::ESRT_GUID, true),
        ];
        let summary = summarize_firmware_config_tables(&entries);
        assert_eq!(summary.entry_count, 5);
        assert_eq!(summary.unknown_entry_count, 1);
        assert_eq!(summary.acpi_1_0.entries, 1);
        assert_eq!(summary.acpi_1_0.non_null_addresses, 1);
        assert_eq!(summary.acpi_2_0.entries, 1);
        assert_eq!(summary.acpi_2_0.non_null_addresses, 0);
        assert_eq!(summary.smbios_legacy.entries, 1);
        assert_eq!(summary.smbios_3.entries, 1);
    }

    #[test]
    fn firmware_table_range_summary_checks_each_known_pointer_with_its_prefix_policy() {
        let entries = [
            config_entry(ConfigTableEntry::ACPI_GUID, true),
            config_entry(ConfigTableEntry::ACPI2_GUID, true),
            config_entry(ConfigTableEntry::SMBIOS_GUID, true),
            config_entry(ConfigTableEntry::SMBIOS3_GUID, true),
            config_entry(ConfigTableEntry::ESRT_GUID, true),
        ];
        let mut calls = 0_u32;
        let summary =
            summarize_firmware_config_table_ranges(&entries, |address, length, purpose| {
                calls += 1;
                assert_ne!(address, 0);
                assert!(length > 0);
                match purpose {
                    FirmwareRangePurpose::AcpiTable => {
                        assert!(length == ACPI_RSDP_V1_LEN || length == ACPI_RSDP_V2_MIN_LEN);
                    }
                    FirmwareRangePurpose::SmbiosTable => {
                        assert!(
                            length == SMBIOS_32_ENTRY_POINT_MIN_LEN
                                || length == SMBIOS_64_ENTRY_POINT_MIN_LEN
                        );
                    }
                }
                if length == ACPI_RSDP_V1_LEN || length == SMBIOS_32_ENTRY_POINT_MIN_LEN {
                    Ok(FirmwareRangeCoverage {
                        physical_start: address,
                        length: u32::try_from(length).unwrap(),
                        descriptor_start: 0,
                        descriptor_end_exclusive: 4096,
                        memory_type: 9,
                    })
                } else {
                    Err(FirmwareRangeError::NotMapped)
                }
            });

        assert_eq!(calls, 4);
        assert_eq!(summary.acpi_1_0.entries, 1);
        assert_eq!(summary.acpi_1_0.covered_ranges, 1);
        assert_eq!(summary.acpi_2_0.rejected_ranges, 1);
        assert_eq!(summary.smbios_legacy.covered_ranges, 1);
        assert_eq!(summary.smbios_3.rejected_ranges, 1);
    }

    #[test]
    fn firmware_table_summary_preserves_duplicate_guid_observations() {
        let entries = [
            config_entry(ConfigTableEntry::ACPI2_GUID, true),
            config_entry(ConfigTableEntry::ACPI2_GUID, true),
        ];
        let summary = summarize_firmware_config_tables(&entries);
        assert_eq!(summary.acpi_2_0.entries, 2);
        assert_eq!(summary.acpi_2_0.non_null_addresses, 2);
        assert_eq!(summary.acpi_2_0.duplicate_entries, 1);
    }

    #[test]
    fn duplicate_configuration_table_guids_fail_closed_without_validating_either_pointer() {
        let entries = [
            config_entry(ConfigTableEntry::ACPI2_GUID, true),
            config_entry(ConfigTableEntry::ACPI2_GUID, false),
            config_entry(ConfigTableEntry::SMBIOS3_GUID, true),
        ];
        let mut validation_calls = 0_u32;
        let summary = summarize_firmware_config_table_ranges(&entries, |_, _, _| {
            validation_calls += 1;
            Err(FirmwareRangeError::NotMapped)
        });

        assert_eq!(validation_calls, 1);
        assert_eq!(summary.acpi_2_0.entries, 2);
        assert_eq!(summary.acpi_2_0.covered_ranges, 0);
        assert_eq!(summary.acpi_2_0.rejected_ranges, 2);
        assert_eq!(summary.acpi_2_0.duplicate_entries, 1);
        assert_eq!(summary.smbios_3.entries, 1);
        assert_eq!(summary.smbios_3.rejected_ranges, 1);
    }
}
