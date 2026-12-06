// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Two-process physical adaptive-checkpoint save/restore probe.
//!
//! Capture invocation (the process exits after saving):
//! cargo run --manifest-path ba_core/Cargo.toml --release --example adaptive_checkpoint_probe -- capture /tmp/ba-adaptive-checkpoint-v1.bacp
//!
//! Verify invocation (run only after capture has exited):
//! cargo run --manifest-path ba_core/Cargo.toml --release --example adaptive_checkpoint_probe -- verify /tmp/ba-adaptive-checkpoint-v1.bacp
//!
//! This probe writes only the explicitly named local checkpoint file. It does
//! not modify system clocks, power management, namespaces, cgroups, scheduler,
//! firmware, device settings or hardware configuration.

#[cfg(target_os = "linux")]
use ba_core::adaptive_checkpoint::AdaptiveCheckpoint;
#[cfg(target_os = "linux")]
use ba_core::allostasis::{AllostasisSystem, AllostaticRegion};
#[cfg(target_os = "linux")]
use ba_core::homeostasis::{HomeostasisSystem, HomeostaticRegion};
#[cfg(target_os = "linux")]
use ba_core::linux_clock::{boottime_reference, LinuxActiveClock};
#[cfg(target_os = "linux")]
use ba_core::temporal_adaptive_cycle::TemporalAdaptiveCycle;
#[cfg(target_os = "linux")]
use ba_core::{Connection, EnvironmentState, Region, Unit, World};

#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
fn allostasis_fixture(restored_source_state: bool) -> AllostasisSystem {
    let source = restored_source_state;
    AllostasisSystem {
        regions: vec![AllostaticRegion {
            id: 7,
            target: if source { 0.65 } else { 0.15 },
            reference_target: -0.1,
            desired_target: if source { 0.72 } else { 0.2 },
            lower_target_bound: -1.0,
            upper_target_bound: 1.0,
            persistence_tau: 2.5,
            persistence_memory: if source { 0.37 } else { -0.12 },
            activation_threshold: 0.45,
            deactivation_threshold: 0.12,
            adaptation_active: source,
            adaptation_gain: 0.3,
            max_target_change_rate: 0.2,
            adaptation_reserve: if source { 0.43 } else { 0.91 },
            adaptation_cost_per_unit: 0.75,
            allostatic_load: if source { 0.84 } else { 0.11 },
            maintenance_load_rate: 0.02,
            load_recovery_rate: 0.03,
        }],
    }
}

#[cfg(target_os = "linux")]
fn homeostasis_fixture(restored_source_state: bool) -> HomeostasisSystem {
    let source = restored_source_state;
    HomeostasisSystem {
        regions: vec![HomeostaticRegion {
            id: 8,
            state: if source { 0.42 } else { -0.2 },
            target: 0.1,
            lower_bound: -1.0,
            upper_bound: 1.0,
            gain: 0.4,
            max_adjustment_rate: 0.25,
            energy_reserve: if source { 0.38 } else { 0.88 },
            energy_cost_per_unit: 0.5,
        }],
    }
}

#[cfg(target_os = "linux")]
fn source_world() -> World {
    World {
        regions: vec![
            Region {
                id: 100,
                niche_id: 10,
                environment: EnvironmentState {
                    conditions: [0.2, 0.3],
                },
                signal: 0.4,
                units: vec![Unit {
                    id: 1001,
                    phenotype: [0.9, 0.1],
                    sensitivity: [0.7, 0.6],
                    learning_rate: 0.18,
                }],
            },
            Region {
                id: 200,
                niche_id: 20,
                environment: EnvironmentState {
                    conditions: [0.7, 0.7],
                },
                signal: 0.2,
                units: vec![],
            },
        ],
        connections: vec![Connection {
            a: 100,
            b: 200,
            permeability: 0.2,
        }],
        diffusion_rate: 0.2,
    }
}

#[cfg(target_os = "linux")]
fn destination_world() -> World {
    // Reverse region order to prove restore keys units and regions by identity,
    // not by vector index. Region 200 is intentionally empty in both processes.
    World {
        regions: vec![
            Region {
                id: 200,
                niche_id: 20,
                environment: EnvironmentState {
                    conditions: [0.15, 0.35],
                },
                signal: 0.95,
                units: vec![],
            },
            Region {
                id: 100,
                niche_id: 10,
                environment: EnvironmentState {
                    conditions: [0.75, 0.65],
                },
                signal: 0.83,
                units: vec![Unit {
                    id: 1001,
                    phenotype: [0.1, 0.9],
                    sensitivity: [0.2, 0.3],
                    learning_rate: 0.05,
                }],
            },
        ],
        connections: vec![Connection {
            a: 100,
            b: 200,
            permeability: 0.7,
        }],
        diffusion_rate: 0.6,
    }
}

#[cfg(target_os = "linux")]
fn fail(message: impl Into<String>) -> String {
    message.into()
}

#[cfg(target_os = "linux")]
fn capture(path: &Path) -> Result<(), String> {
    let allostasis = allostasis_fixture(true);
    let homeostasis = homeostasis_fixture(true);
    let world = source_world();
    let checkpoint = AdaptiveCheckpoint::capture(&allostasis, &homeostasis, &world)
        .map_err(|e| format!("{e:?}"))?;
    checkpoint
        .save_atomic(path)
        .map_err(|e| format!("save checkpoint: {e:?}"))?;

    let metadata = std::fs::metadata(path).map_err(|e| format!("inspect checkpoint: {e}"))?;

    println!("=== BA adaptive checkpoint probe: capture ===");
    println!("pid={}", std::process::id());
    println!("checkpoint_path={}", path.display());
    println!("checkpoint_bytes={}", metadata.len());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        println!("checkpoint_mode={:04o}", metadata.mode() & 0o777);
        if metadata.mode() & 0o777 != 0o600 {
            return Err("checkpoint permissions were not 0600".to_owned());
        }
    }
    println!("allostasis_region_id=7");
    println!("allostasis_target=0.65");
    println!("allostasis_adaptation_reserve=0.43");
    println!("allostasis_load=0.84");
    println!("homeostasis_region_id=8");
    println!("homeostasis_state=0.42");
    println!("homeostasis_energy_reserve=0.38");
    println!("unit_key=100:1001");
    println!("unit_phenotype=0.9,0.1");
    println!("unit_sensitivity=0.7,0.6");
    println!("unit_learning_rate=0.18");
    println!("world_region_ids=100,200");
    println!("empty_region_id=200");
    println!("assessment=captured; terminate this process before verify");
    Ok(())
}

#[cfg(target_os = "linux")]
fn verify(path: &Path) -> Result<(), String> {
    let mut allostasis = allostasis_fixture(false);
    let mut homeostasis = homeostasis_fixture(false);
    let mut world = destination_world();

    let current_environment_100 = world
        .regions
        .iter()
        .find(|region| region.id == 100)
        .ok_or_else(|| fail("destination region 100 missing"))?
        .environment;
    let current_environment_200 = world
        .regions
        .iter()
        .find(|region| region.id == 200)
        .ok_or_else(|| fail("destination region 200 missing"))?
        .environment;
    let current_signal_100 = world
        .regions
        .iter()
        .find(|region| region.id == 100)
        .ok_or_else(|| fail("destination region 100 missing"))?
        .signal;
    let current_signal_200 = world
        .regions
        .iter()
        .find(|region| region.id == 200)
        .ok_or_else(|| fail("destination region 200 missing"))?
        .signal;
    let current_connections = world.connections.clone();
    let current_diffusion_rate = world.diffusion_rate;

    let checkpoint =
        AdaptiveCheckpoint::load(path).map_err(|e| format!("load checkpoint: {e:?}"))?;
    checkpoint
        .restore_into(&mut allostasis, &mut homeostasis, &mut world)
        .map_err(|e| format!("restore checkpoint: {e:?}"))?;

    let allostatic = allostasis
        .regions
        .iter()
        .find(|region| region.id == 7)
        .ok_or_else(|| fail("restored allostasis region 7 missing"))?;
    ensure(
        allostatic.target == 0.65,
        "allostatic target was not restored",
    )?;
    ensure(
        allostatic.adaptation_reserve == 0.43,
        "allostatic reserve was not restored",
    )?;
    ensure(
        allostatic.allostatic_load == 0.84,
        "allostatic load was not restored",
    )?;
    ensure(
        allostatic.persistence_memory == 0.37 && allostatic.adaptation_active,
        "allostatic persistence state was not restored",
    )?;

    let homeostatic = homeostasis
        .regions
        .iter()
        .find(|region| region.id == 8)
        .ok_or_else(|| fail("restored homeostasis region 8 missing"))?;
    ensure(
        homeostatic.state == 0.42,
        "homeostatic state was not restored",
    )?;
    ensure(
        homeostatic.energy_reserve == 0.38,
        "homeostatic energy reserve was not restored",
    )?;

    let unit = world
        .regions
        .iter()
        .find(|region| region.id == 100)
        .and_then(|region| region.units.iter().find(|unit| unit.id == 1001))
        .ok_or_else(|| fail("restored unit (100,1001) missing"))?;
    ensure(
        unit.phenotype == [0.9, 0.1],
        "unit phenotype was not restored",
    )?;
    ensure(
        unit.sensitivity == [0.7, 0.6],
        "unit sensitivity was not restored",
    )?;
    ensure(
        unit.learning_rate == 0.18,
        "unit learning rate was not restored",
    )?;

    let region_100 = world
        .regions
        .iter()
        .find(|region| region.id == 100)
        .ok_or_else(|| fail("destination region 100 missing after restore"))?;
    let region_200 = world
        .regions
        .iter()
        .find(|region| region.id == 200)
        .ok_or_else(|| fail("destination region 200 missing after restore"))?;
    ensure(
        region_100.environment == current_environment_100
            && region_200.environment == current_environment_200,
        "current destination environmental readings were overwritten",
    )?;
    ensure(
        region_100.signal == current_signal_100 && region_200.signal == current_signal_200,
        "current destination signal concentrations were overwritten",
    )?;
    ensure(
        world.connections == current_connections && world.diffusion_rate == current_diffusion_rate,
        "destination world connectivity/diffusion configuration was overwritten",
    )?;
    ensure(
        region_200.units.is_empty(),
        "empty destination region identity was not preserved",
    )?;

    // A restored process gets a new temporal baseline; the checkpoint never
    // contains clock epochs, sample sequences, hysteresis or active dt state.
    let active_clock = LinuxActiveClock::new().map_err(|e| format!("new active clock: {e:?}"))?;
    let active_reference = active_clock.reference();
    let _new_cycle = TemporalAdaptiveCycle::new(&active_reference)
        .map_err(|e| format!("new temporal adaptive cycle: {e:?}"))?;
    let freshness_reference =
        boottime_reference().map_err(|e| format!("fresh BOOTTIME reference: {e:?}"))?;

    std::fs::remove_file(path).map_err(|e| format!("remove verified checkpoint: {e}"))?;

    println!("=== BA adaptive checkpoint probe: verify ===");
    println!("pid={}", std::process::id());
    println!("restored_allostasis_target={}", allostatic.target);
    println!(
        "restored_allostasis_reserve={}",
        allostatic.adaptation_reserve
    );
    println!("restored_allostatic_load={}", allostatic.allostatic_load);
    println!("restored_homeostasis_state={}", homeostatic.state);
    println!(
        "restored_homeostasis_energy_reserve={}",
        homeostatic.energy_reserve
    );
    println!(
        "restored_unit_phenotype={},{}",
        unit.phenotype[0], unit.phenotype[1]
    );
    println!(
        "restored_unit_sensitivity={},{}",
        unit.sensitivity[0], unit.sensitivity[1]
    );
    println!("restored_unit_learning_rate={}", unit.learning_rate);
    println!("destination_environment_preserved=true");
    println!("destination_signals_preserved=true");
    println!("destination_connections_preserved=true");
    println!("empty_region_identity_preserved=true");
    println!(
        "fresh_active_clock_domain={}",
        active_reference.domain.encoded()
    );
    println!(
        "freshness_clock_domain={}",
        freshness_reference.domain.encoded()
    );
    println!("snapshot_cleanup=removed");
    println!("assessment=adaptive_state_restored_environment_preserved_and_new_temporal_epoch_initialized");
    Ok(())
}

#[cfg(target_os = "linux")]
fn ensure(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

#[cfg(target_os = "linux")]
fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let command = args
        .next()
        .and_then(|value| value.into_string().ok())
        .ok_or_else(|| {
            "usage: adaptive_checkpoint_probe <capture|verify> <checkpoint-path>".to_owned()
        })?;
    let path = args
        .next()
        .map(PathBuf::from)
        .ok_or_else(|| "missing checkpoint path".to_owned())?;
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
        eprintln!("adaptive_checkpoint_probe failed: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("adaptive_checkpoint_probe requires Linux clock-domain adapters");
    std::process::exit(1);
}
