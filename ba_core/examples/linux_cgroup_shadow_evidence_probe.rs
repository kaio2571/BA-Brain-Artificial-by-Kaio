// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only physical probe for the Linux cgroup-to-Shadow evidence pipeline.
//!
//! It captures cgroup telemetry, composes the SelfModel, derives the advisory
//! budget, and validates BOOTTIME identity and sequence provenance. It does not
//! invoke the decision engine because no workload-owner profile or real
//! application-performance instrumentation is supplied by this probe.

use ba_core::cgroup_memory_budget::{CgroupBudgetFreshnessPolicy, CgroupLimitHeadroom};
use ba_core::hardware_telemetry::BodyTelemetryProvider;
use ba_core::linux_cgroup_shadow::capture_current_process_shadow_evidence;
use ba_core::linux_cgroup_telemetry::LinuxCgroupMemoryTelemetryProvider;
use ba_core::metabolic_model::MetabolicBudgetPolicy;
use ba_core::temporal_regulation::{FreshnessPolicy, TemporalSequenceGuard};

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;

fn main() {
    let provider = LinuxCgroupMemoryTelemetryProvider::default();
    let freshness = FreshnessPolicy {
        max_age_ns: 2_000_000_000,
    };
    let budget_policy = MetabolicBudgetPolicy {
        cpu_reserve_fraction: 0.1,
        max_evolution_cpu_fraction: 0.2,
        memory_reserve_bytes: 128 * MIB,
        max_evolution_memory_bytes: GIB,
        minimum_estimate_confidence: 0.7,
    };
    let freshness_policy = CgroupBudgetFreshnessPolicy {
        current: freshness,
        hard_limit: freshness,
        soft_pressure_threshold: freshness,
    };
    let mut sequence_guard = TemporalSequenceGuard::default();

    let evidence = match capture_current_process_shadow_evidence(
        &provider,
        &budget_policy,
        &freshness_policy,
        &mut sequence_guard,
    ) {
        Ok(evidence) => evidence,
        Err(error) => {
            eprintln!("shadow_evidence_probe=unavailable");
            eprintln!("error={error:?}");
            std::process::exit(2);
        }
    };

    let temporal = evidence.memory_budget.temporal_assessment();
    println!("shadow_evidence_probe=success");
    println!("provider={}", provider.provider_id());
    println!("boot_id={}", evidence.telemetry.target.boot_id);
    println!(
        "time_namespace_id={}",
        evidence.telemetry.target.time_namespace_id
    );
    println!(
        "telemetry_device_id={}",
        evidence.telemetry.target.telemetry_device_id
    );
    println!(
        "diagnostic_path={}",
        evidence.telemetry.target.diagnostic_path
    );
    println!(
        "delegated_non_root={}",
        evidence.telemetry.target.delegated_non_root
    );
    println!(
        "composition_sources={}",
        evidence.composition.sources().len()
    );
    println!(
        "composition_observations={}",
        evidence.composition.observations().count()
    );
    println!("memory_current={:?}", evidence.memory_budget.current());
    println!(
        "memory_hard_limit={:?}",
        evidence.memory_budget.hard_limit()
    );
    println!(
        "memory_soft_pressure_threshold={:?}",
        evidence.memory_budget.soft_pressure_threshold()
    );
    println!("temporal_all_fresh={}", temporal.all_fresh());
    println!(
        "temporal_sequence_qualified={}",
        temporal.is_sequence_qualified()
    );

    let hard_limit_unbounded = matches!(
        evidence.memory_budget.hard_limit(),
        CgroupLimitHeadroom::Unbounded
    );
    let soft_threshold_unbounded = matches!(
        evidence.memory_budget.soft_pressure_threshold(),
        CgroupLimitHeadroom::Unbounded
    );
    println!("hard_limit_unbounded={hard_limit_unbounded}");
    println!("soft_threshold_unbounded={soft_threshold_unbounded}");
    println!("workload_profile_registered=false");
    println!("application_performance_supplied=false");
    println!("shadow_engine_invoked=false");
    println!("execution_authority=none");
    println!("host_writes=0");
}
