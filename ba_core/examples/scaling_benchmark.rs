// Copyright © 2026 K410Sh4. All rights reserved.
// SPDX-License-Identifier: LicenseRef-AILocal-Universal-Proprietary

//! Reproducible, dependency-free scaling benchmark for the BA Core state updates.
//!
//! Run with:
//! cargo run --release --manifest-path ba_core/Cargo.toml --example scaling_benchmark
//!
//! Fixture construction and cloning occur outside the timed interval. The
//! benchmark reports measurements from the current host; it does not impose
//! machine-independent pass/fail thresholds.

use std::hint::black_box;
use std::time::Instant;

use ba_core::allostasis::{AllostasisSystem, AllostaticRegion};
use ba_core::homeostasis::{HomeostasisSystem, HomeostaticRegion};
use ba_core::signal_ecology::{SignalEcology, SignalEdge, SignalRegion};
use ba_core::{Connection, EnvironmentState, Region, Unit, World};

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

fn make_allostasis(count: usize) -> AllostasisSystem {
    AllostasisSystem {
        regions: (0..count)
            .map(|index| {
                let target = 0.5;
                AllostaticRegion {
                    id: region_id(index),
                    target,
                    reference_target: target,
                    desired_target: if index % 2 == 0 { 0.4 } else { 0.6 },
                    lower_target_bound: 0.0,
                    upper_target_bound: 1.0,
                    persistence_tau: 5.0,
                    persistence_memory: 0.0,
                    activation_threshold: 0.5,
                    deactivation_threshold: 0.05,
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

fn report(name: &str, regions: usize, iterations: usize, mut operation: impl FnMut() -> u128) {
    for _ in 0..3 {
        black_box(operation());
    }

    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        samples.push(operation());
    }
    samples.sort_unstable();

    let median = if samples.len() % 2 == 0 {
        let upper = samples[samples.len() / 2];
        let lower = samples[samples.len() / 2 - 1];
        lower + (upper - lower) / 2
    } else {
        samples[samples.len() / 2]
    };
    let p95_index = (samples.len() * 95).div_ceil(100).saturating_sub(1);
    let p95 = samples[p95_index.min(samples.len() - 1)];

    println!("{name},{regions},{iterations},{median},{p95}");
}

fn main() {
    println!("mechanism,regions,iterations,median_ns,p95_ns");

    for count in [64_usize, 256, 1024, 4096] {
        let iterations = if count <= 256 {
            100
        } else if count <= 1024 {
            50
        } else {
            20
        };

        let world_base = make_world(count);
        report("world.transport_signals", count, iterations, || {
            let mut world = world_base.clone();
            let start = Instant::now();
            world.transport_signals().expect("valid world transport");
            black_box(world.regions[count / 2].signal);
            start.elapsed().as_nanos()
        });

        let signal_base = make_signal_ecology(count);
        report("signal_ecology.step", count, iterations, || {
            let mut ecology = signal_base.clone();
            let start = Instant::now();
            let result = ecology.step(0.1).expect("valid signal ecology step");
            black_box((result.final_mass, result.mass_balance_residual));
            start.elapsed().as_nanos()
        });

        let homeostasis_base = make_homeostasis(count);
        let disturbances: Vec<_> = (0..count)
            .rev()
            .map(|index| (region_id(index), 0.001))
            .collect();
        report("homeostasis.step", count, iterations, || {
            let mut system = homeostasis_base.clone();
            let start = Instant::now();
            let result = system
                .step(0.1, &disturbances, 0.01)
                .expect("valid homeostasis step");
            black_box(result.regions.len());
            start.elapsed().as_nanos()
        });

        let allostasis_base = make_allostasis(count);
        let desired_targets: Vec<_> = (0..count)
            .rev()
            .map(|index| (region_id(index), if index % 2 == 0 { 0.4 } else { 0.6 }))
            .collect();
        report("allostasis.step", count, iterations, || {
            let mut system = allostasis_base.clone();
            let start = Instant::now();
            let result = system
                .step(0.1, &desired_targets)
                .expect("valid allostasis step");
            black_box(result.regions.len());
            start.elapsed().as_nanos()
        });
    }
}
