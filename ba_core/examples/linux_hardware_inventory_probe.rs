// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only host probe for the HCIS Linux PCI/USB inventory.

use ba_core::linux_hardware_inventory::LinuxHardwareInventoryProvider;

fn main() {
    let snapshot = LinuxHardwareInventoryProvider::default().snapshot();

    println!("hcis_inventory_probe=completed");
    println!("captured_at_unix_ms={:?}", snapshot.captured_at_unix_ms);
    println!("device_records={}", snapshot.devices.len());
    println!("host_writes=0");
    println!("driver_actions=0");
    println!("firmware_actions=0");

    for source in &snapshot.sources {
        println!(
            "source={:?} status={:?} records={}",
            source.bus, source.status, source.records_reported
        );
        for diagnostic in &source.diagnostics {
            println!("source_diagnostic={:?}:{diagnostic}", source.bus);
        }
    }

    for device in &snapshot.devices {
        println!(
            "device bus={:?} kind={:?} topology={:?} parent={:?}              vendor={:?} device={:?} subsystem_vendor={:?} subsystem_device={:?}              revision={:?} class={:?} subclass={:?} protocol={:?}              driver={:?} modalias={:?} identity_scope={:?} status={:?}",
            device.bus,
            device.kind,
            device.topology_key,
            device.parent_topology_key,
            device.vendor_id,
            device.device_id,
            device.subsystem_vendor_id,
            device.subsystem_device_id,
            device.revision,
            device.class_code,
            device.subclass_code,
            device.protocol_code,
            device.bound_driver,
            device.modalias,
            device.identity_scope,
            device.status
        );
        for diagnostic in &device.diagnostics {
            println!(
                "device_diagnostic topology={:?} detail={diagnostic}",
                device.topology_key
            );
        }
    }

    println!("hcis_inventory_probe_end=1");
}
