// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only Linux probe for the BA Self-Model and advisory metabolic budget.
//!
//! Run without sudo:
//! cargo run --manifest-path ba_core/Cargo.toml --release --example metabolic_probe
//!
//! Optional explicit policy (no machine-independent defaults are assumed):
//! cargo run --manifest-path ba_core/Cargo.toml --release --example metabolic_probe --
//!   <cpu-reserve-fraction> <max-evolution-cpu-fraction> <ram-reserve-bytes>
//!   <max-evolution-ram-bytes> <minimum-estimate-confidence>

#[cfg(target_os = "linux")]
fn main() -> Result<(), String> {
    use ba_core::cgroup_memory_budget::advisory_cgroup_memory_budget;
    use ba_core::hardware_telemetry::BodyTelemetryProvider;
    use ba_core::linux_clock::boottime_reference;
    use ba_core::linux_hwmon_telemetry::LinuxHwmonTelemetryProvider;
    use ba_core::linux_proc_telemetry::LinuxProcTelemetryProvider;
    use ba_core::linux_process_memory_telemetry::LinuxProcessMemoryTelemetryProvider;
    use ba_core::metabolic_model::{
        MetabolicBudgetPolicy, SelfModelComposition, SelfModelSnapshot,
    };
    use ba_core::temporal_regulation::TemporalSequenceGuard;
    use std::str::FromStr;
    use std::thread;
    use std::time::Duration;

    fn parse<T: FromStr>(value: &str, name: &str) -> Result<T, String> {
        value
            .parse::<T>()
            .map_err(|_| format!("argumento inválido: {name}"))
    }

    fn print_snapshot(snapshot: &SelfModelSnapshot) {
        println!(
            "provider={} clock={} tick={}",
            snapshot.provider_id,
            snapshot.captured_at_clock_domain,
            snapshot.captured_at_monotonic_ticks
        );
        for item in snapshot.observations() {
            println!(
                "metric={:?} scope={:?} device={:?} status={:?} value={:?} unit={:?} confidence={:?} method={:?}",
                item.metric,
                item.scope,
                item.device_id,
                item.status,
                item.value,
                item.unit,
                item.confidence,
                item.estimation_method
            );
        }
    }

    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let policy = match arguments.as_slice() {
        [] => None,
        [cpu_reserve, max_cpu, ram_reserve, max_ram, min_confidence] => {
            Some(MetabolicBudgetPolicy {
                cpu_reserve_fraction: parse(cpu_reserve, "cpu-reserve-fraction")?,
                max_evolution_cpu_fraction: parse(max_cpu, "max-evolution-cpu-fraction")?,
                memory_reserve_bytes: parse(ram_reserve, "ram-reserve-bytes")?,
                max_evolution_memory_bytes: parse(max_ram, "max-evolution-ram-bytes")?,
                minimum_estimate_confidence: parse(
                    min_confidence,
                    "minimum-estimate-confidence",
                )?,
            })
        }
        _ => {
            return Err(
                "uso: metabolic_probe [cpu-reserve max-cpu ram-reserve-bytes max-ram-bytes min-confidence]"
                    .to_owned(),
            )
        }
    };

    let proc_provider = LinuxProcTelemetryProvider::default();
    let _warmup = proc_provider
        .snapshot()
        .map_err(|error| format!("procfs warm-up: {error:?}"))?;
    thread::sleep(Duration::from_millis(500));
    let proc_batch = proc_provider
        .snapshot()
        .map_err(|error| format!("procfs snapshot: {error:?}"))?;
    let proc_snapshot = SelfModelSnapshot::from_telemetry(&proc_batch)
        .map_err(|error| format!("procfs self-model: {error:?}"))?;

    println!("=== Linux procfs / host resource snapshot ===");
    print_snapshot(&proc_snapshot);

    let mut composition_batches = vec![proc_batch];

    if let Some(policy) = policy {
        let budget = proc_snapshot
            .advisory_evolution_budget(&policy)
            .map_err(|error| format!("metabolic budget: {error:?}"))?;
        println!("=== Advisory evolutionary budget (not enforced) ===");
        println!(
            "cpu_fraction_of_system={:?} cpu_evidence={:?}",
            budget.cpu_fraction_of_system, budget.cpu_evidence
        );
        println!(
            "memory_bytes={:?} memory_evidence={:?} enforcement={:?}",
            budget.memory_bytes, budget.memory_evidence, budget.enforcement
        );
    } else {
        println!("Policy not supplied: no resource budget was calculated.");
    }

    let process_memory_provider = LinuxProcessMemoryTelemetryProvider::default();
    match process_memory_provider.snapshot() {
        Ok(batch) => match SelfModelSnapshot::from_telemetry(&batch) {
            Ok(snapshot) => {
                println!("=== Linux process and cgroup memory observations ===");
                print_snapshot(&snapshot);
                composition_batches.push(batch);
            }
            Err(error) => println!("process memory batch rejected: {error:?}"),
        },
        Err(error) => println!("process memory provider unavailable: {error:?}"),
    }

    let hwmon_provider = LinuxHwmonTelemetryProvider::default();
    match hwmon_provider.snapshot() {
        Ok(batch) => match SelfModelSnapshot::from_telemetry(&batch) {
            Ok(snapshot) => {
                println!("=== Linux hwmon temperature observations ===");
                print_snapshot(&snapshot);
                composition_batches.push(batch);
            }
            Err(error) => println!("hwmon batch rejected: {error:?}"),
        },
        Err(error) => println!("hwmon unavailable: {error:?}"),
    }

    let temporal_reference =
        boottime_reference().map_err(|error| format!("BOOTTIME reference: {error:?}"))?;
    let mut sequence_guard = TemporalSequenceGuard::default();
    match SelfModelComposition::from_batches_with_sequence(
        &composition_batches,
        &temporal_reference.domain,
        &mut sequence_guard,
    ) {
        Ok(composition) => {
            println!("=== Cross-provider Self-Model composition ===");
            println!(
                "sources={} observations={}",
                composition.sources().len(),
                composition.observations().count()
            );
            for source in composition.sources() {
                println!(
                    "source={} clock={} tick={} observations={}",
                    source.provider_id,
                    source.captured_at_clock_domain,
                    source.captured_at_monotonic_ticks,
                    source.observations().len()
                );
            }

            if let Some(policy) = policy {
                match advisory_cgroup_memory_budget(&composition, "cgroup:self", &policy) {
                    Ok(budget) => {
                        println!("=== Cgroup-scoped advisory memory budget ===");
                        println!(
                            "device={} current={:?} hard_limit={:?} soft_pressure_threshold={:?} enforcement={:?}",
                            budget.device_id(),
                            budget.current(),
                            budget.hard_limit(),
                            budget.soft_pressure_threshold(),
                            budget.enforcement()
                        );
                    }
                    Err(error) => println!("cgroup memory budget rejected: {error:?}"),
                }
            }
        }
        Err(error) => println!("cross-provider composition rejected: {error:?}"),
    }

    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("metabolic_probe requires Linux procfs and hwmon providers");
}
