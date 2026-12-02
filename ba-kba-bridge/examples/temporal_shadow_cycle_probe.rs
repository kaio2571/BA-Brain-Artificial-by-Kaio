// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only Linux probe that records a BA Core temporal cycle in the K.BA Shadow Journal.
//!
//! Run from the repository root with an explicit policy:
//! cargo run --manifest-path ba-kba-bridge/Cargo.toml --release --example temporal_shadow_cycle_probe -- \
//!   <freshness-ms> <cpu-reserve> <max-evolution-cpu> <ram-reserve-bytes> \
//!   <max-evolution-ram-bytes> <minimum-confidence> <minimum-cpu-headroom> \
//!   <minimum-ram-headroom-bytes> <cgroup-hard-threshold-bytes> \
//!   <cgroup-soft-threshold-bytes> <pressure-scale-bps> \
//!   <enter-pressure-samples> <enter-scarcity-samples> <exit-pressure-samples> \
//!   <exit-scarcity-samples> <max-hysteresis-gap-ms> <max-step-ms> \
//!   <cpu-sample-interval-ms> <private-journal-directory>
//!
//! The probe reads procfs and the current process's visible cgroup-v2 memory files.
//! It does not write cgroups, scheduler policy, firmware, hardware or host settings.
//! Only the K.BA append-only Shadow Journal is written, under the explicitly supplied
//! directory. A missing final directory is created as 0700; an existing one must
//! already be a real 0700 directory. Its parent must already exist.
//! All resource/freshness/hysteresis limits are caller-supplied; there are no
//! machine-independent policy defaults. The allostatic region is an in-memory
//! diagnostic fixture, not a host actuator or an instruction to change the OS.

#[cfg(target_os = "linux")]
fn main() -> Result<(), String> {
    use ba_core::allostasis::{AllostasisSystem, AllostaticRegion};
    use ba_core::allostatic_resource_feedback::AllostaticResourceFeedbackPolicy;
    use ba_core::body_survey::BodySurvey;
    use ba_core::cgroup_memory_budget::CgroupBudgetFreshnessPolicy;
    use ba_core::hardware_telemetry::{BodyTelemetryProvider, MetricKind};
    use ba_core::linux_clock::{boottime_reference, LinuxActiveClock};
    use ba_core::linux_proc_telemetry::LinuxProcTelemetryProvider;
    use ba_core::linux_process_memory_telemetry::LinuxProcessMemoryTelemetryProvider;
    use ba_core::metabolic_model::MetabolicBudgetPolicy;
    use ba_core::temporal_adaptive_cycle::{
        CpuBudgetRequirement, MemoryBudgetRequirement, TemporalAdaptiveCycle,
        TemporalAdaptiveCyclePolicy, TemporalAdaptiveCycleProviderInput,
        TemporalAdaptiveCycleProviderPolicy, TemporalMetabolicEligibilityPolicy,
    };
    use ba_core::temporal_evidence::{
        ProviderClockReference, ProviderMetricFreshnessPolicy, TemporalEvidenceConfiguration,
    };
    use ba_core::temporal_regulation::{
        FreshnessPolicy, TemporalHysteresisPolicy, TemporalStepPolicy,
    };
    use ba_kba_resource_bridge::record_shadow_adaptive_cycle;
    use kba_cognitive_runtime::{
        DecisionJournal, ExecutionLedger, Guardian, GuardianPolicy, ResourceVector,
    };
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::str::FromStr;
    use std::thread;
    use std::time::Duration;

    const PROC_PROVIDER: &str = "linux-procfs-v1";
    const CGROUP_PROVIDER: &str = "linux-process-cgroup-memory-v1";
    const RAM_DEVICE: &str = "memory:ram";
    const CGROUP_DEVICE: &str = "cgroup:self";

    fn ensure_private_journal_directory(path: &Path) -> Result<(), String> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    let mut builder = fs::DirBuilder::new();
                    builder.mode(0o700);
                    builder.create(path).map_err(|error| {
                        format!(
                            "cannot create private journal directory {}: {error}",
                            path.display()
                        )
                    })?;
                }
                #[cfg(not(unix))]
                fs::create_dir(path).map_err(|error| {
                    format!(
                        "cannot create journal directory {}: {error}",
                        path.display()
                    )
                })?;
                fs::symlink_metadata(path).map_err(|error| error.to_string())?
            }
            Err(error) => return Err(format!("cannot inspect journal directory: {error}")),
        };
        if !metadata.file_type().is_dir() || metadata.file_type().is_symlink() {
            return Err("journal directory must be a real directory, not a symlink".to_owned());
        }
        #[cfg(unix)]
        {
            let mode = metadata.permissions().mode() & 0o777;
            if mode != 0o700 {
                return Err(format!(
                    "existing journal directory must already be mode 0700 (found {mode:04o}); refusing automatic permission changes"
                ));
            }
        }
        Ok(())
    }

    fn usage() {
        println!(
            "usage: temporal_shadow_cycle_probe \\\n             <freshness-ms> <cpu-reserve> <max-evolution-cpu> <ram-reserve-bytes> \\\n             <max-evolution-ram-bytes> <minimum-confidence> <minimum-cpu-headroom> \\\n             <minimum-ram-headroom-bytes> <cgroup-hard-threshold-bytes> \\\n             <cgroup-soft-threshold-bytes> <pressure-scale-bps> \\\n             <enter-pressure-samples> <enter-scarcity-samples> <exit-pressure-samples> \\\n             <exit-scarcity-samples> <max-hysteresis-gap-ms> <max-step-ms> \\\n             <cpu-sample-interval-ms> <private-journal-directory>"
        );
        println!(
            "All policy values are required. No resource limits or freshness windows are inferred."
        );
        println!("The cpu-sample-interval-ms argument only separates procfs counter samples for this probe; it is not a runtime cadence recommendation.");
    }

    fn parse<T: FromStr>(value: &str, name: &str) -> Result<T, String> {
        value
            .parse::<T>()
            .map_err(|_| format!("invalid argument {name}: {value}"))
    }

    fn milliseconds_to_ns(value: u64, name: &str) -> Result<u64, String> {
        if value == 0 {
            return Err(format!("{name} must be greater than zero"));
        }
        value
            .checked_mul(1_000_000)
            .ok_or_else(|| format!("{name} overflows nanoseconds"))
    }

    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.as_slice() == ["--help"] {
        usage();
        return Ok(());
    }
    if args.len() != 19 {
        usage();
        return Err(format!(
            "expected 18 explicit policy arguments plus a journal directory, received {}",
            args.len()
        ));
    }

    let freshness_ms: u64 = parse(&args[0], "freshness-ms")?;
    let metabolic = MetabolicBudgetPolicy {
        cpu_reserve_fraction: parse(&args[1], "cpu-reserve")?,
        max_evolution_cpu_fraction: parse(&args[2], "max-evolution-cpu")?,
        memory_reserve_bytes: parse(&args[3], "ram-reserve-bytes")?,
        max_evolution_memory_bytes: parse(&args[4], "max-evolution-ram-bytes")?,
        minimum_estimate_confidence: parse(&args[5], "minimum-confidence")?,
    };
    metabolic
        .validate()
        .map_err(|error| format!("invalid metabolic policy: {error:?}"))?;

    let minimum_cpu_headroom: f64 = parse(&args[6], "minimum-cpu-headroom")?;
    let minimum_ram_headroom_bytes: u64 = parse(&args[7], "minimum-ram-headroom-bytes")?;
    let hard_scarcity_threshold_bytes: u64 = parse(&args[8], "cgroup-hard-threshold-bytes")?;
    let soft_pressure_threshold_bytes: u64 = parse(&args[9], "cgroup-soft-threshold-bytes")?;
    let pressure_rate_scale_basis_points: u16 = parse(&args[10], "pressure-scale-bps")?;
    let hysteresis = TemporalHysteresisPolicy {
        enter_pressure_samples: parse(&args[11], "enter-pressure-samples")?,
        enter_scarcity_samples: parse(&args[12], "enter-scarcity-samples")?,
        exit_pressure_samples: parse(&args[13], "exit-pressure-samples")?,
        exit_scarcity_samples: parse(&args[14], "exit-scarcity-samples")?,
        max_gap_ns: milliseconds_to_ns(
            parse(&args[15], "max-hysteresis-gap-ms")?,
            "max-hysteresis-gap-ms",
        )?,
    };
    hysteresis
        .validate()
        .map_err(|error| format!("invalid hysteresis policy: {error:?}"))?;
    let max_step_ns = milliseconds_to_ns(parse(&args[16], "max-step-ms")?, "max-step-ms")?;
    let cpu_sample_interval_ms: u64 = parse(&args[17], "cpu-sample-interval-ms")?;
    let journal_directory = std::path::PathBuf::from(&args[18]);
    if cpu_sample_interval_ms == 0 {
        return Err("cpu-sample-interval-ms must be greater than zero".to_owned());
    }

    let freshness = FreshnessPolicy::from_millis(freshness_ms)
        .map_err(|error| format!("invalid freshness policy: {error:?}"))?;
    let cgroup_freshness = CgroupBudgetFreshnessPolicy {
        current: freshness,
        hard_limit: freshness,
        soft_pressure_threshold: freshness,
    };
    let feedback = AllostaticResourceFeedbackPolicy {
        hard_scarcity_threshold_bytes,
        soft_pressure_threshold_bytes,
        pressure_rate_scale_basis_points,
    };
    feedback
        .validate()
        .map_err(|error| format!("invalid cgroup feedback policy: {error:?}"))?;

    let provider_policy = TemporalAdaptiveCycleProviderPolicy {
        cycle: TemporalAdaptiveCyclePolicy {
            metabolic,
            freshness: cgroup_freshness,
            feedback,
            hysteresis,
            step: TemporalStepPolicy { max_step_ns },
        },
        metabolic_eligibility: TemporalMetabolicEligibilityPolicy {
            cpu: CpuBudgetRequirement::Required {
                minimum_fraction: minimum_cpu_headroom,
            },
            memory: MemoryBudgetRequirement::Required {
                device_id: Some(RAM_DEVICE.to_owned()),
                minimum_bytes: minimum_ram_headroom_bytes,
            },
        },
    };

    println!("=== BA provider-specific temporal cycle — read-only probe ===");
    println!("policy_freshness_ms={freshness_ms}");
    println!("policy_cpu_minimum_fraction={minimum_cpu_headroom}");
    println!("policy_ram_minimum_bytes={minimum_ram_headroom_bytes}");
    println!("policy_cgroup_hard_threshold_bytes={hard_scarcity_threshold_bytes}");
    println!("policy_cgroup_soft_threshold_bytes={soft_pressure_threshold_bytes}");
    println!("policy_pressure_scale_basis_points={pressure_rate_scale_basis_points}");
    println!("No host, cgroup, scheduler, firmware or hardware settings will be written.");
    println!("shadow_journal_directory={}", journal_directory.display());
    println!();

    let proc_provider = LinuxProcTelemetryProvider::default();
    let cgroup_provider = LinuxProcessMemoryTelemetryProvider::default();

    // procfs CPU utilization is a rate and requires two counter snapshots.
    let warmup = proc_provider.snapshot();
    match warmup {
        Ok(_) => println!("procfs_cpu_counter_warmup=available"),
        Err(error) => println!("procfs_cpu_counter_warmup=unavailable:{error:?}"),
    }
    thread::sleep(Duration::from_millis(cpu_sample_interval_ms));

    let providers: [&dyn BodyTelemetryProvider; 2] = [&proc_provider, &cgroup_provider];

    // The active clock establishes the initial MONOTONIC baseline before the survey.
    let active_clock =
        LinuxActiveClock::new().map_err(|error| format!("MONOTONIC clock: {error:?}"))?;
    let active_initial = active_clock.reference();
    let mut cycle = TemporalAdaptiveCycle::new(&active_initial)
        .map_err(|error| format!("adaptive cycle initialization: {error:?}"))?;

    // BodySurvey and both Linux providers are synchronous, query-only operations.
    let snapshot = BodySurvey::collect(&providers);
    println!("=== BodySurvey provider reports ===");
    for report in &snapshot.providers {
        println!(
            "provider={} status={:?} metrics={} error={:?}",
            report.provider_id, report.status, report.metrics_reported, report.error
        );
    }
    println!("provider_batches={}", snapshot.batches.len());
    if snapshot.batches.is_empty() {
        return Err("no telemetry provider returned a valid batch; cycle was not run".to_owned());
    }

    // Every current Linux provider observation uses the same process/boot/time-namespace
    // qualified BOOTTIME epoch. The configuration remains keyed independently by provider.
    let freshness_reference =
        boottime_reference().map_err(|error| format!("BOOTTIME reference: {error:?}"))?;
    let evidence_configuration = TemporalEvidenceConfiguration::new(
        [
            ProviderClockReference {
                provider_id: PROC_PROVIDER.to_owned(),
                reference: freshness_reference.clone(),
            },
            ProviderClockReference {
                provider_id: CGROUP_PROVIDER.to_owned(),
                reference: freshness_reference.clone(),
            },
        ],
        [
            ProviderMetricFreshnessPolicy {
                provider_id: PROC_PROVIDER.to_owned(),
                metric: MetricKind::CpuUtilization,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: PROC_PROVIDER.to_owned(),
                metric: MetricKind::MemoryUsed,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: PROC_PROVIDER.to_owned(),
                metric: MetricKind::MemoryCapacity,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: CGROUP_PROVIDER.to_owned(),
                metric: MetricKind::CgroupMemoryCurrent,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: CGROUP_PROVIDER.to_owned(),
                metric: MetricKind::CgroupMemoryLimit,
                policy: freshness,
            },
            ProviderMetricFreshnessPolicy {
                provider_id: CGROUP_PROVIDER.to_owned(),
                metric: MetricKind::CgroupMemoryHigh,
                policy: freshness,
            },
        ],
    )
    .map_err(|error| format!("provider temporal configuration: {error:?}"))?;

    // Ensure a positive active-time interval while keeping the telemetry sample fresh.
    thread::sleep(Duration::from_millis(1));
    let active_reference = active_clock.reference();

    let mut allostasis = AllostasisSystem {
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
    };
    let desired_targets = [(1, 1.0)];

    println!();
    println!("=== Executing one provider-specific adaptive cycle ===");
    let report = cycle
        .step_with_provider_evidence(
            TemporalAdaptiveCycleProviderInput {
                snapshot: &snapshot,
                evidence_configuration: &evidence_configuration,
                freshness_reference: &freshness_reference,
                active_reference: &active_reference,
                cgroup_device_id: CGROUP_DEVICE,
                policy: &provider_policy,
                desired_targets: &desired_targets,
            },
            &mut allostasis,
        )
        .map_err(|error| format!("provider-specific adaptive cycle: {error:?}"))?;

    println!("=== Provider evidence ===");
    for item in &report.provider_evidence.observations {
        println!(
            "provider={} metric={:?} scope={:?} device={:?} status={:?} value={:?} unit={:?} temporal={:?} sequence={:?}",
            item.observation.provider_id,
            item.observation.metric,
            item.observation.scope,
            item.observation.device_id,
            item.observation.status,
            item.observation.value,
            item.observation.unit,
            item.temporal_assessment,
            item.sequence_assessment
        );
    }

    println!();
    println!("=== Qualified Self-Model budget ===");
    println!(
        "cpu_headroom_fraction={:?}",
        report.metabolic_budget.budget.cpu_fraction_of_system
    );
    println!(
        "ram_headroom_bytes={:?}",
        report.metabolic_budget.budget.memory_bytes
    );
    println!("cpu_eligibility={:?}", report.metabolic_eligibility.cpu);
    println!("ram_eligibility={:?}", report.metabolic_eligibility.memory);
    println!(
        "metabolic_adaptation_eligible={}",
        report.metabolic_eligibility.adaptation_eligible
    );

    println!();
    println!("=== Independent cgroup gate and effective decision ===");
    println!("cgroup_current={:?}", report.cycle.cgroup_budget.current());
    println!(
        "cgroup_hard_limit={:?}",
        report.cycle.cgroup_budget.hard_limit()
    );
    println!(
        "cgroup_soft_threshold={:?}",
        report.cycle.cgroup_budget.soft_pressure_threshold()
    );
    println!("cgroup_state={:?}", report.cgroup_resource_feedback.state());
    println!(
        "cgroup_scale={}",
        report.cgroup_resource_feedback.adaptation_rate_scale()
    );
    println!(
        "effective_state={:?}",
        report.cycle.resource_feedback.state()
    );
    println!("effective_scale={}", report.effective_adaptation_rate_scale);

    println!();
    println!("=== In-memory Allostasis result ===");
    if let Some(temporal) = report.cycle.allostasis.temporal.as_ref() {
        println!("active_clock_domain={}", temporal.clock_domain.encoded());
        println!("active_dt_ns={}", temporal.dt_ns);
        println!("resource_state={:?}", temporal.resource_state);
        println!(
            "applied_adaptation_rate_scale={}",
            temporal.adaptation_rate_scale
        );
    }
    for region in &report.cycle.allostasis.regions {
        println!(
            "region={} target_before={} target_after={} target_change={} adaptation_active={} reserve_remaining={}",
            region.region_id,
            region.target_before,
            region.target_after,
            region.target_change,
            region.adaptation_active,
            region.adaptation_reserve_remaining
        );
    }

    // Persist only the shadow decision/assessment. This path never creates an
    // Execution Ledger intent, acquires a lease, or invokes a component executor.
    ensure_private_journal_directory(&journal_directory)?;
    let ledger_path = journal_directory.join("temporal-shadow.sqlite3");
    let mut ledger = ExecutionLedger::open(&ledger_path)
        .map_err(|error| format!("open Shadow Journal: {error}"))?;
    let guardian = Guardian::new(GuardianPolicy::conservative(
        ResourceVector::default(),
        10_000,
    ))
    .map_err(|error| format!("construct Shadow Guardian: {error:?}"))?;
    let journal = DecisionJournal;
    let wall_time_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| format!("wall clock unavailable: {error}"))?
        .as_millis();
    let cycle_id = format!(
        "shadow-cycle-{wall_time_ms}-{}",
        report.provider_evidence.collected_at.monotonic_ticks
    );
    let shadow = record_shadow_adaptive_cycle(
        &guardian,
        &mut ledger,
        &journal,
        &cycle_id,
        CGROUP_DEVICE,
        &report,
    )
    .map_err(|error| format!("record Shadow cycle: {error}"))?;
    ledger
        .verify_integrity()
        .map_err(|error| format!("verify Shadow Journal integrity: {error}"))?;

    println!();
    println!("=== K.BA Shadow Journal receipt ===");
    println!("shadow_cycle_id={}", shadow.cycle_id);
    println!(
        "shadow_candidate_accepted={}",
        shadow.accepted_for_shadow_comparison
    );
    println!("shadow_rejection_reason={}", shadow.reason);
    println!("shadow_cgroup_device_id={}", shadow.cgroup_device_id);
    println!(
        "shadow_journal_first_sequence={}",
        shadow.journal_first_sequence
    );
    println!(
        "shadow_journal_last_sequence={}",
        shadow.journal_last_sequence
    );
    println!("shadow_journal_integrity=verified");
    println!("shadow_adaptation_applied=false");
    println!("execution_ledger_intent_created=false");
    println!("component_executor_invoked=false");

    println!();
    println!("cycle_provider_count={}", report.cycle.provider_count);
    println!("cycle_observation_count={}", report.cycle.observation_count);
    println!(
        "cycle_qualified_sequence_count={}",
        report.cycle.sequenced_observation_count
    );
    println!("os_hardware_mutations=none");
    println!("shadow_journal_only=true");
    println!("probe_result=completed");
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("temporal_shadow_cycle_probe requires Linux procfs and cgroup-v2 providers");
}
