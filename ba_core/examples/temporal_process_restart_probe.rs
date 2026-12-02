// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Two-invocation, read-only Linux process-epoch continuity probe.
//!
//! First invocation (the process exits after capture):
//! cargo run --manifest-path ba_core/Cargo.toml --release --example temporal_process_restart_probe -- capture /tmp/ba-process-epoch.snapshot
//! Second invocation (a new process verifies and removes the snapshot):
//! cargo run --manifest-path ba_core/Cargo.toml --release --example temporal_process_restart_probe -- verify /tmp/ba-process-epoch.snapshot
//!
//! The snapshot is created exclusively with mode 0600. It stores only clock
//! identity/tick metadata needed for comparison. It does not change clocks,
//! namespaces, power settings, cgroups, scheduler policy, firmware or hardware.

#[cfg(target_os = "linux")]
use ba_core::linux_clock::{boottime_sample_time, LinuxActiveClock};

#[cfg(target_os = "linux")]
use std::collections::BTreeMap;

#[cfg(target_os = "linux")]
use std::fs::{self, OpenOptions};

#[cfg(target_os = "linux")]
use std::io::Write;

#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt;

#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
struct ClockIdentity {
    pid: u32,
    boottime_domain: String,
    boottime_ticks_ns: u128,
    boottime_sequence: u64,
    monotonic_domain: String,
    monotonic_ticks_ns: u128,
}

#[cfg(target_os = "linux")]
fn read_identity() -> Result<ClockIdentity, String> {
    let boot = boottime_sample_time().map_err(|error| format!("BOOTTIME identity: {error:?}"))?;
    let boottime_sequence = boot
        .sequence
        .ok_or_else(|| "BOOTTIME sample did not provide a sequence".to_owned())?;
    let active_clock =
        LinuxActiveClock::new().map_err(|error| format!("MONOTONIC setup: {error:?}"))?;
    let active = active_clock.reference();

    Ok(ClockIdentity {
        pid: std::process::id(),
        boottime_domain: boot.clock_domain,
        boottime_ticks_ns: boot.monotonic_ticks,
        boottime_sequence,
        monotonic_domain: active.domain.encoded(),
        monotonic_ticks_ns: active.ticks_ns,
    })
}

#[cfg(target_os = "linux")]
fn write_snapshot(path: &Path, identity: &ClockIdentity) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("create snapshot {}: {error}", path.display()))?;

    writeln!(file, "format=1").map_err(|error| format!("write snapshot: {error}"))?;
    writeln!(file, "pid={}", identity.pid).map_err(|error| format!("write snapshot: {error}"))?;
    writeln!(file, "boottime_domain={}", identity.boottime_domain)
        .map_err(|error| format!("write snapshot: {error}"))?;
    writeln!(file, "boottime_ticks_ns={}", identity.boottime_ticks_ns)
        .map_err(|error| format!("write snapshot: {error}"))?;
    writeln!(file, "boottime_sequence={}", identity.boottime_sequence)
        .map_err(|error| format!("write snapshot: {error}"))?;
    writeln!(file, "monotonic_domain={}", identity.monotonic_domain)
        .map_err(|error| format!("write snapshot: {error}"))?;
    writeln!(file, "monotonic_ticks_ns={}", identity.monotonic_ticks_ns)
        .map_err(|error| format!("write snapshot: {error}"))?;
    file.sync_all()
        .map_err(|error| format!("sync snapshot: {error}"))?;

    Ok(())
}

#[cfg(target_os = "linux")]
fn read_snapshot(path: &Path) -> Result<ClockIdentity, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("inspect snapshot {}: {error}", path.display()))?;
    if !metadata.is_file() || metadata.len() > 16 * 1024 {
        return Err("snapshot must be a regular file no larger than 16 KiB".to_owned());
    }

    let content = fs::read_to_string(path)
        .map_err(|error| format!("read snapshot {}: {error}", path.display()))?;
    let fields: BTreeMap<&str, &str> = content
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect();

    let required = |key: &str| {
        fields
            .get(key)
            .copied()
            .ok_or_else(|| format!("snapshot omitted {key}"))
    };

    if required("format")? != "1" {
        return Err("unsupported snapshot format".to_owned());
    }

    Ok(ClockIdentity {
        pid: required("pid")?
            .parse()
            .map_err(|_| "invalid snapshot PID".to_owned())?,
        boottime_domain: required("boottime_domain")?.to_owned(),
        boottime_ticks_ns: required("boottime_ticks_ns")?
            .parse()
            .map_err(|_| "invalid snapshot BOOTTIME ticks".to_owned())?,
        boottime_sequence: required("boottime_sequence")?
            .parse()
            .map_err(|_| "invalid snapshot BOOTTIME sequence".to_owned())?,
        monotonic_domain: required("monotonic_domain")?.to_owned(),
        monotonic_ticks_ns: required("monotonic_ticks_ns")?
            .parse()
            .map_err(|_| "invalid snapshot MONOTONIC ticks".to_owned())?,
    })
}

#[cfg(target_os = "linux")]
fn boot_and_namespace_prefix(domain: &str) -> Result<&str, String> {
    domain
        .split_once(":pid-")
        .map(|(prefix, _)| prefix)
        .ok_or_else(|| "BOOTTIME domain did not contain a process epoch suffix".to_owned())
}

#[cfg(target_os = "linux")]
fn capture(path: &Path) -> Result<(), String> {
    let identity = read_identity()?;
    write_snapshot(path, &identity)?;

    println!("=== BA process-restart probe: capture phase ===");
    println!("pid={}", identity.pid);
    println!("boottime_domain={}", identity.boottime_domain);
    println!("boottime_ticks_ns={}", identity.boottime_ticks_ns);
    println!("boottime_sequence={}", identity.boottime_sequence);
    println!("monotonic_domain={}", identity.monotonic_domain);
    println!("monotonic_ticks_ns={}", identity.monotonic_ticks_ns);
    println!("snapshot_path={}", path.display());
    println!("snapshot_permissions=0600");
    println!("assessment=captured; this process will now exit");
    Ok(())
}

#[cfg(target_os = "linux")]
fn verify(path: &Path) -> Result<(), String> {
    let previous = read_snapshot(path)?;
    let current = read_identity()?;

    let previous_kernel_epoch = boot_and_namespace_prefix(&previous.boottime_domain)?;
    let current_kernel_epoch = boot_and_namespace_prefix(&current.boottime_domain)?;

    if previous_kernel_epoch != current_kernel_epoch {
        return Err(
            "boot ID or time-namespace identity changed between capture and verify".to_owned(),
        );
    }
    if previous.boottime_domain == current.boottime_domain {
        return Err("BOOTTIME process-scoped domain did not change".to_owned());
    }
    if previous.monotonic_domain == current.monotonic_domain {
        return Err("MONOTONIC process-scoped domain did not change".to_owned());
    }
    if current.boottime_ticks_ns < previous.boottime_ticks_ns {
        return Err("BOOTTIME regressed between process invocations".to_owned());
    }

    println!("=== BA process-restart probe: verification phase ===");
    println!("previous_pid={}", previous.pid);
    println!("current_pid={}", current.pid);
    println!("previous_boottime_sequence={}", previous.boottime_sequence);
    println!("current_boottime_sequence={}", current.boottime_sequence);
    println!("previous_boottime_domain={}", previous.boottime_domain);
    println!("current_boottime_domain={}", current.boottime_domain);
    println!("previous_monotonic_domain={}", previous.monotonic_domain);
    println!("current_monotonic_domain={}", current.monotonic_domain);
    println!(
        "boottime_delta_ns={}",
        current.boottime_ticks_ns - previous.boottime_ticks_ns
    );
    println!("assessment=sequential_process_epoch_change_confirmed_same_boot_and_time_namespace");

    fs::remove_file(path)
        .map_err(|error| format!("remove verified snapshot {}: {error}", path.display()))?;
    println!("snapshot_cleanup=removed");
    println!("Probe completed. No host settings were written.");
    Ok(())
}

#[cfg(target_os = "linux")]
fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let command = args
        .next()
        .and_then(|value| value.into_string().ok())
        .ok_or_else(|| {
            "usage: temporal_process_restart_probe <capture|verify> <snapshot-path>".to_owned()
        })?;
    let path = args
        .next()
        .map(PathBuf::from)
        .ok_or_else(|| "missing snapshot path".to_owned())?;
    if args.next().is_some() {
        return Err("unexpected extra arguments".to_owned());
    }

    match command.as_str() {
        "capture" => capture(&path),
        "verify" => verify(&path),
        _ => Err(format!(
            "unknown command {command:?}; expected capture or verify"
        )),
    }
}

#[cfg(target_os = "linux")]
fn main() {
    if let Err(error) = run() {
        eprintln!("temporal_process_restart_probe failed: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("temporal_process_restart_probe requires Linux BOOTTIME and MONOTONIC clocks");
    std::process::exit(1);
}
