// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only Linux PCI/USB inventory for HCIS H0.1.
//!
//! This module enumerates only explicit sysfs roots and reads an allowlist of
//! attributes. It does not load/unload drivers, bind devices, issue ioctls,
//! reset devices, write sysfs, install packages, or update firmware.
//!
//! Topology keys (PCI BDF / USB port path) are current-enumeration locators,
//! not permanent physical identities. Vendor/device IDs are compatibility
//! evidence, not proof that a driver or firmware is safe or functional.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ATTRIBUTE_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxInventoryBus {
    Pci,
    Usb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxDeviceKind {
    PciFunction,
    UsbDevice,
    UsbInterface,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxDeviceIdentityScope {
    /// The key identifies a location in the current sysfs topology only.
    CurrentTopology,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxDeviceInventoryStatus {
    /// Required identifiers for this record type were read and validated.
    Identified,
    /// Some useful attributes were observed, but required identifiers are absent.
    Partial,
    /// No identifying attributes were available.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxInventorySourceStatus {
    Available,
    Unsupported,
    PermissionDenied,
    TemporarilyUnavailable,
    Partial,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinuxDeviceRecord {
    pub bus: LinuxInventoryBus,
    pub kind: LinuxDeviceKind,
    /// PCI BDF, USB port path, or USB interface path; never a permanent ID.
    pub topology_key: String,
    /// USB interface parent device path, when applicable.
    pub parent_topology_key: Option<String>,
    pub identity_scope: LinuxDeviceIdentityScope,
    pub vendor_id: Option<String>,
    pub device_id: Option<String>,
    pub subsystem_vendor_id: Option<String>,
    pub subsystem_device_id: Option<String>,
    pub revision: Option<String>,
    /// PCI class (six hex digits), USB device/interface class (two hex digits).
    pub class_code: Option<String>,
    pub subclass_code: Option<String>,
    pub protocol_code: Option<String>,
    /// Driver symlink target basename, if a binding is exposed by sysfs.
    pub bound_driver: Option<String>,
    pub modalias: Option<String>,
    pub status: LinuxDeviceInventoryStatus,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinuxInventorySourceReport {
    pub bus: LinuxInventoryBus,
    pub status: LinuxInventorySourceStatus,
    pub records_reported: usize,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinuxHardwareInventorySnapshot {
    /// Wall-clock capture time. This is not a monotonic duration clock.
    pub captured_at_unix_ms: Option<u128>,
    pub sources: Vec<LinuxInventorySourceReport>,
    pub devices: Vec<LinuxDeviceRecord>,
}

pub struct LinuxHardwareInventoryProvider {
    sys_root: PathBuf,
}

impl Default for LinuxHardwareInventoryProvider {
    fn default() -> Self {
        Self::with_sys_root("/sys")
    }
}

impl LinuxHardwareInventoryProvider {
    /// Use an alternate sysfs root for isolated tests or a mounted sysfs view.
    pub fn with_sys_root(root: impl Into<PathBuf>) -> Self {
        Self {
            sys_root: root.into(),
        }
    }

    /// Collect PCI and USB inventory without changing host state.
    pub fn snapshot(&self) -> LinuxHardwareInventorySnapshot {
        let (pci_devices, pci_report) = self.collect_source(
            LinuxInventoryBus::Pci,
            &self.sys_root.join("bus/pci/devices"),
        );
        let (usb_devices, usb_report) = self.collect_source(
            LinuxInventoryBus::Usb,
            &self.sys_root.join("bus/usb/devices"),
        );

        let mut devices = pci_devices;
        devices.extend(usb_devices);
        devices.sort_by(|left, right| {
            (bus_order(left.bus), &left.topology_key)
                .cmp(&(bus_order(right.bus), &right.topology_key))
        });

        LinuxHardwareInventorySnapshot {
            captured_at_unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|duration| duration.as_millis()),
            sources: vec![pci_report, usb_report],
            devices,
        }
    }

    fn collect_source(
        &self,
        bus: LinuxInventoryBus,
        root: &Path,
    ) -> (Vec<LinuxDeviceRecord>, LinuxInventorySourceReport) {
        let entries = match fs::read_dir(root) {
            Ok(entries) => entries,
            Err(error) => {
                let (status, diagnostic) = match error.kind() {
                    ErrorKind::NotFound => {
                        (LinuxInventorySourceStatus::Unsupported, "source_not_found")
                    }
                    ErrorKind::PermissionDenied => (
                        LinuxInventorySourceStatus::PermissionDenied,
                        "source_permission_denied",
                    ),
                    _ => (
                        LinuxInventorySourceStatus::TemporarilyUnavailable,
                        "source_read_failed",
                    ),
                };
                return (
                    Vec::new(),
                    LinuxInventorySourceReport {
                        bus,
                        status,
                        records_reported: 0,
                        diagnostics: vec![diagnostic.to_owned()],
                    },
                );
            }
        };

        let mut devices = Vec::new();
        let mut diagnostics = Vec::new();
        let mut partial = false;

        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    partial = true;
                    diagnostics.push("directory_entry_read_failed".to_owned());
                    continue;
                }
            };
            let topology_key = match entry.file_name().to_str() {
                Some(name) => name.to_owned(),
                None => {
                    partial = true;
                    diagnostics.push("non_utf8_topology_key".to_owned());
                    continue;
                }
            };

            let record = match bus {
                LinuxInventoryBus::Pci if is_pci_address(&topology_key) => {
                    Some(read_pci_record(&entry.path(), topology_key))
                }
                LinuxInventoryBus::Usb if is_usb_entry_name(&topology_key) => {
                    Some(read_usb_record(&entry.path(), topology_key))
                }
                _ => None,
            };

            if let Some(record) = record {
                if !record.diagnostics.is_empty()
                    || record.status != LinuxDeviceInventoryStatus::Identified
                {
                    partial = true;
                }
                devices.push(record);
            }
        }

        devices.sort_by(|left, right| left.topology_key.cmp(&right.topology_key));
        let status = if partial {
            LinuxInventorySourceStatus::Partial
        } else {
            LinuxInventorySourceStatus::Available
        };
        (
            devices.clone(),
            LinuxInventorySourceReport {
                bus,
                status,
                records_reported: devices.len(),
                diagnostics,
            },
        )
    }
}

fn bus_order(bus: LinuxInventoryBus) -> u8 {
    match bus {
        LinuxInventoryBus::Pci => 0,
        LinuxInventoryBus::Usb => 1,
    }
}

fn is_pci_address(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 12
        && bytes[4] == b':'
        && bytes[7] == b':'
        && bytes[10] == b'.'
        && matches!(bytes[8], b'0' | b'1')
        && matches!(bytes[11], b'0'..=b'7')
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 4 | 7 | 10) || byte.is_ascii_hexdigit())
}

fn is_usb_entry_name(value: &str) -> bool {
    let (port_path, interface) = match value.split_once(':') {
        Some((port_path, interface)) if !interface.contains(':') => {
            let mut parts = interface.split('.');
            let configuration = parts.next();
            let interface_number = parts.next();
            if parts.next().is_some()
                || !configuration.is_some_and(is_positive_decimal)
                || !interface_number.is_some_and(is_decimal)
            {
                return false;
            }
            (port_path, true)
        }
        Some(_) => return false,
        None => (value, false),
    };

    let mut ports = port_path.split('.');
    let Some(bus_and_first_port) = ports.next() else {
        return false;
    };
    let Some((bus, first_port)) = bus_and_first_port.split_once('-') else {
        return false;
    };

    is_positive_decimal(bus)
        && is_positive_decimal(first_port)
        && ports.all(is_positive_decimal)
        && (interface || !value.starts_with("usb"))
}

fn is_decimal(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_positive_decimal(value: &str) -> bool {
    is_decimal(value) && value.parse::<u32>().is_ok_and(|number| number > 0)
}

fn read_pci_record(path: &Path, topology_key: String) -> LinuxDeviceRecord {
    let mut diagnostics = Vec::new();
    let vendor_id = read_hex_attribute(path, "vendor", 4, "vendor", &mut diagnostics);
    let device_id = read_hex_attribute(path, "device", 4, "device", &mut diagnostics);
    let subsystem_vendor_id = read_hex_attribute(
        path,
        "subsystem_vendor",
        4,
        "subsystem_vendor",
        &mut diagnostics,
    );
    let subsystem_device_id = read_hex_attribute(
        path,
        "subsystem_device",
        4,
        "subsystem_device",
        &mut diagnostics,
    );
    let revision = read_hex_attribute(path, "revision", 2, "revision", &mut diagnostics);
    let class_code = read_hex_attribute(path, "class", 6, "class", &mut diagnostics);
    let bound_driver = read_driver(path, &mut diagnostics);
    let modalias = read_text_attribute(path, "modalias", "modalias", &mut diagnostics);

    let status = if vendor_id.is_some() && device_id.is_some() {
        LinuxDeviceInventoryStatus::Identified
    } else if vendor_id.is_some()
        || device_id.is_some()
        || class_code.is_some()
        || bound_driver.is_some()
        || modalias.is_some()
    {
        LinuxDeviceInventoryStatus::Partial
    } else {
        LinuxDeviceInventoryStatus::Unknown
    };

    LinuxDeviceRecord {
        bus: LinuxInventoryBus::Pci,
        kind: LinuxDeviceKind::PciFunction,
        topology_key,
        parent_topology_key: None,
        identity_scope: LinuxDeviceIdentityScope::CurrentTopology,
        vendor_id,
        device_id,
        subsystem_vendor_id,
        subsystem_device_id,
        revision,
        class_code,
        subclass_code: None,
        protocol_code: None,
        bound_driver,
        modalias,
        status,
        diagnostics,
    }
}

fn read_usb_record(path: &Path, topology_key: String) -> LinuxDeviceRecord {
    let mut diagnostics = Vec::new();
    let is_interface = topology_key.contains(':');
    let parent_topology_key = if is_interface {
        topology_key.split(':').next().map(str::to_owned)
    } else {
        None
    };

    let (vendor_id, device_id, class_code, subclass_code, protocol_code, revision) = if is_interface
    {
        (
            None,
            None,
            read_hex_attribute(
                path,
                "bInterfaceClass",
                2,
                "interface_class",
                &mut diagnostics,
            ),
            read_hex_attribute(
                path,
                "bInterfaceSubClass",
                2,
                "interface_subclass",
                &mut diagnostics,
            ),
            read_hex_attribute(
                path,
                "bInterfaceProtocol",
                2,
                "interface_protocol",
                &mut diagnostics,
            ),
            None,
        )
    } else {
        (
            read_hex_attribute(path, "idVendor", 4, "vendor", &mut diagnostics),
            read_hex_attribute(path, "idProduct", 4, "device", &mut diagnostics),
            read_hex_attribute(path, "bDeviceClass", 2, "device_class", &mut diagnostics),
            read_hex_attribute(
                path,
                "bDeviceSubClass",
                2,
                "device_subclass",
                &mut diagnostics,
            ),
            read_hex_attribute(
                path,
                "bDeviceProtocol",
                2,
                "device_protocol",
                &mut diagnostics,
            ),
            read_hex_attribute(path, "bcdDevice", 4, "revision", &mut diagnostics),
        )
    };

    let bound_driver = read_driver(path, &mut diagnostics);
    let modalias = read_text_attribute(path, "modalias", "modalias", &mut diagnostics);
    let status = if is_interface {
        if class_code.is_some() {
            LinuxDeviceInventoryStatus::Identified
        } else if bound_driver.is_some() || modalias.is_some() {
            LinuxDeviceInventoryStatus::Partial
        } else {
            LinuxDeviceInventoryStatus::Unknown
        }
    } else if vendor_id.is_some() && device_id.is_some() {
        LinuxDeviceInventoryStatus::Identified
    } else if vendor_id.is_some()
        || device_id.is_some()
        || class_code.is_some()
        || bound_driver.is_some()
        || modalias.is_some()
    {
        LinuxDeviceInventoryStatus::Partial
    } else {
        LinuxDeviceInventoryStatus::Unknown
    };

    LinuxDeviceRecord {
        bus: LinuxInventoryBus::Usb,
        kind: if is_interface {
            LinuxDeviceKind::UsbInterface
        } else {
            LinuxDeviceKind::UsbDevice
        },
        topology_key,
        parent_topology_key,
        identity_scope: LinuxDeviceIdentityScope::CurrentTopology,
        vendor_id,
        device_id,
        subsystem_vendor_id: None,
        subsystem_device_id: None,
        revision,
        class_code,
        subclass_code,
        protocol_code,
        bound_driver,
        modalias,
        status,
        diagnostics,
    }
}

fn read_hex_attribute(
    root: &Path,
    name: &str,
    digits: usize,
    field: &str,
    diagnostics: &mut Vec<String>,
) -> Option<String> {
    let raw = read_text_attribute(root, name, field, diagnostics)?;
    let normalized = raw.strip_prefix("0x").unwrap_or(&raw);
    if normalized.len() != digits || !normalized.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        diagnostics.push(format!("{field}:invalid_hex"));
        return None;
    }
    Some(format!("0x{}", normalized.to_ascii_lowercase()))
}

fn read_text_attribute(
    root: &Path,
    name: &str,
    field: &str,
    diagnostics: &mut Vec<String>,
) -> Option<String> {
    let path = root.join(name);
    match fs::read_to_string(path) {
        Ok(value) => {
            let value = value.trim();
            if value.is_empty() {
                return None;
            }
            if value.len() > MAX_ATTRIBUTE_BYTES {
                diagnostics.push(format!("{field}:oversized"));
                return None;
            }
            Some(value.to_owned())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
            diagnostics.push(format!("{field}:permission_denied"));
            None
        }
        Err(_) => {
            diagnostics.push(format!("{field}:read_failed"));
            None
        }
    }
}

fn read_driver(root: &Path, diagnostics: &mut Vec<String>) -> Option<String> {
    match fs::read_link(root.join("driver")) {
        Ok(target) => target
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
            diagnostics.push("driver:permission_denied".to_owned());
            None
        }
        Err(_) => {
            diagnostics.push("driver:read_failed".to_owned());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    fn fixture_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "ba-hcis-inventory-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("bus/pci/devices")).unwrap();
        fs::create_dir_all(root.join("bus/usb/devices")).unwrap();
        root
    }

    fn write(path: &Path, name: &str, value: &str) {
        fs::write(path.join(name), value).unwrap();
    }

    #[test]
    fn discovers_pci_function_and_reports_bound_driver_without_loading_it() {
        let root = fixture_root();
        let device = root.join("bus/pci/devices/0000:03:00.0");
        fs::create_dir_all(&device).unwrap();
        write(&device, "vendor", "0x1002\n");
        write(&device, "device", "0x731f\n");
        write(&device, "subsystem_vendor", "0x1002\n");
        write(&device, "subsystem_device", "0x0b36\n");
        write(&device, "revision", "0xc1\n");
        write(&device, "class", "0x030000\n");
        write(
            &device,
            "modalias",
            "pci:v00001002d0000731Fsv00001002sd00000B36bc03sc00i00\n",
        );
        let driver = root.join("bus/pci/drivers/amdgpu");
        fs::create_dir_all(&driver).unwrap();
        symlink(&driver, device.join("driver")).unwrap();

        let snapshot = LinuxHardwareInventoryProvider::with_sys_root(root.as_path()).snapshot();
        assert_eq!(snapshot.devices.len(), 1);
        let record = &snapshot.devices[0];
        assert_eq!(record.bus, LinuxInventoryBus::Pci);
        assert_eq!(record.kind, LinuxDeviceKind::PciFunction);
        assert_eq!(record.topology_key, "0000:03:00.0");
        assert_eq!(record.vendor_id.as_deref(), Some("0x1002"));
        assert_eq!(record.device_id.as_deref(), Some("0x731f"));
        assert_eq!(record.subsystem_device_id.as_deref(), Some("0x0b36"));
        assert_eq!(record.class_code.as_deref(), Some("0x030000"));
        assert_eq!(record.bound_driver.as_deref(), Some("amdgpu"));
        assert_eq!(record.status, LinuxDeviceInventoryStatus::Identified);
        assert_eq!(
            record.identity_scope,
            LinuxDeviceIdentityScope::CurrentTopology
        );
        assert!(record.diagnostics.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn discovers_usb_device_and_interface_as_separate_topology_records() {
        let root = fixture_root();
        let device = root.join("bus/usb/devices/1-2");
        let interface = root.join("bus/usb/devices/1-2:1.0");
        fs::create_dir_all(&device).unwrap();
        fs::create_dir_all(interface.as_path()).unwrap();
        write(&device, "idVendor", "046d\n");
        write(&device, "idProduct", "c534\n");
        write(&device, "bcdDevice", "2901\n");
        write(&device, "bDeviceClass", "00\n");
        write(&interface, "bInterfaceClass", "03\n");
        write(&interface, "bInterfaceSubClass", "01\n");
        write(&interface, "bInterfaceProtocol", "01\n");
        let driver = root.join("bus/usb/drivers/usbhid");
        fs::create_dir_all(&driver).unwrap();
        symlink(&driver, interface.join("driver")).unwrap();

        let snapshot = LinuxHardwareInventoryProvider::with_sys_root(root.as_path()).snapshot();
        assert_eq!(snapshot.devices.len(), 2);
        let usb_device = snapshot
            .devices
            .iter()
            .find(|record| record.kind == LinuxDeviceKind::UsbDevice)
            .unwrap();
        assert_eq!(usb_device.vendor_id.as_deref(), Some("0x046d"));
        assert_eq!(usb_device.device_id.as_deref(), Some("0xc534"));
        let usb_interface = snapshot
            .devices
            .iter()
            .find(|record| record.kind == LinuxDeviceKind::UsbInterface)
            .unwrap();
        assert_eq!(usb_interface.parent_topology_key.as_deref(), Some("1-2"));
        assert_eq!(usb_interface.class_code.as_deref(), Some("0x03"));
        assert_eq!(usb_interface.bound_driver.as_deref(), Some("usbhid"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ignores_usb_root_hubs_and_unrelated_entries() {
        let root = fixture_root();
        fs::create_dir_all(root.join("bus/usb/devices/usb1")).unwrap();
        fs::create_dir_all(root.join("bus/usb/devices/not-a-device")).unwrap();
        fs::create_dir_all(root.join("bus/pci/devices/not-a-bdf")).unwrap();

        let snapshot = LinuxHardwareInventoryProvider::with_sys_root(root.as_path()).snapshot();
        assert!(snapshot.devices.is_empty());
        assert_eq!(
            snapshot.sources[0].status,
            LinuxInventorySourceStatus::Available
        );
        assert_eq!(
            snapshot.sources[1].status,
            LinuxInventorySourceStatus::Available
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn malformed_identifiers_remain_partial_instead_of_becoming_compatible() {
        let root = fixture_root();
        let device = root.join("bus/pci/devices/0000:00:01.0");
        fs::create_dir_all(&device).unwrap();
        write(&device, "vendor", "not-hex\n");
        write(&device, "device", "0x123\n");
        write(&device, "class", "0x020000\n");

        let snapshot = LinuxHardwareInventoryProvider::with_sys_root(root.as_path()).snapshot();
        assert_eq!(snapshot.devices.len(), 1);
        assert_eq!(
            snapshot.devices[0].status,
            LinuxDeviceInventoryStatus::Partial
        );
        assert!(snapshot.devices[0]
            .diagnostics
            .iter()
            .any(|value| value == "vendor:invalid_hex"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_sysfs_sources_are_reported_as_unsupported_not_empty_success() {
        let root = std::env::temp_dir().join(format!("ba-hcis-missing-{}", std::process::id()));
        let snapshot = LinuxHardwareInventoryProvider::with_sys_root(root.as_path()).snapshot();
        assert!(snapshot.devices.is_empty());
        assert_eq!(
            snapshot.sources[0].status,
            LinuxInventorySourceStatus::Unsupported
        );
        assert_eq!(
            snapshot.sources[1].status,
            LinuxInventorySourceStatus::Unsupported
        );
    }

    #[test]
    fn usb_interface_without_class_is_unknown_even_if_parent_exists() {
        let root = fixture_root();
        let interface = root.join("bus/usb/devices/2-1:1.0");
        fs::create_dir_all(interface.as_path()).unwrap();

        let snapshot = LinuxHardwareInventoryProvider::with_sys_root(root.as_path()).snapshot();
        assert_eq!(snapshot.devices.len(), 1);
        assert_eq!(
            snapshot.devices[0].status,
            LinuxDeviceInventoryStatus::Unknown
        );
        assert_eq!(
            snapshot.devices[0].parent_topology_key.as_deref(),
            Some("2-1")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn topology_key_validation_rejects_unexpected_names() {
        assert!(is_pci_address("0000:00:14.0"));
        assert!(is_pci_address("0000:00:1f.7"));
        assert!(!is_pci_address("0000:00:20.0"));
        assert!(!is_pci_address("0000:00:14.0/../../x"));
        assert!(!is_pci_address("0000:00:14"));
        assert!(!is_pci_address("0000:00:14.8"));
        assert!(is_usb_entry_name("1-2"));
        assert!(is_usb_entry_name("1-2.3"));
        assert!(is_usb_entry_name("1-2:1.0"));
        assert!(is_usb_entry_name("1-2.3:1.0"));
        assert!(!is_usb_entry_name("usb1"));
        assert!(!is_usb_entry_name("../../etc"));
        assert!(!is_usb_entry_name("1-2/../../x"));
        assert!(!is_usb_entry_name("1--2"));
        assert!(!is_usb_entry_name("1-2..3"));
        assert!(!is_usb_entry_name("1-2:garbage"));
        assert!(!is_usb_entry_name("1-2:1.0:2"));
        assert!(!is_usb_entry_name("0-2"));
        assert!(!is_usb_entry_name("1-0"));
    }

    #[test]
    fn inventory_capture_time_is_present_when_system_clock_is_valid() {
        let root = fixture_root();
        let snapshot = LinuxHardwareInventoryProvider::with_sys_root(root.as_path()).snapshot();
        assert!(snapshot.captured_at_unix_ms.is_some());
        fs::remove_dir_all(root).unwrap();
    }
}
