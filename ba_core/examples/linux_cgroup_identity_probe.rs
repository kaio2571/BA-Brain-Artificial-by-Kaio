// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only probe for the current process's Linux cgroup v2 identity.
//!
//! Run with:
//! cargo run --release --example linux_cgroup_identity_probe
//!
//! This probe does not write to the host or change cgroup configuration.

use ba_core::linux_cgroup_identity::LinuxCgroupIdentityCollector;

fn main() {
    let snapshot = match LinuxCgroupIdentityCollector::default().collect_current_process() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("identity_probe=unavailable");
            eprintln!("error={error:?}");
            std::process::exit(2);
        }
    };

    let target = &snapshot.target;
    println!("identity_probe=success");
    println!("provider={}", snapshot.provider_id);
    println!("boot_id={}", target.boot_id);
    println!("time_namespace_id={}", target.time_namespace_id);
    println!("membership_path={}", snapshot.membership_path.display());
    println!("mount_root={}", snapshot.mount_root.display());
    println!("mount_point={}", snapshot.mount_point.display());
    println!("opened_mount_id={}", snapshot.opened_directory_mount_id);
    println!(
        "device={}:{}",
        snapshot.opened_directory_device_major, snapshot.opened_directory_device_minor
    );
    println!("inode={}", snapshot.opened_directory_inode);
    println!(
        "canonical_directory={}",
        snapshot.canonical_directory.display()
    );
    println!("telemetry_device_id={}", target.telemetry_device_id);
    println!("delegated_non_root={}", target.delegated_non_root);
    println!("execution_authority=none");
    println!("host_writes=0");
}
