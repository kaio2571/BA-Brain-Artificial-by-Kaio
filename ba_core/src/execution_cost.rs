// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Versioned, provenance-preserving execution-cost evidence for Brain Artificial (BA).
//!
//! This module stores measured workload profiles separately from live hardware telemetry.
//! It performs exact-profile lookup and descriptive aggregation only: it does not predict
//! unmeasured workloads, rank devices, schedule work, or control hardware.

use std::collections::BTreeSet;

pub const EXECUTION_COST_SCHEMA_VERSION: u16 = 2;
const UJ_PER_JOULE: f64 = 1_000_000.0;
const NS_PER_SECOND: f64 = 1_000_000_000.0;

/// Stable identity of a measured BA Core workload path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorkloadKind {
    WorldTransportSignals,
    SignalEcologyStep,
    HomeostasisStep,
    AllostasisSubthreshold,
    AllostasisAdaptiveCycle,
}

impl WorkloadKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WorldTransportSignals => "world.transport_signals",
            Self::SignalEcologyStep => "signal_ecology.step",
            Self::HomeostasisStep => "homeostasis.step",
            Self::AllostasisSubthreshold => "allostasis.step/subthreshold",
            Self::AllostasisAdaptiveCycle => "allostasis.step/adaptive-cycle",
        }
    }

    const fn expected_topology(self) -> TopologyKind {
        match self {
            Self::WorldTransportSignals | Self::SignalEcologyStep => TopologyKind::SparseLine,
            Self::HomeostasisStep
            | Self::AllostasisSubthreshold
            | Self::AllostasisAdaptiveCycle => TopologyKind::IndependentRegions,
        }
    }
}

/// Shape of the spatial fixture used by a workload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TopologyKind {
    SparseLine,
    IndependentRegions,
}

/// Host fingerprint captured for a benchmark series.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HostFingerprint {
    pub cpu_model: String,
    pub rapl_provider: String,
    pub rapl_package_domain_name: String,
    pub rapl_nested_core_domain_name: String,
    pub rapl_package_max_energy_range_uj: u64,
    pub rapl_nested_core_max_energy_range_uj: u64,
    pub rapl_nested_core_is_inside_package: bool,
    pub physical_cores: u16,
    pub logical_threads: u16,
    pub detected_ram_bytes: u64,
    pub ram_layout_captured: bool,
    pub operating_system: String,
    pub kernel: String,
    pub architecture: String,
    pub rustc_version: String,
    pub cargo_version: String,
    pub target_triple: String,
    pub cpu_scaling_driver: String,
    pub cpu_driver_mode: String,
    pub governor: String,
    pub energy_performance_preference: String,
}

impl HostFingerprint {
    pub fn validate(&self) -> Result<(), CostProfileError> {
        for (name, value) in [
            ("cpu_model", self.cpu_model.as_str()),
            ("rapl_provider", self.rapl_provider.as_str()),
            (
                "rapl_package_domain_name",
                self.rapl_package_domain_name.as_str(),
            ),
            (
                "rapl_nested_core_domain_name",
                self.rapl_nested_core_domain_name.as_str(),
            ),
            ("operating_system", self.operating_system.as_str()),
            ("kernel", self.kernel.as_str()),
            ("architecture", self.architecture.as_str()),
            ("rustc_version", self.rustc_version.as_str()),
            ("cargo_version", self.cargo_version.as_str()),
            ("target_triple", self.target_triple.as_str()),
            ("cpu_scaling_driver", self.cpu_scaling_driver.as_str()),
            ("cpu_driver_mode", self.cpu_driver_mode.as_str()),
            ("governor", self.governor.as_str()),
            (
                "energy_performance_preference",
                self.energy_performance_preference.as_str(),
            ),
        ] {
            if value.trim().is_empty() {
                return Err(CostProfileError::InvalidValue(name));
            }
        }
        if self.physical_cores == 0
            || self.logical_threads == 0
            || self.physical_cores > self.logical_threads
            || self.detected_ram_bytes == 0
        {
            return Err(CostProfileError::InvalidValue("host_capacity"));
        }
        if self.rapl_package_max_energy_range_uj == 0
            || self.rapl_nested_core_max_energy_range_uj == 0
            || self.rapl_package_max_energy_range_uj != self.rapl_nested_core_max_energy_range_uj
            || !self.rapl_nested_core_is_inside_package
        {
            return Err(CostProfileError::InvalidValue("rapl_domain_fingerprint"));
        }
        Ok(())
    }
}

/// Exact workload identity. Stateful loops retain and evolve their fixture between steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorkloadSpec {
    pub kind: WorkloadKind,
    pub topology: TopologyKind,
    pub region_count: usize,
    pub edge_count: usize,
    pub iterations: usize,
    pub stateful_iterations: bool,
    pub resets_fixture_each_iteration: bool,
}

impl WorkloadSpec {
    pub fn validate(&self) -> Result<(), CostProfileError> {
        if self.region_count == 0 || self.iterations == 0 {
            return Err(CostProfileError::InvalidValue("workload_size"));
        }
        let expected_topology = self.kind.expected_topology();
        if self.topology != expected_topology {
            return Err(CostProfileError::InvalidWorkloadTopology {
                kind: self.kind,
                expected: expected_topology,
                actual: self.topology,
            });
        }
        let expected_edges = match self.topology {
            TopologyKind::SparseLine => self.region_count.saturating_sub(1),
            TopologyKind::IndependentRegions => 0,
        };
        if self.edge_count != expected_edges {
            return Err(CostProfileError::InvalidTopology {
                expected_edges,
                actual_edges: self.edge_count,
            });
        }
        if self.stateful_iterations && self.resets_fixture_each_iteration {
            return Err(CostProfileError::InvalidValue(
                "stateful_fixture_cannot_reset_each_iteration",
            ));
        }
        Ok(())
    }
}

/// One RAPL counter bracket. Energy values are wrap-corrected counter deltas in microjoules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaplInterval {
    pub elapsed_ns: u64,
    pub package_energy_uj: u64,
    pub nested_core_energy_uj: u64,
}

impl RaplInterval {
    fn validate(
        &self,
        pair_index: u8,
        interval: &'static str,
        max_energy_range_uj: u64,
    ) -> Result<(), CostProfileError> {
        if self.elapsed_ns == 0 || self.package_energy_uj == 0 || self.nested_core_energy_uj == 0 {
            return Err(CostProfileError::InvalidValue("rapl_interval"));
        }

        for (domain, delta_uj) in [
            ("package", self.package_energy_uj),
            ("nested_core", self.nested_core_energy_uj),
        ] {
            if delta_uj >= max_energy_range_uj {
                return Err(CostProfileError::RaplDeltaOutOfRange {
                    pair_index,
                    interval,
                    domain,
                    delta_uj,
                    max_energy_range_uj,
                });
            }
        }

        if self.nested_core_energy_uj > self.package_energy_uj {
            return Err(CostProfileError::NestedCoreExceedsPackage {
                pair_index,
                interval,
                nested_core_energy_uj: self.nested_core_energy_uj,
                package_energy_uj: self.package_energy_uj,
            });
        }

        Ok(())
    }

    fn elapsed_seconds(self) -> f64 {
        self.elapsed_ns as f64 / NS_PER_SECOND
    }

    fn package_joules(self) -> f64 {
        self.package_energy_uj as f64 / UJ_PER_JOULE
    }

    fn nested_core_joules(self) -> f64 {
        self.nested_core_energy_uj as f64 / UJ_PER_JOULE
    }
}

/// Matched idle/active pair. The idle power is applied only to its own active duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairedRaplSample {
    pub pair_index: u8,
    pub idle: RaplInterval,
    pub active: RaplInterval,
}

impl PairedRaplSample {
    pub fn incremental_package_energy_j(self) -> f64 {
        let idle_power_w = self.idle.package_joules() / self.idle.elapsed_seconds();
        self.active.package_joules() - idle_power_w * self.active.elapsed_seconds()
    }

    pub fn incremental_nested_core_energy_j(self) -> f64 {
        let idle_power_w = self.idle.nested_core_joules() / self.idle.elapsed_seconds();
        self.active.nested_core_joules() - idle_power_w * self.active.elapsed_seconds()
    }

    pub fn incremental_package_power_w(self) -> f64 {
        self.incremental_package_energy_j() / self.active.elapsed_seconds()
    }

    pub fn incremental_nested_core_power_w(self) -> f64 {
        self.incremental_nested_core_energy_j() / self.active.elapsed_seconds()
    }
}

/// Baseline treatment applied to each active RAPL bracket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaselineMethod {
    PairedIdleAveragePowerSubtraction,
}

/// Independent summary for one RAPL energy domain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DomainCostSummary {
    pub mean_incremental_energy_j: f64,
    pub sample_standard_deviation_j: f64,
    pub coefficient_of_variation_percent: f64,
    pub minimum_incremental_energy_j: f64,
    pub maximum_incremental_energy_j: f64,
    pub mean_incremental_power_w: f64,
    pub mean_incremental_energy_mj_per_step: f64,
    pub mean_raw_active_energy_j: f64,
    pub mean_idle_power_w: f64,
}

/// Package and nested-core estimates are deliberately kept separate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CostEstimateSummary {
    pub sample_count: usize,
    pub package: DomainCostSummary,
    pub nested_core: DomainCostSummary,
}

/// Complete provenance and raw evidence for one exact workload profile.
#[derive(Clone, Debug, PartialEq)]
pub struct ExecutionCostProfile {
    pub schema_version: u16,
    pub workload: WorkloadSpec,
    pub host: HostFingerprint,
    /// Full Git commit that supplied the measured benchmark source.
    pub source_revision: String,
    pub benchmark_example: String,
    pub build_profile: String,
    pub recorded_on: String,
    pub package_rapl_domain: String,
    pub nested_core_rapl_domain: String,
    pub nested_core_is_inside_package: bool,
    pub rapl_max_energy_range_uj: u64,
    pub baseline_method: BaselineMethod,
    pub samples: Vec<PairedRaplSample>,
}

impl ExecutionCostProfile {
    pub fn validate(&self) -> Result<(), CostProfileError> {
        if self.schema_version != EXECUTION_COST_SCHEMA_VERSION {
            return Err(CostProfileError::UnsupportedSchema(self.schema_version));
        }
        self.workload.validate()?;
        self.host.validate()?;
        if self.source_revision.len() != 40
            || !self
                .source_revision
                .chars()
                .all(|value| value.is_ascii_hexdigit())
        {
            return Err(CostProfileError::InvalidValue("source_revision"));
        }
        for (name, value) in [
            ("benchmark_example", self.benchmark_example.as_str()),
            ("build_profile", self.build_profile.as_str()),
            ("recorded_on", self.recorded_on.as_str()),
            ("package_rapl_domain", self.package_rapl_domain.as_str()),
            (
                "nested_core_rapl_domain",
                self.nested_core_rapl_domain.as_str(),
            ),
        ] {
            if value.trim().is_empty() {
                return Err(CostProfileError::InvalidValue(name));
            }
        }
        if self.rapl_max_energy_range_uj == 0
            || !self.nested_core_is_inside_package
            || self.rapl_max_energy_range_uj != self.host.rapl_package_max_energy_range_uj
            || self.rapl_max_energy_range_uj != self.host.rapl_nested_core_max_energy_range_uj
        {
            return Err(CostProfileError::InvalidValue("rapl_domain_contract"));
        }
        if self.samples.len() < 3 {
            return Err(CostProfileError::InsufficientSamples);
        }

        let mut pair_ids = BTreeSet::new();
        for sample in &self.samples {
            if sample.pair_index == 0 || !pair_ids.insert(sample.pair_index) {
                return Err(CostProfileError::DuplicateOrInvalidPair(sample.pair_index));
            }
            sample
                .idle
                .validate(sample.pair_index, "idle", self.rapl_max_energy_range_uj)?;
            sample
                .active
                .validate(sample.pair_index, "active", self.rapl_max_energy_range_uj)?;
            if sample.incremental_package_energy_j() <= 0.0
                || sample.incremental_nested_core_energy_j() <= 0.0
            {
                return Err(CostProfileError::NonPositiveIncrementalEnergy(
                    sample.pair_index,
                ));
            }
        }
        Ok(())
    }

    pub fn summarize(&self) -> Result<CostEstimateSummary, CostProfileError> {
        self.validate()?;
        Ok(CostEstimateSummary {
            sample_count: self.samples.len(),
            package: summarize_domain(
                &self.samples,
                self.workload.iterations,
                EnergyDomain::Package,
            ),
            nested_core: summarize_domain(
                &self.samples,
                self.workload.iterations,
                EnergyDomain::NestedCore,
            ),
        })
    }
}

#[derive(Clone, Copy)]
enum EnergyDomain {
    Package,
    NestedCore,
}

fn summarize_domain(
    samples: &[PairedRaplSample],
    iterations: usize,
    domain: EnergyDomain,
) -> DomainCostSummary {
    let incremental: Vec<f64> = samples
        .iter()
        .map(|sample| match domain {
            EnergyDomain::Package => sample.incremental_package_energy_j(),
            EnergyDomain::NestedCore => sample.incremental_nested_core_energy_j(),
        })
        .collect();
    let powers: Vec<f64> = samples
        .iter()
        .map(|sample| match domain {
            EnergyDomain::Package => sample.incremental_package_power_w(),
            EnergyDomain::NestedCore => sample.incremental_nested_core_power_w(),
        })
        .collect();
    let raw_active: Vec<f64> = samples
        .iter()
        .map(|sample| match domain {
            EnergyDomain::Package => sample.active.package_joules(),
            EnergyDomain::NestedCore => sample.active.nested_core_joules(),
        })
        .collect();
    let idle_powers: Vec<f64> = samples
        .iter()
        .map(|sample| match domain {
            EnergyDomain::Package => sample.idle.package_joules() / sample.idle.elapsed_seconds(),
            EnergyDomain::NestedCore => {
                sample.idle.nested_core_joules() / sample.idle.elapsed_seconds()
            }
        })
        .collect();

    let count = incremental.len();
    let mean = incremental.iter().sum::<f64>() / count as f64;
    let variance = incremental
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / (count - 1) as f64;
    let standard_deviation = variance.sqrt();
    let minimum = incremental.iter().copied().fold(f64::INFINITY, f64::min);
    let maximum = incremental
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);

    DomainCostSummary {
        mean_incremental_energy_j: mean,
        sample_standard_deviation_j: standard_deviation,
        coefficient_of_variation_percent: standard_deviation / mean * 100.0,
        minimum_incremental_energy_j: minimum,
        maximum_incremental_energy_j: maximum,
        mean_incremental_power_w: powers.iter().sum::<f64>() / count as f64,
        mean_incremental_energy_mj_per_step: mean / iterations as f64 * 1_000.0,
        mean_raw_active_energy_j: raw_active.iter().sum::<f64>() / count as f64,
        mean_idle_power_w: idle_powers.iter().sum::<f64>() / count as f64,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CostProfileError {
    InvalidValue(&'static str),
    InvalidTopology {
        expected_edges: usize,
        actual_edges: usize,
    },
    InvalidWorkloadTopology {
        kind: WorkloadKind,
        expected: TopologyKind,
        actual: TopologyKind,
    },
    UnsupportedSchema(u16),
    InsufficientSamples,
    DuplicateOrInvalidPair(u8),
    NonPositiveIncrementalEnergy(u8),
    RaplDeltaOutOfRange {
        pair_index: u8,
        interval: &'static str,
        domain: &'static str,
        delta_uj: u64,
        max_energy_range_uj: u64,
    },
    NestedCoreExceedsPackage {
        pair_index: u8,
        interval: &'static str,
        nested_core_energy_uj: u64,
        package_energy_uj: u64,
    },
    DuplicateProfile,
}

/// Read-only collection of measured profiles. Lookup is exact; no interpolation occurs.
#[derive(Clone, Debug, PartialEq)]
pub struct CostProfileCatalog {
    profiles: Vec<ExecutionCostProfile>,
}

impl CostProfileCatalog {
    pub fn new(profiles: Vec<ExecutionCostProfile>) -> Result<Self, CostProfileError> {
        let mut identities = BTreeSet::new();
        for profile in &profiles {
            profile.validate()?;
            let identity = (
                profile.host.clone(),
                profile.workload,
                profile.source_revision.clone(),
            );
            if !identities.insert(identity) {
                return Err(CostProfileError::DuplicateProfile);
            }
        }
        Ok(Self { profiles })
    }

    pub fn profiles(&self) -> &[ExecutionCostProfile] {
        &self.profiles
    }

    /// Return only an exact host, workload and source-revision match.
    pub fn find_exact(
        &self,
        host: &HostFingerprint,
        workload: WorkloadSpec,
        source_revision: &str,
    ) -> Option<&ExecutionCostProfile> {
        self.profiles.iter().find(|profile| {
            &profile.host == host
                && profile.workload == workload
                && profile.source_revision == source_revision
        })
    }
}

fn target_host() -> HostFingerprint {
    HostFingerprint {
        cpu_model: "12th Gen Intel Core i5-12400F".to_owned(),
        rapl_provider: "intel-rapl".to_owned(),
        rapl_package_domain_name: "package-0".to_owned(),
        rapl_nested_core_domain_name: "core".to_owned(),
        rapl_package_max_energy_range_uj: 262_143_328_850,
        rapl_nested_core_max_energy_range_uj: 262_143_328_850,
        rapl_nested_core_is_inside_package: true,
        physical_cores: 6,
        logical_threads: 12,
        detected_ram_bytes: 15 * 1024 * 1024 * 1024,
        ram_layout_captured: false,
        operating_system: "Arch Linux".to_owned(),
        kernel: "7.3.4-arch1-2".to_owned(),
        architecture: "x86_64".to_owned(),
        rustc_version: "1.100.0".to_owned(),
        cargo_version: "1.100.0".to_owned(),
        target_triple: "x86_64-unknown-linux-gnu".to_owned(),
        cpu_scaling_driver: "intel_pstate".to_owned(),
        cpu_driver_mode: "active".to_owned(),
        governor: "powersave".to_owned(),
        energy_performance_preference: "balance_performance".to_owned(),
    }
}

fn rapl_interval(
    elapsed_ns: u64,
    package_energy_uj: u64,
    nested_core_energy_uj: u64,
) -> RaplInterval {
    RaplInterval {
        elapsed_ns,
        package_energy_uj,
        nested_core_energy_uj,
    }
}

fn paired_samples(rows: &[(u64, u64, u64, u64, u64, u64)]) -> Vec<PairedRaplSample> {
    rows.iter()
        .enumerate()
        .map(
            |(index, &(idle_ns, idle_pkg, idle_core, active_ns, active_pkg, active_core))| {
                PairedRaplSample {
                    pair_index: index as u8 + 1,
                    idle: rapl_interval(idle_ns, idle_pkg, idle_core),
                    active: rapl_interval(active_ns, active_pkg, active_core),
                }
            },
        )
        .collect()
}

fn profile(
    kind: WorkloadKind,
    topology: TopologyKind,
    edge_count: usize,
    rows: &[(u64, u64, u64, u64, u64, u64)],
) -> ExecutionCostProfile {
    ExecutionCostProfile {
        schema_version: EXECUTION_COST_SCHEMA_VERSION,
        workload: WorkloadSpec {
            kind,
            topology,
            region_count: 4_096,
            edge_count,
            iterations: 4_000,
            stateful_iterations: true,
            resets_fixture_each_iteration: false,
        },
        host: target_host(),
        source_revision: "1c5d0a7e341182674413c0e55e5273fb4ef04f95".to_owned(),
        benchmark_example: "ba_core/examples/energy_benchmark.rs".to_owned(),
        build_profile: "release".to_owned(),
        recorded_on: "2026-11-21".to_owned(),
        package_rapl_domain: "intel-rapl:0/package-0".to_owned(),
        nested_core_rapl_domain: "intel-rapl:0:0/core".to_owned(),
        nested_core_is_inside_package: true,
        rapl_max_energy_range_uj: 262_143_328_850,
        baseline_method: BaselineMethod::PairedIdleAveragePowerSubtraction,
        samples: paired_samples(rows),
    }
}

/// The five-profile first measurement matrix from the target i5-12400F host.
///
/// All raw pair deltas are retained. Package and nested-core domains are stored
/// independently. These estimates are reference evidence, not scheduler constants.
pub fn target_host_reference_matrix() -> Result<CostProfileCatalog, CostProfileError> {
    let world_transport = [
        (
            5_481_303_502,
            24_072_143,
            16_403_035,
            5_070_795_879,
            73_675_165,
            66_677_197,
        ),
        (
            5_466_414_561,
            20_876_290,
            13_236_782,
            5_151_343_203,
            80_288_186,
            73_115_535,
        ),
        (
            5_485_957_474,
            17_393_022,
            9_758_459,
            4_916_664_907,
            70_624_758,
            63_831_624,
        ),
        (
            5_485_318_175,
            13_459_011,
            5_845_016,
            4_914_655_686,
            69_515_935,
            62_752_097,
        ),
        (
            5_484_804_654,
            13_434_231,
            5_848_190,
            4_889_926_223,
            70_095_524,
            63_352_743,
        ),
    ];
    let signal_ecology = [
        (
            4_692_554_849,
            16_154_805,
            9_638_403,
            4_587_272_308,
            67_155_101,
            60_826_688,
        ),
        (
            4_685_159_473,
            17_177_629,
            10_655_490,
            4_584_294_832,
            75_899_830,
            69_481_146,
        ),
        (
            4_687_552_894,
            19_124_646,
            12_574_065,
            4_622_022_190,
            73_703_302,
            67_277_843,
        ),
        (
            4_689_692_283,
            14_830_285,
            8_324_136,
            4_610_061_658,
            71_833_557,
            65_404_191,
        ),
        (
            4_686_818_724,
            24_891_415,
            18_303_542,
            4_604_960_563,
            79_430_766,
            72_876_461,
        ),
    ];
    let homeostasis = [
        (
            3_995_859_517,
            13_899_012,
            8_356_790,
            3_943_086_477,
            59_914_885,
            54_474_653,
        ),
        (
            3_985_555_624,
            14_261_804,
            8_726_235,
            3_937_458_904,
            61_352_138,
            55_881_876,
        ),
        (
            3_986_142_881,
            18_646_376,
            13_039_517,
            3_938_537_363,
            64_046_283,
            58_558_871,
        ),
        (
            3_986_194_007,
            17_206_743,
            11_625_276,
            3_942_082_996,
            62_884_178,
            57_403_479,
        ),
        (
            3_988_005_324,
            15_519_858,
            9_957_555,
            3_948_791_133,
            61_545_741,
            56_073_953,
        ),
    ];
    let allostasis_subthreshold = [
        (
            3_422_868_051,
            14_074_732,
            9_295_936,
            3_309_884_049,
            57_624_914,
            52_959_154,
        ),
        (
            3_432_879_975,
            15_852_010,
            11_036_227,
            3_341_944_815,
            59_922_637,
            55_164_714,
        ),
        (
            3_435_679_686,
            11_773_529,
            7_012_555,
            3_335_018_309,
            54_700_421,
            50_055_719,
        ),
        (
            3_432_415_527,
            12_133_941,
            7_361_553,
            3_311_132_997,
            51_464_834,
            46_899_721,
        ),
        (
            3_428_894_178,
            11_504_793,
            6_741_132,
            3_318_758_237,
            52_201_648,
            47_627_563,
        ),
    ];
    let allostasis_adaptive_cycle = [
        (
            3_504_922_720,
            13_989_527,
            9_118_690,
            3_385_787_138,
            51_918_934,
            47_252_015,
        ),
        (
            3_486_529_783,
            10_152_196,
            5_305_650,
            3_361_016_979,
            52_812_365,
            48_162_840,
        ),
        (
            3_480_268_114,
            11_781_464,
            6_943_402,
            3_453_488_014,
            55_105_999,
            50_283_441,
        ),
        (
            3_486_238_685,
            14_577_904,
            9_719_946,
            3_393_191_171,
            58_099_888,
            53_302_903,
        ),
        (
            3_486_820_687,
            19_797_801,
            14_841_576,
            3_527_408_322,
            60_059_478,
            55_079_937,
        ),
        (
            3_487_819_905,
            12_416_655,
            7_575_481,
            3_463_966_741,
            57_017_676,
            52_193_714,
        ),
        (
            3_468_572_254,
            33_795_385,
            28_756_762,
            3_480_607_342,
            74_434_380,
            69_254_095,
        ),
    ];

    CostProfileCatalog::new(vec![
        profile(
            WorkloadKind::WorldTransportSignals,
            TopologyKind::SparseLine,
            4_095,
            &world_transport,
        ),
        profile(
            WorkloadKind::SignalEcologyStep,
            TopologyKind::SparseLine,
            4_095,
            &signal_ecology,
        ),
        profile(
            WorkloadKind::HomeostasisStep,
            TopologyKind::IndependentRegions,
            0,
            &homeostasis,
        ),
        profile(
            WorkloadKind::AllostasisSubthreshold,
            TopologyKind::IndependentRegions,
            0,
            &allostasis_subthreshold,
        ),
        profile(
            WorkloadKind::AllostasisAdaptiveCycle,
            TopologyKind::IndependentRegions,
            0,
            &allostasis_adaptive_cycle,
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_interval(elapsed_ns: u64, package_uj: u64, core_uj: u64) -> RaplInterval {
        rapl_interval(elapsed_ns, package_uj, core_uj)
    }

    fn test_profile() -> ExecutionCostProfile {
        let rows = [
            (
                2_000_000_000,
                2_000_000,
                1_000_000,
                3_000_000_000,
                5_000_000,
                2_000_000,
            ),
            (
                2_000_000_000,
                2_000_000,
                1_000_000,
                3_000_000_000,
                5_100_000,
                2_100_000,
            ),
            (
                2_000_000_000,
                2_000_000,
                1_000_000,
                3_000_000_000,
                4_900_000,
                1_900_000,
            ),
        ];
        profile(
            WorkloadKind::HomeostasisStep,
            TopologyKind::IndependentRegions,
            0,
            &rows,
        )
    }

    #[test]
    fn paired_baseline_subtraction_uses_the_matching_idle_duration() {
        let sample = PairedRaplSample {
            pair_index: 1,
            idle: test_interval(2_000_000_000, 2_000_000, 1_000_000),
            active: test_interval(3_000_000_000, 5_000_000, 2_000_000),
        };
        assert!((sample.incremental_package_energy_j() - 2.0).abs() < 1e-12);
        assert!((sample.incremental_nested_core_energy_j() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn catalog_contains_five_valid_profiles_and_twenty_seven_pairs() {
        let catalog = target_host_reference_matrix().unwrap();
        assert_eq!(catalog.profiles().len(), 5);
        assert_eq!(
            catalog
                .profiles()
                .iter()
                .map(|profile| profile.samples.len())
                .sum::<usize>(),
            27
        );
        for profile in catalog.profiles() {
            assert!(profile.validate().is_ok());
            assert!(profile.summarize().is_ok());
        }
    }

    #[test]
    fn reference_matrix_aggregates_match_the_audit_report() {
        let catalog = target_host_reference_matrix().unwrap();
        let expected = [
            (WorkloadKind::WorldTransportSignals, 56.526628, 6.164),
            (WorkloadKind::SignalEcologyStep, 55.505991, 5.237),
            (WorkloadKind::HomeostasisStep, 46.226162, 1.355),
            (WorkloadKind::AllostasisSubthreshold, 42.520636, 4.764),
            (WorkloadKind::AllostasisAdaptiveCycle, 41.999389, 5.576),
        ];

        for (kind, expected_energy, expected_cv) in expected {
            let profile = catalog
                .profiles()
                .iter()
                .find(|profile| profile.workload.kind == kind)
                .unwrap();
            let summary = profile.summarize().unwrap();
            assert!(
                (summary.package.mean_incremental_energy_j - expected_energy).abs() < 0.00001,
                "mean energy mismatch for {}",
                kind.as_str()
            );
            assert!(
                (summary.package.coefficient_of_variation_percent - expected_cv).abs() < 0.001,
                "CV mismatch for {}",
                kind.as_str()
            );
        }
    }

    #[test]
    fn nested_core_energy_is_reported_separately_from_package() {
        let profile = test_profile();
        let summary = profile.summarize().unwrap();
        assert!(summary.package.mean_incremental_energy_j > 0.0);
        assert!(summary.nested_core.mean_incremental_energy_j > 0.0);
        assert_ne!(
            summary.package.mean_incremental_energy_j,
            summary.nested_core.mean_incremental_energy_j
        );
    }

    #[test]
    fn rapl_energy_deltas_must_be_below_counter_range() {
        let base = test_profile();

        let mut package_delta = base.clone();
        let limit = package_delta.rapl_max_energy_range_uj;
        package_delta.samples[0].idle.package_energy_uj = limit;
        assert_eq!(
            package_delta.validate(),
            Err(CostProfileError::RaplDeltaOutOfRange {
                pair_index: 1,
                interval: "idle",
                domain: "package",
                delta_uj: limit,
                max_energy_range_uj: limit,
            })
        );

        let mut core_delta = base;
        let limit = core_delta.rapl_max_energy_range_uj;
        core_delta.samples[0].active.nested_core_energy_uj = limit;
        assert_eq!(
            core_delta.validate(),
            Err(CostProfileError::RaplDeltaOutOfRange {
                pair_index: 1,
                interval: "active",
                domain: "nested_core",
                delta_uj: limit,
                max_energy_range_uj: limit,
            })
        );
    }

    #[test]
    fn nested_core_delta_must_not_exceed_package_in_either_interval() {
        let mut idle = test_profile();
        idle.samples[0].idle.nested_core_energy_uj = idle.samples[0].idle.package_energy_uj + 1;
        assert_eq!(
            idle.validate(),
            Err(CostProfileError::NestedCoreExceedsPackage {
                pair_index: 1,
                interval: "idle",
                nested_core_energy_uj: 2_000_001,
                package_energy_uj: 2_000_000,
            })
        );

        let mut active = test_profile();
        active.samples[0].active.nested_core_energy_uj =
            active.samples[0].active.package_energy_uj + 1;
        assert_eq!(
            active.validate(),
            Err(CostProfileError::NestedCoreExceedsPackage {
                pair_index: 1,
                interval: "active",
                nested_core_energy_uj: 5_000_001,
                package_energy_uj: 5_000_000,
            })
        );
    }

    #[test]
    fn lookup_requires_exact_host_workload_size_and_source_revision() {
        let catalog = target_host_reference_matrix().unwrap();
        let exact_profile = &catalog.profiles()[0];
        assert!(catalog
            .find_exact(
                &exact_profile.host,
                exact_profile.workload,
                &exact_profile.source_revision
            )
            .is_some());

        let mut other_workload = exact_profile.workload;
        other_workload.region_count = 2_048;
        other_workload.edge_count = 2_047;
        assert!(catalog
            .find_exact(
                &exact_profile.host,
                other_workload,
                &exact_profile.source_revision
            )
            .is_none());
        assert!(catalog
            .find_exact(
                &exact_profile.host,
                exact_profile.workload,
                "0000000000000000000000000000000000000000"
            )
            .is_none());

        let mut different_rapl_domain = exact_profile.host.clone();
        different_rapl_domain.rapl_package_max_energy_range_uj -= 1;
        assert!(catalog
            .find_exact(
                &different_rapl_domain,
                exact_profile.workload,
                &exact_profile.source_revision
            )
            .is_none());
    }

    #[test]
    fn duplicate_pair_indices_are_rejected() {
        let mut profile = test_profile();
        profile.samples[1].pair_index = profile.samples[0].pair_index;
        assert_eq!(
            profile.validate(),
            Err(CostProfileError::DuplicateOrInvalidPair(1))
        );
    }

    #[test]
    fn a_profile_with_an_invalid_source_revision_is_rejected() {
        let mut profile = test_profile();
        profile.source_revision = "not-a-git-sha".to_owned();
        assert_eq!(
            profile.validate(),
            Err(CostProfileError::InvalidValue("source_revision"))
        );
    }

    #[test]
    fn workload_kind_must_match_its_topology() {
        let mut profile = test_profile();
        profile.workload.kind = WorkloadKind::WorldTransportSignals;

        assert_eq!(
            profile.validate(),
            Err(CostProfileError::InvalidWorkloadTopology {
                kind: WorkloadKind::WorldTransportSignals,
                expected: TopologyKind::SparseLine,
                actual: TopologyKind::IndependentRegions,
            })
        );
    }

    #[test]
    fn host_fingerprint_requires_rapl_domain_identity_and_range() {
        let mut profile = test_profile();
        profile.host.rapl_package_domain_name.clear();
        assert_eq!(
            profile.validate(),
            Err(CostProfileError::InvalidValue("rapl_package_domain_name"))
        );

        let mut profile = test_profile();
        profile.host.rapl_nested_core_max_energy_range_uj -= 1;
        assert_eq!(
            profile.validate(),
            Err(CostProfileError::InvalidValue("rapl_domain_fingerprint"))
        );

        let mut profile = test_profile();
        profile.host.rapl_nested_core_is_inside_package = false;
        assert_eq!(
            profile.validate(),
            Err(CostProfileError::InvalidValue("rapl_domain_fingerprint"))
        );
    }

    #[test]
    fn profile_counter_range_must_match_host_rapl_fingerprint() {
        let mut profile = test_profile();
        profile.rapl_max_energy_range_uj -= 1;
        assert_eq!(
            profile.validate(),
            Err(CostProfileError::InvalidValue("rapl_domain_contract"))
        );
    }

    #[test]
    fn topology_must_match_the_declared_edge_count() {
        let mut profile = test_profile();
        profile.workload.kind = WorkloadKind::WorldTransportSignals;
        profile.workload.topology = TopologyKind::SparseLine;
        profile.workload.edge_count = 2;
        assert_eq!(
            profile.validate(),
            Err(CostProfileError::InvalidTopology {
                expected_edges: 4_095,
                actual_edges: 2
            })
        );
    }
}
