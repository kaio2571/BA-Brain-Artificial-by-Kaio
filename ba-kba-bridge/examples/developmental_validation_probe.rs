// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic three-front integration probe.
//!
//! The environmental schedule is synthetic and controlled. The probe must
//! reference a previously accepted real Linux Shadow cycle in the same private
//! SQLite Journal. No active phenotype, lineage, runtime component or host
//! resource setting is modified.

use ba_core::allostasis::{AllostasisSystem, AllostaticRegion};
use ba_core::connectome::{
    Connectome, ConnectomeCase, ConnectomeNode, ConnectomeNodeRole, PlasticityPolicy, Synapse,
};
use ba_core::developmental_memory::{
    DevelopmentalEpisode, DevelopmentalIdentityManifest, DevelopmentalMemory, DevelopmentalPillar,
    DevelopmentalPillarReference, PillarMaturity,
};
use ba_core::homeostasis::{HomeostasisSystem, HomeostaticRegion};
use ba_core::integrated_adaptive_loop::{
    AdaptivePhenotype, IntegratedAdaptiveLoop, RegionalAdaptivePolicy,
};
use ba_core::signal_ecology::{SignalEcology, SignalReceptor, SignalRegion};
use ba_kba_resource_bridge::{
    persist_organism_state, record_developmental_episode, restore_organism_state,
    OrganismStateCapture,
};
use kba_cognitive_runtime::{DecisionJournal, ExecutionLedger};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

fn build_integrated_loop() -> IntegratedAdaptiveLoop {
    IntegratedAdaptiveLoop {
        signals: SignalEcology {
            regions: vec![SignalRegion {
                id: 1,
                volume: 1.0,
                concentration: 0.2,
                production_rate: 0.0,
                uptake_rate: 0.0,
                degradation_rate: 0.0,
            }],
            edges: Vec::new(),
        },
        homeostasis: HomeostasisSystem {
            regions: vec![HomeostaticRegion {
                id: 1,
                state: 0.5,
                // Legacy standalone target is not mutated by the integrated path.
                target: 0.5,
                lower_bound: 0.0,
                upper_bound: 1.0,
                gain: 0.8,
                max_adjustment_rate: 0.5,
                energy_reserve: 10.0,
                energy_cost_per_unit: 0.1,
            }],
        },
        allostasis: AllostasisSystem {
            regions: vec![build_allostatic_region()],
        },
        phenotypes: vec![AdaptivePhenotype {
            region_id: 1,
            axes: [0.5, 0.5],
            sensitivity: [1.0, 1.0],
            learning_rate: 0.5,
            max_change_per_step: 0.1,
            plasticity_reserve: 10.0,
            cost_per_unit: 0.2,
        }],
        policies: vec![RegionalAdaptivePolicy {
            region_id: 1,
            allostatic_target_offset: 0.1,
            allostatic_target_gain: 1.0,
            phenotype_target_offset: [0.0, 1.0],
            phenotype_target_gain: [1.0, -1.0],
            homeostatic_disturbance_rate: 0.0,
            homeostatic_tolerance: 0.01,
        }],
        receptor: SignalReceptor {
            half_saturation: 0.5,
            cooperativity: 1.0,
            sensitivity: 1.0,
        },
        tick: 0,
    }
}

fn build_allostatic_region() -> AllostaticRegion {
    AllostaticRegion {
        id: 1,
        target: 0.5,
        reference_target: 0.5,
        desired_target: 0.5,
        lower_target_bound: 0.0,
        upper_target_bound: 1.0,
        persistence_tau: 0.5,
        persistence_memory: 0.0,
        activation_threshold: 0.04,
        deactivation_threshold: 0.01,
        adaptation_active: false,
        adaptation_gain: 1.0,
        max_target_change_rate: 0.2,
        adaptation_reserve: 10.0,
        adaptation_cost_per_unit: 0.1,
        allostatic_load: 0.0,
        maintenance_load_rate: 0.01,
        load_recovery_rate: 0.1,
    }
}

fn build_connectome() -> Connectome {
    Connectome {
        revision: 1,
        nodes: vec![
            ConnectomeNode {
                id: 1,
                layer: 0,
                role: ConnectomeNodeRole::Input,
                bias: 0.0,
            },
            ConnectomeNode {
                id: 2,
                layer: 1,
                role: ConnectomeNodeRole::Output,
                bias: 0.0,
            },
        ],
        synapses: vec![Synapse {
            id: 1,
            source: 1,
            target: 2,
            weight: 0.1,
            minimum_weight: -0.8,
            maximum_weight: 0.8,
        }],
    }
}

fn case(input: f64, target: f64) -> ConnectomeCase {
    ConnectomeCase {
        inputs: BTreeMap::from([(1, input)]),
        targets: BTreeMap::from([(2, target)]),
    }
}

fn build_identity() -> DevelopmentalIdentityManifest {
    DevelopmentalIdentityManifest {
        schema_version: 1,
        identity_id: "ba-zyphon-developmental-probe-v0.1".to_owned(),
        lineage_reference: "lineage:uninitialized".to_owned(),
        active_phenotype_snapshot_ref: "phenotype:active-baseline-v1".to_owned(),
        pillars: vec![
            DevelopmentalPillarReference {
                pillar: DevelopmentalPillar::NeuralDna,
                maturity: PillarMaturity::SpecificationOnly,
                revision: "contract-v0.1".to_owned(),
                source_ref: "docs/BA_DEVELOPMENTAL_SUBSTRATE_V0.1.md".to_owned(),
                validation_ref: None,
                content_sha256: None,
            },
            DevelopmentalPillarReference {
                pillar: DevelopmentalPillar::NeuralStem,
                maturity: PillarMaturity::SpecificationOnly,
                revision: "contract-v0.1".to_owned(),
                source_ref: "docs/BA_DEVELOPMENTAL_SUBSTRATE_V0.1.md".to_owned(),
                validation_ref: None,
                content_sha256: None,
            },
            DevelopmentalPillarReference {
                pillar: DevelopmentalPillar::Backbone,
                maturity: PillarMaturity::SpecificationOnly,
                revision: "roadmap-reference-v0.1".to_owned(),
                source_ref: "docs/BA_ROADMAP.md".to_owned(),
                validation_ref: None,
                content_sha256: None,
            },
        ],
    }
}

fn run(journal_directory: &Path, source_shadow_cycle_id: &str) -> Result<(), Box<dyn Error>> {
    let metadata = fs::symlink_metadata(journal_directory)?;
    if !metadata.file_type().is_dir() || metadata.file_type().is_symlink() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Journal path must be a real directory, not a symlink",
        )
        .into());
    }

    let database = journal_directory.join("temporal-shadow.sqlite3");
    let mut ledger = ExecutionLedger::open(&database)?;
    ledger.verify_integrity()?;
    let journal = DecisionJournal;

    // Front A: same stateful organism object across baseline, pressure and recovery.
    let mut organism = build_integrated_loop();
    let initial_mass = organism.signals.total_mass();

    for _ in 0..10 {
        organism.step(0.1)?;
    }
    let baseline_target = organism.allostasis.regions[0].target;

    organism.signals.regions[0].concentration = 0.9;
    for _ in 0..20 {
        organism.step(0.1)?;
    }
    let pressure_target = organism.allostasis.regions[0].target;
    let pressure_phenotype = organism.phenotypes[0].axes;

    organism.signals.regions[0].concentration = 0.2;
    let mut last_cycle = None;
    for _ in 0..20 {
        last_cycle = Some(organism.step(0.1)?);
    }
    let recovery_target = organism.allostasis.regions[0].target;
    let final_phenotype = organism.phenotypes[0].axes;
    let mass_residual = last_cycle
        .as_ref()
        .map(|report| report.signal.mass_balance_residual)
        .unwrap_or(f64::NAN);
    if !mass_residual.is_finite()
        || mass_residual.abs() > 1e-9
        || !organism.signals.total_mass().is_finite()
        || (organism.signals.total_mass() - initial_mass).abs() > 1e-9
        || pressure_target <= baseline_target
        || recovery_target >= pressure_target
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            "integrated adaptive series failed its baseline/pressure/recovery invariants",
        )
        .into());
    }

    // Front C: create an isolated functional-plasticity candidate and evaluate
    // it on held-out cases. The active connectome is never modified.
    let connectome = build_connectome();
    let training = vec![case(0.4, 0.8), case(0.7, 0.8)];
    let validation = vec![
        case(0.5, 0.8),
        case(0.6, 0.8),
        case(0.8, 0.8),
        case(0.9, 0.8),
    ];
    let plasticity_policy = PlasticityPolicy {
        learning_rate: 0.5,
        maximum_absolute_weight_change: 0.2,
        minimum_mean_error_improvement: 0.001,
        maximum_worst_case_regression: 0.02,
    };
    let candidate =
        connectome.propose_weight_plasticity(&training, &validation, plasticity_policy)?;
    let evaluation = connectome.evaluate_candidate(&candidate, &validation, plasticity_policy)?;

    // Front B: bind NeuralDNA/NeuralStem/BACKBONE as spec-only references.
    // Recording an accepted candidate does not change the active snapshot.
    let identity = build_identity();
    let mut memory = DevelopmentalMemory::new(identity.clone())?;
    let episode = DevelopmentalEpisode {
        episode_id: format!("episode-{}-tick-{}", source_shadow_cycle_id, organism.tick),
        identity_id: identity.identity_id.clone(),
        source_shadow_cycle_id: source_shadow_cycle_id.to_owned(),
        adaptive_cycle_tick: organism.tick,
        phenotype_snapshot_before: identity.active_phenotype_snapshot_ref.clone(),
        phenotype_snapshot_candidate: format!("phenotype:candidate-tick-{}", organism.tick),
        connectome_evaluation: evaluation,
    };
    memory.append_episode(episode.clone())?;

    let receipt = record_developmental_episode(&mut ledger, &journal, &identity, &episode)?;

    // The developmental fixture is intentionally kept separate from physical
    // sensor evidence. Persist it through P2 in the same Ledger that contains
    // the accepted real Shadow cycle and its integrated-cycle provenance.
    let developmental_phenotypes = build_integrated_loop().phenotypes;
    let capture_id = format!("capture-{source_shadow_cycle_id}");
    let archive_receipt = persist_organism_state(
        &mut ledger,
        OrganismStateCapture {
            capture_id: &capture_id,
            memory: &memory,
            connectome: &connectome,
            candidate: Some(&candidate),
            phenotypes: &developmental_phenotypes,
            parent_manifest_snapshot_id: None,
        },
    )?;
    ledger.verify_integrity()?;

    // Exercise a real storage-boundary reopen before reporting durable success.
    // This is a close/reopen recovery check, not a power-loss or crash-injection test.
    drop(ledger);
    let reopened_ledger = ExecutionLedger::open(database)?;
    reopened_ledger.verify_integrity()?;
    let restored = restore_organism_state(
        &reopened_ledger,
        &archive_receipt.manifest.snapshot_id,
    )?;
    if restored.identity != identity
        || restored.memory != memory
        || restored.connectome != connectome
        || restored.candidate_connectome.as_ref() != Some(&candidate)
        || restored.phenotypes != developmental_phenotypes
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            "organism-state restore round-trip differs from the captured developmental state",
        )
        .into());
    }
    let mut after_sequence = 0_i64;
    let mut recovered_episode = false;
    loop {
        let page = journal.list_page(&reopened_ledger, after_sequence, 100)?;
        for event in &page.events {
            if event.payload.subject_id == episode.episode_id
                && event.payload.details.get("record_type").map(String::as_str)
                    == Some("developmental_episode_recorded")
            {
                recovered_episode = true;
            }
        }
        match page.next_after_sequence {
            Some(next) => after_sequence = next,
            None => break,
        }
    }
    if !recovered_episode {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            "developmental episode was not recoverable after Journal reopen",
        )
        .into());
    }
    reopened_ledger.verify_integrity()?;

    println!("=== BA three-front integration validation ===");
    println!("environment_source=deterministic_controlled_fixture");
    println!("host_resource_evidence=accepted_shadow_cycle_reference");
    println!("source_shadow_cycle_id={source_shadow_cycle_id}");
    println!("adaptive_cycle_ticks={}", organism.tick);
    println!("baseline_defended_target={baseline_target}");
    println!("pressure_defended_target={pressure_target}");
    println!("recovery_defended_target={recovery_target}");
    println!("phenotype_during_pressure={pressure_phenotype:?}");
    println!("phenotype_after_recovery={final_phenotype:?}");
    println!("signal_mass_initial={initial_mass}");
    println!("signal_mass_final={}", organism.signals.total_mass());
    println!("signal_mass_residual={mass_residual}");
    println!("connectome_base_revision={}", evaluation.base_revision);
    println!(
        "connectome_candidate_revision={}",
        evaluation.candidate_revision
    );
    println!("connectome_decision={:?}", evaluation.decision);
    println!(
        "connectome_baseline_mean_error={}",
        evaluation.baseline.mean_squared_error
    );
    println!(
        "connectome_candidate_mean_error={}",
        evaluation.validation.mean_squared_error
    );
    println!(
        "connectome_worst_case_regression={}",
        evaluation.worst_case_regression
    );
    println!(
        "developmental_episodes_in_memory={}",
        memory.episodes().len()
    );
    println!(
        "active_phenotype_snapshot={}",
        memory.active_phenotype_snapshot_ref()
    );
    println!("active_phenotype_promoted=false");
    println!("neural_dna_neural_stem_backbone_maturity=specification_only");
    println!("hereditary_state_mutated=false");
    println!("structural_connectome_rewiring=false");
    println!("journal_first_sequence={}", receipt.first_sequence);
    println!("journal_last_sequence={}", receipt.last_sequence);
    println!("journal_integrity=verified");
    println!("journal_reopen_integrity=verified");
    println!("developmental_episode_recovered_after_reopen=true");
    println!("organism_manifest_snapshot_id={}", archive_receipt.manifest.snapshot_id);
    println!("organism_state_restore_round_trip=verified");
    println!("organism_state_restore_read_only=true");
    println!("organism_state_active_phenotype_promoted=false");
    println!("recovery_scope=close_reopen_not_crash_injection");
    println!("runtime_execution=false");
    println!("host_resource_mutations=none");
    println!("probe_result=completed");
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "usage: developmental_validation_probe <private-journal-directory> <accepted-shadow-cycle-id>",
        )
        .into());
    }
    run(Path::new(&args[0]), &args[1])
}
