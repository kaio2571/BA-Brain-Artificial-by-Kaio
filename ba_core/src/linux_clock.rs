// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Shared read-only Linux CLOCK_BOOTTIME reference.
//!
//! `/proc/uptime` is generated from the kernel boottime clock and includes suspend.
//! The kernel currently formats this value to centiseconds, so the reported
//! resolution is conservatively 10 ms rather than an assumed 1 ns. The clock
//! domain includes both the kernel boot ID and time-namespace identity because
//! Linux time namespaces can offset CLOCK_BOOTTIME values.
//!
//! This adapter never writes procfs, changes namespace state, or invokes commands.

use crate::hardware_telemetry::SampleTime;
use crate::temporal_regulation::{ClockDomain, SuspendSemantics, TemporalReference};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const UPTIME_PATH: &str = "/proc/uptime";
const BOOT_ID_PATH: &str = "/proc/sys/kernel/random/boot_id";
const TIME_NAMESPACE_PATH: &str = "/proc/self/ns/time";
const BOOTTIME_RESOLUTION_NS: u64 = 10_000_000;

static NEXT_TELEMETRY_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static PROCESS_EPOCH_TOKEN: OnceLock<Result<String, LinuxClockError>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxClockError {
    Io,
    InvalidUptime,
    InvalidBootId,
    InvalidTimeNamespace,
    InvalidResolution,
    ArithmeticOverflow,
}

impl From<io::Error> for LinuxClockError {
    fn from(_: io::Error) -> Self {
        Self::Io
    }
}

fn process_epoch_token() -> Result<&'static str, LinuxClockError> {
    match PROCESS_EPOCH_TOKEN.get_or_init(|| {
        let wall_epoch_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| LinuxClockError::InvalidResolution)?
            .as_nanos();
        Ok(format!(
            "pid-{}:process-wall-ns-{}",
            std::process::id(),
            wall_epoch_ns
        ))
    }) {
        Ok(token) => Ok(token.as_str()),
        Err(error) => Err(*error),
    }
}

fn next_telemetry_sequence() -> Result<u64, LinuxClockError> {
    loop {
        let current = NEXT_TELEMETRY_SEQUENCE.load(Ordering::Relaxed);
        let next = current
            .checked_add(1)
            .ok_or(LinuxClockError::ArithmeticOverflow)?;
        if NEXT_TELEMETRY_SEQUENCE
            .compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            return Ok(current);
        }
    }
}

/// Read a shared, boot- and time-namespace-qualified BOOTTIME sample.
pub fn boottime_sample_time() -> Result<SampleTime, LinuxClockError> {
    let uptime = fs::read_to_string(UPTIME_PATH)?;
    let ticks_ns = parse_uptime_ns(&uptime)?;

    let boot_id = fs::read_to_string(BOOT_ID_PATH)?;
    let boot_id = boot_id.trim();
    if boot_id.is_empty() || boot_id.chars().any(char::is_whitespace) {
        return Err(LinuxClockError::InvalidBootId);
    }

    let namespace = fs::read_link(TIME_NAMESPACE_PATH)?;
    let namespace_id = parse_time_namespace_id(&namespace)?;
    let process_epoch = process_epoch_token()?;
    let sequence = next_telemetry_sequence()?;

    Ok(SampleTime {
        clock_domain: format!("linux-clock-boottime@{boot_id}:time-{namespace_id}:{process_epoch}"),
        monotonic_ticks: ticks_ns,
        resolution_ns: Some(BOOTTIME_RESOLUTION_NS),
        sequence: Some(sequence),
    })
}

/// Read the current BOOTTIME reference for central freshness assessment.
pub fn boottime_reference() -> Result<TemporalReference, LinuxClockError> {
    let sample = boottime_sample_time()?;
    let (source, epoch) = sample
        .clock_domain
        .split_once('@')
        .ok_or(LinuxClockError::InvalidTimeNamespace)?;
    Ok(TemporalReference {
        domain: ClockDomain {
            source: source.to_owned(),
            epoch: epoch.to_owned(),
        },
        ticks_ns: sample.monotonic_ticks,
        resolution_ns: sample.resolution_ns.ok_or(LinuxClockError::InvalidUptime)?,
        suspend_semantics: SuspendSemantics::IncludesSuspend,
    })
}

static NEXT_ACTIVE_CLOCK_INSTANCE: AtomicU64 = AtomicU64::new(1);

/// Linux active-time clock backed by Rust's `Instant` (UNIX CLOCK_MONOTONIC).
///
/// Its epoch is process-instance scoped and includes the boot/time namespace.
/// The resolution is the smallest positive interval observed during a bounded
/// startup probe; this deliberately avoids claiming the clock's theoretical
/// hardware or kernel resolution.
#[derive(Debug)]
pub struct LinuxActiveClock {
    origin: Instant,
    domain: ClockDomain,
    observed_resolution_ns: u64,
}

impl LinuxActiveClock {
    pub fn new() -> Result<Self, LinuxClockError> {
        let boot_sample = boottime_sample_time()?;
        let wall_epoch_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| LinuxClockError::InvalidResolution)?
            .as_nanos();
        let instance = loop {
            let current = NEXT_ACTIVE_CLOCK_INSTANCE.load(Ordering::Relaxed);
            let next = current
                .checked_add(1)
                .ok_or(LinuxClockError::ArithmeticOverflow)?;
            if NEXT_ACTIVE_CLOCK_INSTANCE
                .compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                break current;
            }
        };
        let observed_resolution_ns = measure_instant_resolution_ns()?;
        let origin = Instant::now();

        Ok(Self {
            origin,
            domain: ClockDomain {
                source: "linux-clock-monotonic".to_owned(),
                epoch: format!(
                    "{}:pid-{}:boot-ns-{}:wall-ns-{}:instance-{}",
                    boot_sample.clock_domain,
                    std::process::id(),
                    boot_sample.monotonic_ticks,
                    wall_epoch_ns,
                    instance
                ),
            },
            observed_resolution_ns,
        })
    }

    pub fn reference(&self) -> TemporalReference {
        TemporalReference {
            domain: self.domain.clone(),
            ticks_ns: self.origin.elapsed().as_nanos(),
            resolution_ns: self.observed_resolution_ns,
            suspend_semantics: SuspendSemantics::ExcludesSuspend,
        }
    }
}

fn measure_instant_resolution_ns() -> Result<u64, LinuxClockError> {
    let mut previous = Instant::now();
    let mut smallest_positive_delta = None;

    for _ in 0..2_048 {
        let current = Instant::now();
        if let Some(delta) = current.checked_duration_since(previous) {
            let delta_ns = delta.as_nanos();
            if delta_ns > 0 {
                smallest_positive_delta = Some(
                    smallest_positive_delta
                        .map_or(delta_ns, |smallest: u128| smallest.min(delta_ns)),
                );
            }
        }
        previous = current;
    }

    let observed = smallest_positive_delta.ok_or(LinuxClockError::InvalidResolution)?;
    u64::try_from(observed).map_err(|_| LinuxClockError::ArithmeticOverflow)
}

/// Parse the first `/proc/uptime` field into nanoseconds without floating point.
fn parse_uptime_ns(contents: &str) -> Result<u128, LinuxClockError> {
    let uptime = contents
        .split_whitespace()
        .next()
        .ok_or(LinuxClockError::InvalidUptime)?;
    let (seconds, fraction) = match uptime.split_once('.') {
        Some(parts) => parts,
        None => (uptime, ""),
    };
    if seconds.is_empty()
        || !seconds.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.len() > 9
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(LinuxClockError::InvalidUptime);
    }

    let seconds = seconds
        .parse::<u128>()
        .map_err(|_| LinuxClockError::ArithmeticOverflow)?;
    let fractional = if fraction.is_empty() {
        0
    } else {
        let value = fraction
            .parse::<u128>()
            .map_err(|_| LinuxClockError::InvalidUptime)?;
        value
            .checked_mul(10_u128.pow((9 - fraction.len()) as u32))
            .ok_or(LinuxClockError::ArithmeticOverflow)?
    };

    seconds
        .checked_mul(1_000_000_000)
        .and_then(|whole| whole.checked_add(fractional))
        .ok_or(LinuxClockError::ArithmeticOverflow)
}

fn parse_time_namespace_id(path: &Path) -> Result<String, LinuxClockError> {
    let target = path.to_str().ok_or(LinuxClockError::InvalidTimeNamespace)?;
    let id = target
        .strip_prefix("time:[")
        .and_then(|value| value.strip_suffix(']'))
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .ok_or(LinuxClockError::InvalidTimeNamespace)?;
    Ok(id.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn active_clock_uses_a_distinct_monotonic_domain() {
        let clock = LinuxActiveClock::new().unwrap();
        let first = clock.reference();
        let second = clock.reference();
        assert_eq!(first.domain.source, "linux-clock-monotonic");
        assert_eq!(first.domain, second.domain);
        assert!(second.ticks_ns >= first.ticks_ns);
        assert!(first.resolution_ns > 0);
        assert_eq!(first.suspend_semantics, SuspendSemantics::ExcludesSuspend);
    }

    #[test]
    fn separate_active_clock_instances_have_distinct_epochs() {
        let first = LinuxActiveClock::new().unwrap();
        let second = LinuxActiveClock::new().unwrap();
        let first_reference = first.reference();
        let second_reference = second.reference();

        assert_eq!(first_reference.domain.source, "linux-clock-monotonic");
        assert_eq!(second_reference.domain.source, "linux-clock-monotonic");
        assert_ne!(first_reference.domain, second_reference.domain);
        assert_eq!(
            first_reference.suspend_semantics,
            SuspendSemantics::ExcludesSuspend
        );
        assert_eq!(
            second_reference.suspend_semantics,
            SuspendSemantics::ExcludesSuspend
        );
    }

    #[test]
    fn live_boottime_reference_has_boot_and_time_namespace_identity() {
        let sample = boottime_sample_time().unwrap();
        let next_sample = boottime_sample_time().unwrap();
        let reference = boottime_reference().unwrap();
        assert!(sample.clock_domain.starts_with("linux-clock-boottime@"));
        assert_eq!(sample.clock_domain, reference.domain.encoded());
        assert_eq!(sample.clock_domain, next_sample.clock_domain);
        assert_eq!(sample.monotonic_ticks, reference.ticks_ns);
        assert_eq!(sample.resolution_ns, Some(BOOTTIME_RESOLUTION_NS));
        assert!(next_sample.sequence > sample.sequence);
        assert_eq!(
            reference.suspend_semantics,
            SuspendSemantics::IncludesSuspend
        );
    }

    #[test]
    fn parses_centisecond_uptime_as_exact_nanoseconds() {
        assert_eq!(parse_uptime_ns("123.45 678.90\n"), Ok(123_450_000_000));
        assert_eq!(parse_uptime_ns("1.2 0.0"), Ok(1_200_000_000));
        assert_eq!(parse_uptime_ns("7 0"), Ok(7_000_000_000));
    }

    #[test]
    fn rejects_malformed_and_overflowing_uptime() {
        for invalid in ["", "x.12 0", ".12 0", "1.a 0", "1.1234567890 0"] {
            assert_eq!(
                parse_uptime_ns(invalid),
                Err(LinuxClockError::InvalidUptime)
            );
        }
        assert_eq!(
            parse_uptime_ns("340282366920938463463374607431768211455.0 0"),
            Err(LinuxClockError::ArithmeticOverflow)
        );
    }

    #[test]
    fn time_namespace_identity_is_parsed_without_guessing() {
        assert_eq!(
            parse_time_namespace_id(&PathBuf::from("time:[4026531834]")),
            Ok("4026531834".to_owned())
        );
        assert_eq!(
            parse_time_namespace_id(&PathBuf::from("time:[abc]")),
            Err(LinuxClockError::InvalidTimeNamespace)
        );
        assert_eq!(
            parse_time_namespace_id(&PathBuf::from("time:[]")),
            Err(LinuxClockError::InvalidTimeNamespace)
        );
    }
}
