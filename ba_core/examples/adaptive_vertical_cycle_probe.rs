// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic offline vertical slice across the BA organism subsystems.
//!
//! This probe deliberately uses synthetic telemetry and a synthetic delegated-scope
//! declaration. It exercises the existing Self-Model, metabolic/temporal cycle,
//! local homeostasis, spatial adaptation, checkpoint persistence and Shadow decision
//! engine in one process. It does not prove kernel delegation, instrument a real
//! workload, change cgroups, schedule host work or apply a remediation.

use ba_core::adaptive_checkpoint::AdaptiveCheckpoint;
use ba_core::adaptive_remediation::{
    AdaptiveRemediationDecisionEngine, AdaptiveRemediationPolicy, ApplicationPerformanceSnapshot,
    CgroupTargetIdentity, ShadowDecisionRequest, ShadowDecisionStatus, WorkloadProfile,
    WorkloadProfileDeclaration, WorkloadProfileRegistry,
};
use ba_core::allostasis::{AllostasisSystem, AllostaticRegion};
use ba_core::allostatic_resource_feedback::AllostaticResourceFeedbackPolicy;
use ba_core::body_survey::{BodySnapshot, ProviderReport, ProviderStatus};
use ba_core::cgroup_memory_budget::{
    advisory_cgroup_memory_budget_with_temporal_sequence, CgroupBudgetFreshnessPolicy,
};
use ba_core::hardware_telemetry::{
    MetricKind, MetricObservation, MetricScope, ObservationStatus, SampleTime, TelemetryBatch,
};
use ba_core::homeostasis::{HomeostasisSystem, HomeostaticRegion};
use ba_core::metabolic_model::{MetabolicBudgetPolicy, SelfModelComposition};
use ba_core::temporal_adaptive_cycle::{
    CpuBudgetRequirement, MemoryBudgetRequirement, TemporalAdaptiveCycle,
    TemporalAdaptiveCyclePolicy, TemporalAdaptiveCycleProviderInput,
    TemporalAdaptiveCycleProviderPolicy, TemporalMetabolicEligibilityPolicy,
};
use ba_core::temporal_evidence::{
    ProviderClockReference, ProviderMetricFreshnessPolicy, TemporalEvidenceConfiguration,
};
use ba_core::temporal_regulation::{
    ClockDomain, FreshnessPolicy, SuspendSemantics, TemporalHysteresisPolicy, TemporalReference,
    TemporalSequenceGuard, TemporalStepPolicy,
};
use ba_core::{Connection, EnvironmentState, Region, Unit, World};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;
const CGROUP_DEVICE: &str = "synthetic-cgroup:vertical-fixture";
const RAM_DEVICE: &str = "synthetic-memory-domain:ram";
const CGROUP_PROVIDER: &str = "synthetic-cgroup-telemetry-v1";
const PROC_PROVIDER: &str = "synthetic-procfs-telemetry-v1";
const APPLICATION_PROVIDER: &str = "synthetic-application-instrumentation-v1";

fn sample_time(domain: &ClockDomain, ticks_ns: u128, sequence: u64) -> SampleTime {
    SampleTime {
        clock_domain: domain.encoded(),
        monotonic_ticks: ticks_ns,
        resolution_ns: Some(1_000_000),
        sequence: Some(sequence),
    }
}

fn observation(
    metric: MetricKind,
    provider_id: &str,
    device_id: Option<&str>,
    scope: MetricScope,
    value: f64,
    sample: &SampleTime,
) -> MetricObservation<f64> {
    MetricObservation {
        metric,
        value: Some(value),
        unit: metric.expected_unit(),
        status: ObservationStatus::Measured,
        provider_id: provider_id.to_owned(),
        device_id: device_id.map(str::to_owned),
        scope,
        sampled_at: Some(sample.clone()),
        confidence: None,
        freshness_limit_ms: Some(2_000),
        estimation_method: None,
    }
}

fn synthetic_batches(domain: &ClockDomain) -> Vec<TelemetryBatch> {
    let resource_sample = sample_time(domain, 9_500_000_000, 1);
    let cgroup_batch = TelemetryBatch {
        provider_id: CGROUP_PROVIDER.to_owned(),
        captured_at: resource_sample.clone(),
        observations: vec![
            observation(
                MetricKind::CgroupMemoryCurrent,
                CGROUP_PROVIDER,
                Some(CGROUP_DEVICE),
                MetricScope::Cgroup,
                (800 * MIB) as f64,
                &resource_sample,
            ),
            observation(
                MetricKind::CgroupMemoryLimit,
                CGROUP_PROVIDER,
                Some(CGROUP_DEVICE),
                MetricScope::Cgroup,
                (2 * GIB) as f64,
                &resource_sample,
            ),
            observation(
                MetricKind::CgroupMemoryHigh,
                CGROUP_PROVIDER,
                Some(CGROUP_DEVICE),
                MetricScope::Cgroup,
                (700 * MIB) as f64,
                &resource_sample,
            ),
            observation(
                MetricKind::CgroupMemoryPressureSome,
                CGROUP_PROVIDER,
                Some(CGROUP_DEVICE),
                MetricScope::Cgroup,
                0.25,
                &resource_sample,
            ),
        ],
    };

    let system_sample = sample_time(domain, 9_500_000_000, 2);
    let proc_batch = TelemetryBatch {
        provider_id: PROC_PROVIDER.to_owned(),
        captured_at: system_sample.clone(),
        observations: vec![
            observation(
                MetricKind::CpuUtilization,
                PROC_PROVIDER,
                None,
                MetricScope::System,
                0.25,
                &system_sample,
            ),
            observation(
                MetricKind::MemoryUsed,
                PROC_PROVIDER,
                Some(RAM_DEVICE),
                MetricScope::MemoryDomain,
                (4 * GIB) as f64,
                &system_sample,
            ),
            observation(
                MetricKind::MemoryCapacity,
                PROC_PROVIDER,
                Some(RAM_DEVICE),
                MetricScope::MemoryDomain,
                (16 * GIB) as f64,
                &system_sample,
            ),
        ],
    };

    vec![cgroup_batch, proc_batch]
}

fn synthetic_snapshot(batches: &[TelemetryBatch]) -> BodySnapshot {
    BodySnapshot {
        collected_at: SampleTime {
            clock_domain: "synthetic-body-survey-clock-v1".to_owned(),
            monotonic_ticks: 10_000_000_000,
            resolution_ns: Some(1_000_000),
            sequence: None,
        },
        providers: batches
            .iter()
            .map(|batch| ProviderReport {
                provider_id: batch.provider_id.clone(),
                status: ProviderStatus::Available,
                metrics_reported: batch.observations.len(),
                error: None,
            })
            .collect(),
        batches: batches.to_vec(),
    }
}

fn freshness_reference(domain: ClockDomain) -> TemporalReference {
    TemporalReference {
        domain,
        ticks_ns: 10_000_000_000,
        resolution_ns: 1_000_000,
        suspend_semantics: SuspendSemantics::IncludesSuspend,
    }
}

fn active_reference(ticks_ns: u128) -> TemporalReference {
    TemporalReference {
        domain: ClockDomain {
            source: "linux-clock-monotonic".to_owned(),
            epoch: "synthetic-boot:vertical-cycle-process:active-clock-v1".to_owned(),
        },
        ticks_ns,
        resolution_ns: 1,
        suspend_semantics: SuspendSemantics::ExcludesSuspend,
    }
}

fn metabolic_policy() -> MetabolicBudgetPolicy {
    MetabolicBudgetPolicy {
        cpu_reserve_fraction: 0.10,
        max_evolution_cpu_fraction: 0.20,
        memory_reserve_bytes: 128 * MIB,
        max_evolution_memory_bytes: 256 * MIB,
        minimum_estimate_confidence: 0.70,
    }
}

fn freshness_policy() -> Result<FreshnessPolicy, String> {
    FreshnessPolicy::from_millis(2_000).map_err(|error| format!("freshness policy: {error:?}"))
}

fn cycle_policy() -> Result<TemporalAdaptiveCyclePolicy, String> {
    let freshness = freshness_policy()?;
    Ok(TemporalAdaptiveCyclePolicy {
        metabolic: metabolic_policy(),
        freshness: CgroupBudgetFreshnessPolicy {
            current: freshness,
            hard_limit: freshness,
            soft_pressure_threshold: freshness,
        },
        feedback: AllostaticResourceFeedbackPolicy {
            hard_scarcity_threshold_bytes: 64 * MIB,
            soft_pressure_threshold_bytes: 256 * MIB,
            pressure_rate_scale_basis_points: 5_000,
        },
        hysteresis: TemporalHysteresisPolicy {
            enter_pressure_samples: 1,
            enter_scarcity_samples: 1,
            exit_pressure_samples: 2,
            exit_scarcity_samples: 2,
            max_gap_ns: 1_000_000_000,
        },
        step: TemporalStepPolicy {
            max_step_ns: 500_000_000,
        },
    })
}

fn provider_evidence_configuration(
    freshness: &TemporalReference,
) -> Result<TemporalEvidenceConfiguration, String> {
    let metric_freshness = freshness_policy()?;
    let clock_references = [CGROUP_PROVIDER, PROC_PROVIDER]
        .into_iter()
        .map(|provider_id| ProviderClockReference {
            provider_id: provider_id.to_owned(),
            reference: freshness.clone(),
        });
    let metrics = [
        (CGROUP_PROVIDER, MetricKind::CgroupMemoryCurrent),
        (CGROUP_PROVIDER, MetricKind::CgroupMemoryLimit),
        (CGROUP_PROVIDER, MetricKind::CgroupMemoryHigh),
        (CGROUP_PROVIDER, MetricKind::CgroupMemoryPressureSome),
        (PROC_PROVIDER, MetricKind::CpuUtilization),
        (PROC_PROVIDER, MetricKind::MemoryUsed),
        (PROC_PROVIDER, MetricKind::MemoryCapacity),
    ];
    let freshness_policies =
        metrics
            .into_iter()
            .map(|(provider_id, metric)| ProviderMetricFreshnessPolicy {
                provider_id: provider_id.to_owned(),
                metric,
                policy: metric_freshness,
            });
    TemporalEvidenceConfiguration::new(clock_references, freshness_policies)
        .map_err(|error| format!("provider evidence configuration: {error:?}"))
}

fn allostasis_system() -> AllostasisSystem {
    AllostasisSystem {
        regions: vec![AllostaticRegion {
            id: 1,
            target: 0.0,
            reference_target: 0.0,
            desired_target: 0.0,
            lower_target_bound: -2.0,
            upper_target_bound: 2.0,
            persistence_tau: 5.0,
            persistence_memory: 1.0,
            activation_threshold: 0.5,
            deactivation_threshold: 0.05,
            adaptation_active: true,
            adaptation_gain: 0.5,
            max_target_change_rate: 0.1,
            adaptation_reserve: 10.0,
            adaptation_cost_per_unit: 0.25,
            allostatic_load: 0.0,
            maintenance_load_rate: 0.02,
            load_recovery_rate: 0.05,
        }],
    }
}

fn homeostasis_system() -> HomeostasisSystem {
    HomeostasisSystem {
        regions: vec![HomeostaticRegion {
            id: 1,
            state: 0.60,
            target: 0.50,
            lower_bound: 0.0,
            upper_bound: 1.0,
            gain: 0.5,
            max_adjustment_rate: 0.2,
            energy_reserve: 1.0,
            energy_cost_per_unit: 0.5,
        }],
    }
}

fn world() -> World {
    World {
        regions: vec![
            Region {
                id: 10,
                niche_id: 100,
                environment: EnvironmentState {
                    conditions: [0.1, 0.2],
                },
                signal: 0.2,
                units: vec![Unit {
                    id: 1001,
                    phenotype: [0.8, 0.8],
                    sensitivity: [0.7, 0.6],
                    learning_rate: 0.2,
                }],
            },
            Region {
                id: 20,
                niche_id: 200,
                environment: EnvironmentState {
                    conditions: [0.7, 0.6],
                },
                signal: 0.8,
                units: vec![Unit {
                    id: 2001,
                    phenotype: [0.2, 0.2],
                    sensitivity: [0.8, 0.7],
                    learning_rate: 0.15,
                }],
            },
        ],
        connections: vec![Connection {
            a: 10,
            b: 20,
            permeability: 0.25,
        }],
        diffusion_rate: 0.2,
    }
}

fn synthetic_target() -> CgroupTargetIdentity {
    CgroupTargetIdentity {
        boot_id: "boot-test-1".to_owned(),
        time_namespace_id: "time:[123]".to_owned(),
        cgroup_mount_id: 42,
        cgroup_device_major: 0,
        cgroup_device_minor: 42,
        cgroup_inode: 1001,
        diagnostic_path: "/synthetic/ba-workload".to_owned(),
        telemetry_device_id: CGROUP_DEVICE.to_owned(),
        // Synthetic fixture only. This is not kernel-verified delegation.
        delegated_non_root: true,
    }
}

fn evaluate_shadow(
    composition: &SelfModelComposition,
    budget: &ba_core::cgroup_memory_budget::CgroupMemoryBudget,
    target: &CgroupTargetIdentity,
    registry: &WorkloadProfileRegistry,
    application: &ApplicationPerformanceSnapshot,
    reference: &TemporalReference,
) -> Result<ba_core::adaptive_remediation::ShadowDecisionRecord, String> {
    let freshness = freshness_policy()?;
    let policy = AdaptiveRemediationPolicy {
        policy_id: "vertical-cycle-shadow-policy".to_owned(),
        version: 1,
        freshness,
        maximum_cross_source_skew_ns: 1_000_000_000,
        minimum_memory_pressure_some_fraction: 0.10,
        maximum_p99_latency_ms: 50.0,
        minimum_throughput_per_second: 100.0,
        maximum_error_fraction: 0.01,
        maximum_memory_high_increase_bytes: 128 * MIB,
        minimum_hard_headroom_after_proposal_bytes: 256 * MIB,
        maximum_proposal_duration_ms: 30_000,
        last_accepted_application_sequence: 19,
    };

    AdaptiveRemediationDecisionEngine::evaluate(ShadowDecisionRequest {
        decision_id: "vertical-cycle-shadow-decision-1",
        run_id: "vertical-cycle-run-1",
        profile_registry: registry,
        target,
        self_model: composition,
        cgroup_budget: budget,
        application_performance: application,
        temporal_reference: reference,
        policy: &policy,
    })
    .map_err(|error| format!("Shadow evaluation: {error:?}"))
}

fn require(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

fn checkpoint_path() -> Result<(PathBuf, PathBuf), String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("system time: {error}"))?
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "ba-adaptive-vertical-cycle-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir(&root)
        .map_err(|error| format!("create temporary checkpoint directory: {error}"))?;
    Ok((root.clone(), root.join("adaptive-state.bin")))
}

fn run() -> Result<(), String> {
    let freshness_domain = ClockDomain {
        source: "linux-clock-boottime".to_owned(),
        epoch: "boot-test-1:time-123:pid-42:process-wall-ns-1700000000000000000".to_owned(),
    };
    let freshness = freshness_reference(freshness_domain.clone());
    let batches = synthetic_batches(&freshness_domain);
    let snapshot = synthetic_snapshot(&batches);

    // 1. Provider-specific temporal cycle: qualify each provider stream and apply
    // explicit CPU/RAM eligibility alongside the independent cgroup gate.
    let mut allostasis = allostasis_system();
    let mut cycle = TemporalAdaptiveCycle::new(&active_reference(5_000_000_000))
        .map_err(|error| format!("create temporal cycle: {error:?}"))?;
    let evidence_configuration = provider_evidence_configuration(&freshness)?;
    let provider_policy = TemporalAdaptiveCycleProviderPolicy {
        cycle: cycle_policy()?,
        metabolic_eligibility: TemporalMetabolicEligibilityPolicy {
            cpu: CpuBudgetRequirement::Required {
                minimum_fraction: 0.20,
            },
            memory: MemoryBudgetRequirement::Required {
                device_id: Some(RAM_DEVICE.to_owned()),
                minimum_bytes: 256 * MIB,
            },
        },
    };
    let desired_targets = [(1, 0.8)];
    let cycle_report = cycle
        .step_with_provider_evidence(
            TemporalAdaptiveCycleProviderInput {
                snapshot: &snapshot,
                evidence_configuration: &evidence_configuration,
                freshness_reference: &freshness,
                active_reference: &active_reference(5_100_000_000),
                cgroup_device_id: CGROUP_DEVICE,
                policy: &provider_policy,
                desired_targets: &desired_targets,
            },
            &mut allostasis,
        )
        .map_err(|error| format!("provider-specific temporal adaptive cycle: {error:?}"))?;

    require(
        cycle_report.cycle.provider_count == 2 && cycle_report.cycle.observation_count == 7,
        "provider cycle did not preserve two providers and seven observations",
    )?;
    require(
        cycle_report.cycle.sequenced_observation_count == 7
            && cycle_report.provider_evidence.observations.len() == 7,
        "provider cycle did not qualify all seven observation sequences",
    )?;
    require(
        cycle_report.metabolic_eligibility.adaptation_eligible,
        "synthetic CPU/RAM evidence did not satisfy explicit metabolic eligibility",
    )?;
    require(
        cycle_report
            .cycle
            .cgroup_budget
            .temporal_assessment()
            .all_fresh()
            && cycle_report
                .cycle
                .cgroup_budget
                .temporal_assessment()
                .is_sequence_qualified(),
        "cgroup budget freshness or sequence gate did not pass",
    )?;

    // 2. Advance local homeostasis and spatially local adaptation using the
    // existing subsystem APIs; no global target is substituted for regional state.
    let mut homeostasis = homeostasis_system();
    let homeostasis_report = homeostasis
        .step(0.1, &[(1, 0.05)], 0.05)
        .map_err(|error| format!("homeostasis step: {error:?}"))?;
    let mut body = world();
    body.adapt_locally()
        .map_err(|error| format!("local body adaptation: {error:?}"))?;
    body.transport_signals()
        .map_err(|error| format!("signal transport: {error:?}"))?;
    body.validate()
        .map_err(|error| format!("body validation: {error:?}"))?;

    // 3. Persist only acquired adaptive state. Restore into a destination with
    // a changed environment to verify that current environmental state is retained.
    let checkpoint = AdaptiveCheckpoint::capture(&allostasis, &homeostasis, &body)
        .map_err(|error| format!("checkpoint capture: {error:?}"))?;
    let (temporary_root, checkpoint_file) = checkpoint_path()?;
    let persistence_result: Result<(), String> = (|| {
        checkpoint
            .save_atomic(&checkpoint_file)
            .map_err(|error| format!("atomic checkpoint save: {error:?}"))?;
        let loaded = AdaptiveCheckpoint::load(&checkpoint_file)
            .map_err(|error| format!("checkpoint load: {error:?}"))?;

        let mut restored_allostasis = allostasis.clone();
        restored_allostasis.regions[0].target = -0.25;
        let mut restored_homeostasis = homeostasis.clone();
        restored_homeostasis.regions[0].state = 0.2;
        let mut restored_body = body.clone();
        restored_body.regions[0].environment.conditions = [0.9, 0.8];
        restored_body.regions[0].units[0].phenotype = [0.0, 0.0];
        let current_environment = restored_body.regions[0].environment.conditions;

        loaded
            .restore_into(
                &mut restored_allostasis,
                &mut restored_homeostasis,
                &mut restored_body,
            )
            .map_err(|error| format!("checkpoint restore: {error:?}"))?;

        require(
            restored_allostasis == allostasis && restored_homeostasis == homeostasis,
            "checkpoint did not restore the owned allostatic/homeostatic state",
        )?;
        require(
            restored_body.regions[0].units[0].phenotype == body.regions[0].units[0].phenotype,
            "checkpoint did not restore acquired phenotype",
        )?;
        require(
            restored_body.regions[0].environment.conditions == current_environment,
            "checkpoint overwrote current environmental conditions",
        )?;
        Ok(())
    })();
    let file_cleanup = if checkpoint_file.exists() {
        fs::remove_file(&checkpoint_file)
    } else {
        Ok(())
    };
    let directory_cleanup = fs::remove_dir(temporary_root);
    persistence_result?;
    file_cleanup.map_err(|error| format!("remove checkpoint probe file: {error}"))?;
    directory_cleanup.map_err(|error| format!("remove checkpoint probe directory: {error}"))?;

    // 4. Recompose the same synthetic inputs through independent temporal guards
    // and feed the existing pure Shadow evaluator. The "delegated" target below
    // is a fixture declaration solely to test the positive decision path.
    let mut composition_guard = TemporalSequenceGuard::default();
    let composition = SelfModelComposition::from_batches_with_sequence(
        &batches,
        &freshness.domain,
        &mut composition_guard,
    )
    .map_err(|error| format!("Shadow Self-Model composition: {error:?}"))?;

    let freshness_policy = freshness_policy()?;
    let budget_freshness = CgroupBudgetFreshnessPolicy {
        current: freshness_policy,
        hard_limit: freshness_policy,
        soft_pressure_threshold: freshness_policy,
    };
    let mut budget_guard = TemporalSequenceGuard::default();
    let shadow_budget = advisory_cgroup_memory_budget_with_temporal_sequence(
        &composition,
        CGROUP_DEVICE,
        &metabolic_policy(),
        &freshness,
        &budget_freshness,
        &mut budget_guard,
    )
    .map_err(|error| format!("Shadow advisory budget: {error:?}"))?;

    let target = synthetic_target();
    let declaration = WorkloadProfileDeclaration {
        profile: WorkloadProfile::BackgroundPreemptible,
        owner_id: Some("synthetic-operator-owner".to_owned()),
        application_provider_id: APPLICATION_PROVIDER.to_owned(),
        declaration_version: 1,
        target: target.clone(),
    };
    let mut registry = WorkloadProfileRegistry::default();
    registry
        .register(declaration)
        .map_err(|error| format!("register synthetic workload profile: {error:?}"))?;

    let application = ApplicationPerformanceSnapshot {
        provider_id: APPLICATION_PROVIDER.to_owned(),
        workload_owner_id: "synthetic-operator-owner".to_owned(),
        workload_declaration_version: 1,
        target_telemetry_device_id: CGROUP_DEVICE.to_owned(),
        sample_time: sample_time(&freshness_domain, 9_800_000_000, 20),
        sequence: 20,
        window_duration_ns: 1_000_000_000,
        p99_latency_ms: 40.0,
        throughput_per_second: 400.0,
        error_fraction: 0.001,
    };

    let shadow_record = evaluate_shadow(
        &composition,
        &shadow_budget,
        &target,
        &registry,
        &application,
        &freshness,
    )?;
    require(
        shadow_record.status == ShadowDecisionStatus::EligibleForShadowEvaluation,
        &format!(
            "synthetic positive Shadow fixture unexpectedly abstained: {:?}",
            shadow_record.abstention_reason
        ),
    )?;
    require(
        shadow_record.candidate.is_some() && !shadow_record.action_applied,
        "Shadow must produce a candidate without applying an action",
    )?;

    // Unknown workloads must abstain even when the rest of the evidence is valid.
    let unknown_registry = WorkloadProfileRegistry::default();
    let unknown_record = evaluate_shadow(
        &composition,
        &shadow_budget,
        &target,
        &unknown_registry,
        &application,
        &freshness,
    )?;
    require(
        unknown_record.status == ShadowDecisionStatus::Abstained
            && unknown_record.candidate.is_none()
            && !unknown_record.action_applied,
        "an unregistered workload did not fail closed",
    )?;

    println!("adaptive_vertical_cycle=success");
    println!("telemetry_mode=synthetic_deterministic_fixture");
    println!(
        "provider_evidence_observations={}",
        cycle_report.provider_evidence.observations.len()
    );
    println!(
        "cpu_eligibility={:?}",
        cycle_report.metabolic_eligibility.cpu
    );
    println!(
        "ram_eligibility={:?}",
        cycle_report.metabolic_eligibility.memory
    );
    println!(
        "metabolic_adaptation_eligible={}",
        cycle_report.metabolic_eligibility.adaptation_eligible
    );
    println!(
        "effective_adaptation_rate_scale={}",
        cycle_report.effective_adaptation_rate_scale
    );
    println!("providers={}", cycle_report.cycle.provider_count);
    println!("observations={}", cycle_report.cycle.observation_count);
    println!(
        "temporal_all_fresh={}",
        cycle_report
            .cycle
            .cgroup_budget
            .temporal_assessment()
            .all_fresh()
    );
    println!(
        "temporal_sequence_qualified={}",
        cycle_report
            .cycle
            .cgroup_budget
            .temporal_assessment()
            .is_sequence_qualified()
    );
    println!(
        "resource_feedback={:?}",
        cycle_report.cycle.resource_feedback.state()
    );
    println!(
        "allostasis_regions={}",
        cycle_report.cycle.allostasis.regions.len()
    );
    println!("homeostasis_regions={}", homeostasis_report.regions.len());
    println!("body_regions={}", body.regions.len());
    println!(
        "body_worst_region_fitness={:.6}",
        body.worst_region_fitness()
    );
    println!("checkpoint_capture_save_load_restore=success");
    println!("current_environment_preserved=true");
    println!("shadow_positive_status={:?}", shadow_record.status);
    println!(
        "shadow_positive_candidate={}",
        shadow_record.candidate.is_some()
    );
    println!("shadow_unknown_status={:?}", unknown_record.status);
    println!("shadow_unknown_abstained=true");
    println!("synthetic_delegation_is_kernel_proof=false");
    println!("execution_authority=none");
    println!("action_applied={}", shadow_record.action_applied);
    println!("cgroup_writes=0");
    println!("host_resource_enforcement=none");
    println!("temporary_checkpoint_removed=true");

    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("adaptive_vertical_cycle=failed");
        eprintln!("{error}");
        std::process::exit(1);
    }
}
