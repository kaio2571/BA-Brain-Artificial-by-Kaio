// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only physical probe for current-process cgroup v2 memory telemetry.
//!
//! The probe reports status separately from values. It never writes cgroup files.

use ba_core::hardware_telemetry::BodyTelemetryProvider;
use ba_core::linux_cgroup_telemetry::LinuxCgroupMemoryTelemetryProvider;

fn main() {
    let provider = LinuxCgroupMemoryTelemetryProvider::default();
    let snapshot = match provider.collect_detailed() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("cgroup_telemetry_probe=unavailable");
            eprintln!("error={error:?}");
            std::process::exit(2);
        }
    };

    println!("cgroup_telemetry_probe=success");
    println!("provider={}", provider.provider_id());
    println!("boot_id={}", snapshot.target.boot_id);
    println!("time_namespace_id={}", snapshot.target.time_namespace_id);
    println!(
        "telemetry_device_id={}",
        snapshot.target.telemetry_device_id
    );
    println!("diagnostic_path={}", snapshot.target.diagnostic_path);
    println!("delegated_non_root={}", snapshot.target.delegated_non_root);
    print_file("memory.current", &snapshot.memory_current);
    print_file("memory.high", &snapshot.memory_high);
    print_file("memory.max", &snapshot.memory_max);
    print_file("memory.swap.current", &snapshot.swap_current);
    print_file("memory.swap.max", &snapshot.swap_max);
    print_file("memory.events", &snapshot.memory_events);
    print_file("memory.events.local", &snapshot.memory_events_local);
    print_file("memory.stat", &snapshot.memory_stat);
    print_file("memory.pressure", &snapshot.memory_pressure);

    if let Some(events) = &snapshot.memory_events.value {
        for key in [
            "low",
            "high",
            "max",
            "oom",
            "oom_kill",
            "oom_group_kill",
            "oom_group",
        ] {
            if let Some(value) = events.get(key) {
                println!("event.{key}={value}");
            }
        }
    }
    if let Some(stat) = &snapshot.memory_stat.value {
        for key in ["anon", "file", "kernel", "slab", "sock", "pagetables"] {
            if let Some(value) = stat.get(key) {
                println!("stat.{key}={value}");
            }
        }
    }
    if let Some(pressure) = &snapshot.memory_pressure.value {
        if let Some(some) = pressure.some {
            println!("psi.some.avg10_percent={}", some.avg10_percent);
            println!("psi.some.avg60_percent={}", some.avg60_percent);
            println!("psi.some.avg300_percent={}", some.avg300_percent);
            println!("psi.some.total_stall_us={}", some.total_stall_us);
        }
        if let Some(full) = pressure.full {
            println!("psi.full.avg10_percent={}", full.avg10_percent);
            println!("psi.full.avg60_percent={}", full.avg60_percent);
            println!("psi.full.avg300_percent={}", full.avg300_percent);
            println!("psi.full.total_stall_us={}", full.total_stall_us);
        }
    }

    let batch = snapshot.to_telemetry_batch();
    match batch.validate() {
        Ok(()) => println!("telemetry_batch_validation=success"),
        Err(error) => {
            eprintln!("telemetry_batch_validation=failed");
            eprintln!("error={error:?}");
            std::process::exit(3);
        }
    }
    println!("execution_authority=none");
    println!("host_writes=0");
}

fn print_file<T: std::fmt::Debug>(
    name: &str,
    file: &ba_core::linux_cgroup_telemetry::CgroupFileObservation<T>,
) {
    println!("{name}.status={:?}", file.status);
    if let Some(value) = &file.value {
        println!("{name}.value={value:?}");
    }
}
