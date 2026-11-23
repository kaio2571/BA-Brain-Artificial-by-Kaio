// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Sustained single-mechanism workload for external RAPL/RSS measurement.
//!
//! Example:
//! cargo run --release --manifest-path ba_core/Cargo.toml --example energy_benchmark -- \
//!   --mechanism world.transport_signals --regions 4096 --iterations 5000
//!
//! Fixture construction is outside the internal timer. The selected state is
//! advanced repeatedly (persistent state) to model a sustained runtime path.
//! External RAPL brackets include process startup and fixture construction.
//! This example does not access privileged counters or control hardware.

use std::env;
use std::hint::black_box;
use std::time::Instant;

use ba_core::allostasis::{AllostasisSystem, AllostaticRegion};
use ba_core::homeostasis::{HomeostasisSystem, HomeostaticRegion};
use ba_core::signal_ecology::{SignalEcology, SignalEdge, SignalRegion};
use ba_core::{Connection, EnvironmentState, Region, Unit, World};

const SUPPORTED_REGIONS: [usize; 4] = [64, 256, 1024, 4096];
const MAX_ITERATIONS: usize = 10_000_000;
const ADAPTIVE_CYCLE_PHASE_STEPS: usize = 150;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AllostasisProfile {
    Subthreshold,
    AdaptiveCycle,
}

impl AllostasisProfile {
    fn label(self) -> &'static str {
        match self {
            Self::Subthreshold => "subthreshold",
            Self::AdaptiveCycle => "adaptive-cycle",
        }
    }
}

#[derive(Debug)]
struct Config {
    mechanism: String,
    regions: usize,
    iterations: usize,
    allostasis_profile: AllostasisProfile,
}

fn usage() -> &'static str {
    "Usage: energy_benchmark --mechanism <world.transport_signals|signal_ecology.step|homeostasis.step|allostasis.step> --regions <64|256|1024|4096> --iterations <positive integer <= 10000000> [--allostasis-profile <subthreshold|adaptive-cycle> (allostasis.step only; default: subthreshold)]"
}

fn parse_args() -> Result<Config, String> {
    let mut mechanism = None;
    let mut regions = None;
    let mut iterations = None;
    let mut allostasis_profile_arg: Option<String> = None;

    let mut args = env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("Missing value for {flag}\n{}", usage()))?;

        match flag.as_str() {
            "--mechanism" => mechanism = Some(value),
            "--regions" => {
                regions = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| format!("Invalid region count: {value}"))?,
                );
            }
            "--iterations" => {
                iterations = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| format!("Invalid iteration count: {value}"))?,
                );
            }
            "--allostasis-profile" => allostasis_profile_arg = Some(value),
            _ => return Err(format!("Unknown argument: {flag}\n{}", usage())),
        }
    }

    let mechanism = mechanism.ok_or_else(|| usage().to_string())?;
    let regions = regions.ok_or_else(|| usage().to_string())?;
    let iterations = iterations.ok_or_else(|| usage().to_string())?;

    if ![
        "world.transport_signals",
        "signal_ecology.step",
        "homeostasis.step",
        "allostasis.step",
    ]
    .contains(&mechanism.as_str())
    {
        return Err(format!("Unsupported mechanism: {mechanism}\n{}", usage()));
    }
    if !SUPPORTED_REGIONS.contains(&regions) {
        return Err(format!(
            "Unsupported region count: {regions}; supported: {SUPPORTED_REGIONS:?}"
        ));
    }
    if iterations == 0 || iterations > MAX_ITERATIONS {
        return Err(format!("Iterations must be between 1 and {MAX_ITERATIONS}"));
    }
    if allostasis_profile_arg.is_some() && mechanism != "allostasis.step" {
        return Err("--allostasis-profile is only valid with --mechanism allostasis.step".into());
    }
    let allostasis_profile = match allostasis_profile_arg.as_deref() {
        None | Some("subthreshold") => AllostasisProfile::Subthreshold,
        Some("adaptive-cycle") => AllostasisProfile::AdaptiveCycle,
        Some(other) => {
            return Err(format!(
                "Unsupported allostasis profile: {other}\n{}",
                usage()
            ))
        }
    };

    Ok(Config {
        mechanism,
        regions,
        iterations,
        allostasis_profile,
    })
}

fn region_id(index: usize) -> u32 {
    index as u32 * 3 + 10
}

fn make_world(count: usize) -> World {
    let regions = (0..count)
        .map(|index| Region {
            id: region_id(index),
            niche_id: (index % 8) as u32,
            environment: EnvironmentState {
                conditions: if index % 2 == 0 {
                    [0.2, 0.8]
                } else {
                    [0.8, 0.2]
                },
            },
            signal: if index % 2 == 0 { 0.75 } else { 0.25 },
            units: vec![Unit {
                id: index as u64 + 1,
                phenotype: [0.5, 0.5],
                sensitivity: [0.8, 0.9],
                learning_rate: 0.1,
            }],
        })
        .collect();

    let connections = (1..count)
        .map(|index| Connection {
            a: region_id(index - 1),
            b: region_id(index),
            permeability: 0.1,
        })
        .collect();

    World {
        regions,
        connections,
        diffusion_rate: 0.2,
    }
}

fn make_signal_ecology(count: usize) -> SignalEcology {
    let regions = (0..count)
        .map(|index| SignalRegion {
            id: region_id(index),
            volume: 1.0 + (index % 5) as f64 * 0.25,
            concentration: if index % 2 == 0 { 0.75 } else { 0.25 },
            production_rate: 0.01,
            uptake_rate: 0.02,
            degradation_rate: 0.01,
        })
        .collect();

    let edges = (1..count)
        .map(|index| SignalEdge {
            a: region_id(index - 1),
            b: region_id(index),
            conductance: 0.02,
        })
        .collect();

    SignalEcology { regions, edges }
}

fn make_homeostasis(count: usize) -> HomeostasisSystem {
    HomeostasisSystem {
        regions: (0..count)
            .map(|index| HomeostaticRegion {
                id: region_id(index),
                state: 0.3,
                target: if index % 2 == 0 { 0.4 } else { 0.6 },
                lower_bound: 0.0,
                upper_bound: 1.0,
                gain: 0.5,
                max_adjustment_rate: 0.1,
                energy_reserve: 100.0,
                energy_cost_per_unit: 0.25,
            })
            .collect(),
    }
}

fn make_allostasis(count: usize, profile: AllostasisProfile) -> AllostasisSystem {
    AllostasisSystem {
        regions: (0..count)
            .map(|index| {
                let target = 0.5;
                let (desired_target, activation_threshold, deactivation_threshold) = match profile {
                    AllostasisProfile::Subthreshold => {
                        (if index % 2 == 0 { 0.4 } else { 0.6 }, 0.5, 0.05)
                    }
                    AllostasisProfile::AdaptiveCycle => {
                        (if index % 2 == 0 { 0.9 } else { 0.1 }, 0.15, 0.03)
                    }
                };
                AllostaticRegion {
                    id: region_id(index),
                    target,
                    reference_target: target,
                    desired_target,
                    lower_target_bound: 0.0,
                    upper_target_bound: 1.0,
                    persistence_tau: 5.0,
                    persistence_memory: 0.0,
                    activation_threshold,
                    deactivation_threshold,
                    adaptation_active: false,
                    adaptation_gain: 0.5,
                    max_target_change_rate: 0.1,
                    adaptation_reserve: 100.0,
                    adaptation_cost_per_unit: 0.25,
                    allostatic_load: 0.0,
                    maintenance_load_rate: 0.02,
                    load_recovery_rate: 0.05,
                }
            })
            .collect(),
    }
}

fn make_allostasis_updates(
    count: usize,
    profile: AllostasisProfile,
    high_phase: bool,
) -> Vec<(u32, f64)> {
    (0..count)
        .rev()
        .map(|index| {
            let desired_target = match profile {
                AllostasisProfile::Subthreshold => {
                    if index % 2 == 0 {
                        0.4
                    } else {
                        0.6
                    }
                }
                AllostasisProfile::AdaptiveCycle => {
                    let region_is_high = (index % 2 == 0) == high_phase;
                    if region_is_high {
                        0.9
                    } else {
                        0.1
                    }
                }
            };
            (region_id(index), desired_target)
        })
        .collect()
}

const BENCHMARK_RECORD_SCHEMA_VERSION: u8 = 2;

fn workload_topology_and_edge_count(config: &Config) -> (&'static str, usize) {
    match config.mechanism.as_str() {
        "world.transport_signals" | "signal_ecology.step" => {
            ("sparse_line", config.regions.saturating_sub(1))
        }
        "homeostasis.step" | "allostasis.step" => ("independent_regions", 0),
        _ => unreachable!("mechanism validated during argument parsing"),
    }
}

fn format_result(config: &Config, elapsed_ns: u128) -> String {
    let profile = if config.mechanism == "allostasis.step" {
        config.allostasis_profile.label()
    } else {
        "n/a"
    };
    let (topology, edge_count) = workload_topology_and_edge_count(config);
    let source_revision =
        ba_core::build_provenance::compiled_source_revision().unwrap_or("unknown");

    format!(
        "record_schema_version,mechanism,allostasis_profile,topology,regions,edges,iterations,stateful_iterations,resets_fixture_each_iteration,elapsed_ns,mean_ns_per_step,source_revision\n{},{},{},{},{},{},{},true,false,{},{:.3},{}",
        BENCHMARK_RECORD_SCHEMA_VERSION,
        config.mechanism,
        profile,
        topology,
        config.regions,
        edge_count,
        config.iterations,
        elapsed_ns,
        elapsed_ns as f64 / config.iterations as f64,
        source_revision
    )
}

fn print_result(config: &Config, elapsed_ns: u128) {
    println!("{}", format_result(config, elapsed_ns));
}

fn execute(config: Config) {
    let count = config.regions;

    match config.mechanism.as_str() {
        "world.transport_signals" => {
            let mut world = make_world(count);
            let start = Instant::now();
            for _ in 0..config.iterations {
                world.transport_signals().expect("valid world transport");
                black_box(world.regions[count / 2].signal);
            }
            let elapsed_ns = start.elapsed().as_nanos();
            print_result(&config, elapsed_ns);
            black_box(world);
        }
        "signal_ecology.step" => {
            let mut ecology = make_signal_ecology(count);
            let start = Instant::now();
            for _ in 0..config.iterations {
                let result = ecology.step(0.1).expect("valid signal ecology step");
                black_box((result.final_mass, result.mass_balance_residual));
            }
            let elapsed_ns = start.elapsed().as_nanos();
            print_result(&config, elapsed_ns);
            black_box(ecology);
        }
        "homeostasis.step" => {
            let mut system = make_homeostasis(count);
            let disturbances: Vec<_> = (0..count)
                .rev()
                .map(|index| (region_id(index), 0.001))
                .collect();
            let start = Instant::now();
            for _ in 0..config.iterations {
                let result = system
                    .step(0.1, &disturbances, 0.01)
                    .expect("valid homeostasis step");
                black_box(result.regions.len());
            }
            let elapsed_ns = start.elapsed().as_nanos();
            print_result(&config, elapsed_ns);
            black_box(system);
        }
        "allostasis.step" => {
            let mut system = make_allostasis(count, config.allostasis_profile);
            // Prebuild both update vectors outside the timed loop. The adaptive
            // profile alternates local cues every fixed number of simulation steps.
            let subthreshold_targets =
                make_allostasis_updates(count, AllostasisProfile::Subthreshold, true);
            let high_targets =
                make_allostasis_updates(count, AllostasisProfile::AdaptiveCycle, true);
            let low_targets =
                make_allostasis_updates(count, AllostasisProfile::AdaptiveCycle, false);
            let start = Instant::now();
            for iteration in 0..config.iterations {
                let desired_targets = match config.allostasis_profile {
                    AllostasisProfile::Subthreshold => &subthreshold_targets,
                    AllostasisProfile::AdaptiveCycle => {
                        if (iteration / ADAPTIVE_CYCLE_PHASE_STEPS) % 2 == 0 {
                            &high_targets
                        } else {
                            &low_targets
                        }
                    }
                };
                let result = system
                    .step(0.1, desired_targets)
                    .expect("valid allostasis step");
                black_box(result.regions.len());
            }
            let elapsed_ns = start.elapsed().as_nanos();
            print_result(&config, elapsed_ns);
            black_box(system);
        }
        _ => unreachable!("mechanism validated during argument parsing"),
    }
}

fn main() {
    match parse_args() {
        Ok(config) => execute(config),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benchmark_record_includes_compiled_revision_and_workload_identity() {
        let config = Config {
            mechanism: "signal_ecology.step".to_owned(),
            regions: 64,
            iterations: 500,
            allostasis_profile: AllostasisProfile::Subthreshold,
        };
        let output = format_result(&config, 1_234_567);
        let mut lines = output.lines();

        assert_eq!(
            lines.next(),
            Some("record_schema_version,mechanism,allostasis_profile,topology,regions,edges,iterations,stateful_iterations,resets_fixture_each_iteration,elapsed_ns,mean_ns_per_step,source_revision")
        );

        let row: Vec<_> = lines.next().unwrap().split(',').collect();
        assert_eq!(row.len(), 12);
        assert_eq!(row[0], "2");
        assert_eq!(row[1], "signal_ecology.step");
        assert_eq!(row[2], "n/a");
        assert_eq!(row[3], "sparse_line");
        assert_eq!(row[4], "64");
        assert_eq!(row[5], "63");
        assert_eq!(row[6], "500");
        assert_eq!(row[7], "true");
        assert_eq!(row[8], "false");
        assert_eq!(row[9], "1234567");
        assert_eq!(row[10], "2469.134");
        assert_eq!(
            row[11],
            ba_core::build_provenance::compiled_source_revision().unwrap_or("unknown")
        );
        assert!(lines.next().is_none());
    }

    #[test]
    fn independent_region_workloads_emit_zero_edges() {
        let config = Config {
            mechanism: "allostasis.step".to_owned(),
            regions: 256,
            iterations: 4_000,
            allostasis_profile: AllostasisProfile::AdaptiveCycle,
        };
        let output = format_result(&config, 8_000_000);
        let row: Vec<_> = output.lines().nth(1).unwrap().split(',').collect();

        assert_eq!(row[2], "adaptive-cycle");
        assert_eq!(row[3], "independent_regions");
        assert_eq!(row[4], "256");
        assert_eq!(row[5], "0");
    }

    #[test]
    fn subthreshold_profile_keeps_adaptation_inactive() {
        let count = 8;
        let mut system = make_allostasis(count, AllostasisProfile::Subthreshold);
        let updates = make_allostasis_updates(count, AllostasisProfile::Subthreshold, true);

        for _ in 0..1_000 {
            let report = system.step(0.1, &updates).unwrap();
            assert!(report
                .regions
                .iter()
                .all(|region| !region.adaptation_active));
        }

        assert!(system
            .regions
            .iter()
            .all(|region| (region.target - 0.5).abs() < 1e-12));
    }

    #[test]
    fn adaptive_cycle_crosses_threshold_and_moves_opposing_local_targets() {
        let count = 8;
        let mut system = make_allostasis(count, AllostasisProfile::AdaptiveCycle);
        let high_targets = make_allostasis_updates(count, AllostasisProfile::AdaptiveCycle, true);
        let low_targets = make_allostasis_updates(count, AllostasisProfile::AdaptiveCycle, false);
        let mut active_steps = 0usize;
        let mut nonzero_target_changes = 0usize;

        for iteration in 0..(ADAPTIVE_CYCLE_PHASE_STEPS * 4) {
            let desired_targets = if (iteration / ADAPTIVE_CYCLE_PHASE_STEPS) % 2 == 0 {
                &high_targets
            } else {
                &low_targets
            };
            let report = system.step(0.1, desired_targets).unwrap();
            active_steps += report
                .regions
                .iter()
                .filter(|region| region.adaptation_active)
                .count();
            nonzero_target_changes += report
                .regions
                .iter()
                .filter(|region| region.target_change.abs() > 0.0)
                .count();
        }

        assert!(
            active_steps > 0,
            "adaptive cycle must cross activation threshold"
        );
        assert!(
            nonzero_target_changes > 0,
            "adaptive cycle must move defended targets"
        );
        for (index, region) in system.regions.iter().enumerate() {
            if index % 2 == 0 {
                assert!(
                    region.target < 0.3,
                    "even region should track final low cue"
                );
            } else {
                assert!(
                    region.target > 0.7,
                    "odd region should track final high cue"
                );
            }
        }
    }
}
