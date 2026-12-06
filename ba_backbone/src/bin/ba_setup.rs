// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

#![no_main]
#![no_std]

use uefi::prelude::*;

#[entry]
fn main() -> Status {
    uefi::println!("BA BACKBONE — UEFI FOUNDATION v0.1");
    uefi::println!("Component: BA Setup");
    uefi::println!("Target: x86_64-unknown-uefi");
    uefi::println!("Mode: firmware-services-active / read-only discovery");
    uefi::println!("");

    let discovery_status = ba_backbone_uefi::hardware_discovery::run();
    if discovery_status != Status::SUCCESS {
        uefi::println!("Hardware Discovery failed: {:?}", discovery_status);
        return discovery_status;
    }

    uefi::println!("");
    uefi::println!("No disk has been modified.");

    #[cfg(feature = "qemu-smoke")]
    write_qemu_smoke_marker();

    Status::SUCCESS
}

// This diagnostic is compiled only in the QEMU smoke-test build.
// It writes a marker to QEMU's debugcon I/O port (0x402); the default
// firmware application build performs no raw port I/O.
#[cfg(feature = "qemu-smoke")]
fn write_qemu_smoke_marker() {
    const MARKER: &[u8] = b"BA_BACKBONE_SETUP_QEMU_SMOKE_OK\r\n";

    for byte in MARKER {
        // SAFETY: this function is gated behind the qemu-smoke feature and is
        // executed only by the dedicated QEMU test workflow. Port 0x402 is
        // configured as QEMU's debugcon device in that workflow.
        unsafe {
            core::arch::asm!(
                "out dx, al",
                in("dx") 0x402u16,
                in("al") *byte,
                options(nomem, nostack, preserves_flags)
            );
        }
    }
}
