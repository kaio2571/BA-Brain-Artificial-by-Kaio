// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only cross-process clock-epoch probe for Linux.
//!
//! The parent process launches this same executable once as a child. Both
//! processes read BOOTTIME identity and create a MONOTONIC active clock.
//! The probe verifies that kernel boot/time-namespace identity is shared,
//! while process-scoped epochs are distinct. It changes no host settings.

#[cfg(target_os = "linux")]
use ba_core::linux_clock::{boottime_sample_time, LinuxActiveClock};

#[cfg(target_os = "linux")]
use std::collections::BTreeMap;

#[cfg(target_os = "linux")]
use std::process::Command;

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
fn print_child_identity(identity: &ClockIdentity) {
    println!("pid={}", identity.pid);
    println!("boottime_domain={}", identity.boottime_domain);
    println!("boottime_ticks_ns={}", identity.boottime_ticks_ns);
    println!("boottime_sequence={}", identity.boottime_sequence);
    println!("monotonic_domain={}", identity.monotonic_domain);
    println!("monotonic_ticks_ns={}", identity.monotonic_ticks_ns);
}

#[cfg(target_os = "linux")]
fn parse_child_identity(output: &str) -> Result<ClockIdentity, String> {
    let fields: BTreeMap<&str, &str> = output
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect();

    let required = |key: &str| {
        fields
            .get(key)
            .copied()
            .ok_or_else(|| format!("child output omitted {key}"))
    };

    Ok(ClockIdentity {
        pid: required("pid")?
            .parse()
            .map_err(|_| "invalid child pid".to_owned())?,
        boottime_domain: required("boottime_domain")?.to_owned(),
        boottime_ticks_ns: required("boottime_ticks_ns")?
            .parse()
            .map_err(|_| "invalid child BOOTTIME ticks".to_owned())?,
        boottime_sequence: required("boottime_sequence")?
            .parse()
            .map_err(|_| "invalid child BOOTTIME sequence".to_owned())?,
        monotonic_domain: required("monotonic_domain")?.to_owned(),
        monotonic_ticks_ns: required("monotonic_ticks_ns")?
            .parse()
            .map_err(|_| "invalid child MONOTONIC ticks".to_owned())?,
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
fn run() -> Result<(), String> {
    if std::env::args().nth(1).as_deref() == Some("--child") {
        let identity = read_identity()?;
        print_child_identity(&identity);
        return Ok(());
    }

    let parent = read_identity()?;
    let executable =
        std::env::current_exe().map_err(|error| format!("current executable path: {error}"))?;
    let child_output = Command::new(executable)
        .arg("--child")
        .output()
        .map_err(|error| format!("spawn child process: {error}"))?;

    if !child_output.status.success() {
        return Err(format!(
            "child probe failed (status {:?}): {}",
            child_output.status,
            String::from_utf8_lossy(&child_output.stderr).trim()
        ));
    }

    let child_stdout = String::from_utf8(child_output.stdout)
        .map_err(|_| "child probe output was not valid UTF-8".to_owned())?;
    let child = parse_child_identity(&child_stdout)?;

    let parent_kernel_epoch = boot_and_namespace_prefix(&parent.boottime_domain)?;
    let child_kernel_epoch = boot_and_namespace_prefix(&child.boottime_domain)?;
    if parent_kernel_epoch != child_kernel_epoch {
        return Err(
            "boot ID or time-namespace identity changed while the child was running".to_owned(),
        );
    }
    if parent.pid == child.pid {
        return Err("parent and child unexpectedly reported the same process ID".to_owned());
    }
    if parent.boottime_domain == child.boottime_domain {
        return Err("BOOTTIME process-scoped domains were not separated".to_owned());
    }
    if parent.monotonic_domain == child.monotonic_domain {
        return Err("MONOTONIC process-scoped domains were not separated".to_owned());
    }
    if child.boottime_ticks_ns < parent.boottime_ticks_ns {
        return Err("BOOTTIME ticks regressed between parent and child".to_owned());
    }

    println!("=== BA read-only cross-process clock epoch probe ===");
    println!("No clock, namespace, power, cgroup, scheduler or hardware settings are changed.");
    println!("parent_pid={}", parent.pid);
    println!("child_pid={}", child.pid);
    println!("parent_boottime_domain={}", parent.boottime_domain);
    println!("child_boottime_domain={}", child.boottime_domain);
    println!("parent_boottime_sequence={}", parent.boottime_sequence);
    println!("child_boottime_sequence={}", child.boottime_sequence);
    println!("parent_monotonic_domain={}", parent.monotonic_domain);
    println!("child_monotonic_domain={}", child.monotonic_domain);
    println!("parent_monotonic_ticks_ns={}", parent.monotonic_ticks_ns);
    println!("child_monotonic_ticks_ns={}", child.monotonic_ticks_ns);
    println!("assessment=distinct_process_epochs_confirmed_same_boot_and_time_namespace");
    println!("Probe completed. No host settings were written.");
    Ok(())
}

#[cfg(target_os = "linux")]
fn main() {
    if let Err(error) = run() {
        eprintln!("temporal_process_epoch_probe failed: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("temporal_process_epoch_probe requires Linux BOOTTIME and MONOTONIC clocks");
    std::process::exit(1);
}
