// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Interactive, read-only Linux suspend/resume clock comparison.
//!
//! Run from the repository root:
//! cargo run --manifest-path ba_core/Cargo.toml --release --example temporal_suspend_probe
//!
//! The process remains alive while the operator suspends and resumes the host.
//! It never initiates suspend, writes power settings, changes cgroups, or needs
//! elevated privileges. The operator must save work and suspend the machine
//! through the normal desktop/system interface.

#[cfg(target_os = "linux")]
fn main() -> Result<(), String> {
    use ba_core::linux_clock::{boottime_reference, LinuxActiveClock};
    use std::io;

    let boottime_before =
        boottime_reference().map_err(|error| format!("BOOTTIME before: {error:?}"))?;
    let active_clock =
        LinuxActiveClock::new().map_err(|error| format!("MONOTONIC clock setup: {error:?}"))?;
    let active_before = active_clock.reference();

    println!("=== BA read-only suspend/resume clock probe ===");
    println!("No power, scheduler, cgroup, firmware or hardware settings will be changed.");
    println!("Keep this process and terminal open. Suspend the computer manually,");
    println!("resume it, then press ENTER in this terminal.");
    println!();
    println!("boot_domain_before={}", boottime_before.domain.encoded());
    println!("boottime_before_ns={}", boottime_before.ticks_ns);
    println!("boottime_resolution_ns={}", boottime_before.resolution_ns);
    println!("active_domain_before={}", active_before.domain.encoded());
    println!("monotonic_before_ns={}", active_before.ticks_ns);
    println!("monotonic_resolution_ns={}", active_before.resolution_ns);
    println!();
    print!("Press ENTER only after the machine has resumed: ");
    io::Write::flush(&mut io::stdout()).map_err(|error| format!("stdout flush: {error}"))?;

    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .map_err(|error| format!("stdin read: {error}"))?;

    let boottime_after =
        boottime_reference().map_err(|error| format!("BOOTTIME after: {error:?}"))?;
    let active_after = active_clock.reference();

    if boottime_before.domain != boottime_after.domain {
        return Err(format!(
            "BOOTTIME domain changed during probe: before={} after={}",
            boottime_before.domain.encoded(),
            boottime_after.domain.encoded()
        ));
    }
    if active_before.domain != active_after.domain {
        return Err("MONOTONIC process clock identity changed during probe".to_owned());
    }

    let boottime_delta_ns = boottime_after
        .ticks_ns
        .checked_sub(boottime_before.ticks_ns)
        .ok_or_else(|| "BOOTTIME regressed".to_owned())?;
    let monotonic_delta_ns = active_after
        .ticks_ns
        .checked_sub(active_before.ticks_ns)
        .ok_or_else(|| "MONOTONIC regressed".to_owned())?;

    let observed_excess_ns = boottime_delta_ns.saturating_sub(monotonic_delta_ns);
    let resolution_margin_ns = u128::from(boottime_before.resolution_ns)
        + u128::from(boottime_after.resolution_ns)
        + u128::from(active_before.resolution_ns)
        + u128::from(active_after.resolution_ns);
    let conservative_excess_lower_bound_ns =
        observed_excess_ns.saturating_sub(resolution_margin_ns);

    println!();
    println!("=== Result ===");
    println!("boot_domain_after={}", boottime_after.domain.encoded());
    println!("active_domain_after={}", active_after.domain.encoded());
    println!("boottime_delta_ns={boottime_delta_ns}");
    println!("monotonic_delta_ns={monotonic_delta_ns}");
    println!("boottime_minus_monotonic_ns={observed_excess_ns}");
    println!("resolution_margin_ns={resolution_margin_ns}");
    println!("conservative_excess_lower_bound_ns={conservative_excess_lower_bound_ns}");

    if conservative_excess_lower_bound_ns > 0 {
        println!("assessment=suspend-inclusive excess detected beyond declared resolution margin");
    } else {
        println!("assessment=no suspend-inclusive excess distinguishable beyond declared resolution margin");
    }

    println!("Probe completed. No host settings were written.");
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("temporal_suspend_probe requires Linux BOOTTIME and MONOTONIC clocks");
}
