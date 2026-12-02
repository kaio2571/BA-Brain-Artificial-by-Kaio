// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic temporal qualification for BA telemetry and adaptive steps.
//!
//! This module is deliberately policy-only: it does not read clocks, sleep, spawn
//! workers, or modify the host. Platform adapters must supply a reference whose
//! domain identity and nanosecond semantics have been established independently.
//! A missing policy or incomparable clock is never interpreted as fresh evidence.

use crate::hardware_telemetry::{MetricObservation, ObservationStatus, SampleTime, TelemetryBatch};
use std::collections::BTreeMap;

/// Whether elapsed ticks include time spent suspended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuspendSemantics {
    IncludesSuspend,
    ExcludesSuspend,
    Unknown,
}

/// A validated identity for one monotonic clock epoch.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClockDomain {
    /// Stable source name, e.g. `linux-clock-boottime`.
    pub source: String,
    /// Epoch identity. Linux adapters should use the kernel boot ID.
    pub epoch: String,
}

impl ClockDomain {
    pub fn validate(&self) -> Result<(), TemporalError> {
        if self.source.trim().is_empty() || self.epoch.trim().is_empty() {
            return Err(TemporalError::InvalidClockDomain);
        }
        Ok(())
    }

    pub fn encoded(&self) -> String {
        format!("{}@{}", self.source, self.epoch)
    }
}

/// Current reading from one monotonic clock, expressed in nanoseconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemporalReference {
    pub domain: ClockDomain,
    pub ticks_ns: u128,
    /// Measured or conservatively declared clock resolution; never a tick scale.
    pub resolution_ns: u64,
    pub suspend_semantics: SuspendSemantics,
}

impl TemporalReference {
    pub fn validate(&self) -> Result<(), TemporalError> {
        self.domain.validate()?;
        if self.resolution_ns == 0 {
            return Err(TemporalError::InvalidResolution);
        }
        Ok(())
    }
}

/// Maximum permitted age for one metric/provider stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FreshnessPolicy {
    pub max_age_ns: u64,
}

impl FreshnessPolicy {
    pub fn from_millis(max_age_ms: u64) -> Result<Self, TemporalError> {
        if max_age_ms == 0 {
            return Err(TemporalError::InvalidFreshnessPolicy);
        }
        let max_age_ns = max_age_ms
            .checked_mul(1_000_000)
            .ok_or(TemporalError::ArithmeticOverflow)?;
        Ok(Self { max_age_ns })
    }

    pub fn validate(&self) -> Result<(), TemporalError> {
        if self.max_age_ns == 0 {
            return Err(TemporalError::InvalidFreshnessPolicy);
        }
        Ok(())
    }
}

/// Result of comparing a telemetry timestamp against a current reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalAssessment {
    Fresh {
        /// Conservative upper bound on sample age, including clock quantization.
        age_ns: u128,
    },
    Stale {
        /// Conservative upper bound on sample age, including clock quantization.
        age_ns: u128,
        max_age_ns: u64,
    },
    Unknown,
    MissingFreshnessPolicy,
    ClockDomainMismatch,
    FutureSample {
        ahead_by_ns: u128,
    },
    InvalidResolution,
    UnknownResolution,
    InsufficientResolution,
    EpochMismatch,
}

impl TemporalAssessment {
    pub fn is_usable(self) -> bool {
        matches!(self, Self::Fresh { .. })
    }
}

/// Errors in temporal contracts, distinct from a negative freshness assessment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalError {
    InvalidClockDomain,
    InvalidSampleTime,
    InvalidResolution,
    InvalidFreshnessPolicy,
    ArithmeticOverflow,
    ClockRegression,
    SequenceRegression,
    SequenceUnavailable,
    ClockDomainMismatch,
    ZeroStep,
    ExcessiveStep,
    InvalidHysteresisPolicy,
    InsufficientResolution,
    SuspendSemanticsUnknown,
    SuspendIncludedInControlClock,
    SuspendExcludedFromFreshnessClock,
}

/// Qualify a typed observation using its explicit provider freshness limit.
///
/// Unavailable/faulted observations and observations without timestamps are
/// never promoted to usable evidence. A provider-declared Stale status remains
/// stale even if the timestamp falls inside the consumer's configured window.
pub fn assess_observation<T>(
    observation: &MetricObservation<T>,
    reference: &TemporalReference,
) -> TemporalAssessment {
    let policy = match observation.freshness_limit_ms {
        Some(max_age_ms) => match FreshnessPolicy::from_millis(max_age_ms) {
            Ok(policy) => Some(policy),
            Err(_) => return TemporalAssessment::MissingFreshnessPolicy,
        },
        None => None,
    };
    assess_observation_with_policy(observation, reference, policy)
}

/// Qualify an observation with a caller-owned policy.
///
/// This is the preferred path when policy is centrally configured by metric
/// and provider rather than embedded in the provider's observation.
pub fn assess_observation_with_policy<T>(
    observation: &MetricObservation<T>,
    reference: &TemporalReference,
    policy: Option<FreshnessPolicy>,
) -> TemporalAssessment {
    if !matches!(
        observation.status,
        ObservationStatus::Measured
            | ObservationStatus::Estimated
            | ObservationStatus::Stale
            | ObservationStatus::Unbounded
    ) {
        return TemporalAssessment::Unknown;
    }
    let Some(sample) = observation.sampled_at.as_ref() else {
        return TemporalAssessment::Unknown;
    };
    let assessment = assess_sample(sample, reference, policy);
    if observation.status == ObservationStatus::Stale {
        return match (assessment, policy) {
            (TemporalAssessment::Fresh { age_ns }, Some(policy)) => TemporalAssessment::Stale {
                age_ns,
                max_age_ns: policy.max_age_ns,
            },
            (other, _) => other,
        };
    }
    assessment
}

/// Qualify one sample. The caller must only use this when `monotonic_ticks`
/// is contractually nanoseconds and the domain embeds the same epoch identity
/// as `reference.domain`.
pub fn assess_sample(
    sample: &SampleTime,
    reference: &TemporalReference,
    policy: Option<FreshnessPolicy>,
) -> TemporalAssessment {
    if reference.validate().is_err() || sample.validate().is_err() {
        return TemporalAssessment::InvalidResolution;
    }
    let Some(policy) = policy else {
        return TemporalAssessment::MissingFreshnessPolicy;
    };
    if policy.validate().is_err() {
        return TemporalAssessment::MissingFreshnessPolicy;
    }

    let encoded_domain = reference.domain.encoded();
    if sample.clock_domain != encoded_domain {
        // A source match with a different epoch is more informative than a
        // generic domain mismatch and is especially important for replay defense.
        if sample
            .clock_domain
            .starts_with(&format!("{}@", reference.domain.source))
        {
            return TemporalAssessment::EpochMismatch;
        }
        return TemporalAssessment::ClockDomainMismatch;
    }
    if sample.resolution_ns == Some(0) {
        return TemporalAssessment::InvalidResolution;
    }
    let Some(sample_resolution_ns) = sample.resolution_ns else {
        return TemporalAssessment::UnknownResolution;
    };
    if u128::from(policy.max_age_ns) < u128::from(sample_resolution_ns.max(reference.resolution_ns))
    {
        return TemporalAssessment::InsufficientResolution;
    }
    if sample.monotonic_ticks > reference.ticks_ns {
        return TemporalAssessment::FutureSample {
            ahead_by_ns: sample.monotonic_ticks - reference.ticks_ns,
        };
    }

    let measured_age_ns = reference.ticks_ns - sample.monotonic_ticks;
    // A timestamp is quantized to its declared resolution. Add one conservative
    // resolution margin before deciding whether the sample can still be fresh.
    // This keeps a near-boundary sample from being accepted on nominal age alone.
    let quantization_margin_ns = u128::from(sample_resolution_ns.max(reference.resolution_ns));
    let conservative_age_upper_bound_ns = measured_age_ns.saturating_add(quantization_margin_ns);
    if conservative_age_upper_bound_ns > u128::from(policy.max_age_ns) {
        TemporalAssessment::Stale {
            age_ns: conservative_age_upper_bound_ns,
            max_age_ns: policy.max_age_ns,
        }
    } else {
        TemporalAssessment::Fresh {
            age_ns: conservative_age_upper_bound_ns,
        }
    }
}

/// Monotonic sequence guard, scoped by a caller-defined stream key.
///
/// Use distinct keys for independent provider/metric/device streams. Older
/// timestamps are rejected. Equal timestamps are allowed because a coarse clock
/// can quantize multiple valid samples to the same tick; use
/// `observe_with_sequence` when the provider supplies a replay-resistant counter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TemporalSequenceGuard {
    last_ticks_ns: BTreeMap<String, u128>,
    last_sequence: BTreeMap<String, u64>,
}

impl TemporalSequenceGuard {
    pub fn observe(
        &mut self,
        stream_key: &str,
        domain: &ClockDomain,
        ticks_ns: u128,
    ) -> Result<(), TemporalError> {
        domain.validate()?;
        if stream_key.trim().is_empty() {
            return Err(TemporalError::InvalidClockDomain);
        }
        let key = format!("{}|{}", domain.encoded(), stream_key);
        if let Some(previous) = self.last_ticks_ns.get(&key) {
            // Equal values are possible when the source clock is coarser than
            // the sampling cadence; timestamps alone cannot prove replay.
            if ticks_ns < *previous {
                return Err(TemporalError::ClockRegression);
            }
        }
        self.last_ticks_ns.insert(key, ticks_ns);
        Ok(())
    }

    /// Observe a sample carrying its provider-owned sequence counter.
    pub fn observe_sample(
        &mut self,
        stream_key: &str,
        domain: &ClockDomain,
        sample: &SampleTime,
    ) -> Result<(), TemporalError> {
        sample
            .validate()
            .map_err(|_| TemporalError::InvalidSampleTime)?;
        domain.validate()?;
        if sample.clock_domain != domain.encoded() {
            return Err(TemporalError::ClockDomainMismatch);
        }
        let sequence = sample.sequence.ok_or(TemporalError::SequenceUnavailable)?;
        self.observe_with_sequence(stream_key, domain, sample.monotonic_ticks, sequence)
    }

    /// Validate every timestamped observation in one provider batch.
    ///
    /// Each metric/device/scope tuple is tracked as an independent stream. The
    /// batch is applied transactionally: a missing sequence, replay, or clock
    /// regression leaves this guard unchanged. Untimestamped observations are
    /// deliberately skipped and remain unusable to freshness-qualified consumers.
    pub fn observe_batch(
        &mut self,
        batch: &TelemetryBatch,
        domain: &ClockDomain,
    ) -> Result<usize, TemporalError> {
        batch
            .validate()
            .map_err(|_| TemporalError::InvalidSampleTime)?;
        domain.validate()?;

        let mut candidate = self.clone();
        let mut observed = 0usize;
        for observation in &batch.observations {
            let Some(sample) = observation.sampled_at.as_ref() else {
                continue;
            };
            let stream_key = format!(
                "{}|{:?}|{:?}|{}",
                observation.provider_id,
                observation.metric,
                observation.scope,
                observation.device_id.as_deref().unwrap_or("")
            );
            candidate.observe_sample(&stream_key, domain, sample)?;
            observed = observed
                .checked_add(1)
                .ok_or(TemporalError::ArithmeticOverflow)?;
        }
        *self = candidate;
        Ok(observed)
    }

    /// Apply multiple provider batches atomically, preserving independent streams.
    pub fn observe_batches(
        &mut self,
        batches: &[TelemetryBatch],
        domain: &ClockDomain,
    ) -> Result<usize, TemporalError> {
        let mut candidate = self.clone();
        let mut observed = 0usize;
        for batch in batches {
            observed = observed
                .checked_add(candidate.observe_batch(batch, domain)?)
                .ok_or(TemporalError::ArithmeticOverflow)?;
        }
        *self = candidate;
        Ok(observed)
    }

    /// Add a provider-owned sequence number to distinguish repeated samples
    /// inside one clock-resolution bucket from actual replay.
    pub fn observe_with_sequence(
        &mut self,
        stream_key: &str,
        domain: &ClockDomain,
        ticks_ns: u128,
        sequence: u64,
    ) -> Result<(), TemporalError> {
        domain.validate()?;
        if stream_key.trim().is_empty() {
            return Err(TemporalError::InvalidClockDomain);
        }
        let key = format!("{}|{}", domain.encoded(), stream_key);
        if let Some(previous_ticks) = self.last_ticks_ns.get(&key) {
            if ticks_ns < *previous_ticks {
                return Err(TemporalError::ClockRegression);
            }
        }
        if let Some(previous_sequence) = self.last_sequence.get(&key) {
            if sequence <= *previous_sequence {
                return Err(TemporalError::SequenceRegression);
            }
        }
        self.last_ticks_ns.insert(key.clone(), ticks_ns);
        self.last_sequence.insert(key, sequence);
        Ok(())
    }
}

/// A bounded active-time step derived from a monotonic reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemporalStepPolicy {
    pub max_step_ns: u64,
}

impl TemporalStepPolicy {
    pub fn validate(&self) -> Result<(), TemporalError> {
        if self.max_step_ns == 0 {
            return Err(TemporalError::ExcessiveStep);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TemporalStepClock {
    domain: Option<ClockDomain>,
    last_ticks_ns: Option<u128>,
}

impl TemporalStepClock {
    pub fn last_ticks_ns(&self) -> Option<u128> {
        self.last_ticks_ns
    }

    /// Establish a baseline without advancing the controller.
    pub fn reset(&mut self, reference: &TemporalReference) -> Result<(), TemporalError> {
        reference.validate()?;
        self.domain = Some(reference.domain.clone());
        self.last_ticks_ns = Some(reference.ticks_ns);
        Ok(())
    }

    /// Return a bounded `dt` in seconds. No catch-up is performed after a gap.
    pub fn advance(
        &mut self,
        reference: &TemporalReference,
        policy: TemporalStepPolicy,
    ) -> Result<f64, TemporalError> {
        reference.validate()?;
        policy.validate()?;
        if u128::from(policy.max_step_ns) < u128::from(reference.resolution_ns) {
            return Err(TemporalError::InsufficientResolution);
        }
        if reference.suspend_semantics == SuspendSemantics::Unknown {
            return Err(TemporalError::SuspendSemanticsUnknown);
        }
        if reference.suspend_semantics == SuspendSemantics::IncludesSuspend {
            return Err(TemporalError::SuspendIncludedInControlClock);
        }
        if self.domain.as_ref() != Some(&reference.domain) {
            return Err(TemporalError::InvalidClockDomain);
        }
        let previous = self
            .last_ticks_ns
            .ok_or(TemporalError::InvalidClockDomain)?;
        if reference.ticks_ns < previous {
            return Err(TemporalError::ClockRegression);
        }
        if reference.ticks_ns == previous {
            return Err(TemporalError::ZeroStep);
        }
        let delta = reference.ticks_ns - previous;
        if delta < u128::from(reference.resolution_ns) {
            return Err(TemporalError::InsufficientResolution);
        }
        if delta > u128::from(policy.max_step_ns) {
            // Do not update the baseline: caller must explicitly reset/recover.
            return Err(TemporalError::ExcessiveStep);
        }
        self.last_ticks_ns = Some(reference.ticks_ns);
        Ok(delta as f64 / 1_000_000_000.0)
    }
}

/// Discrete resource-pressure signal consumed by temporal hysteresis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TemporalSignal {
    Normal,
    Pressure,
    Scarcity,
    #[default]
    Unknown,
}

/// Persistence and recovery thresholds for the resource-pressure regulator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemporalHysteresisPolicy {
    pub enter_pressure_samples: u32,
    pub enter_scarcity_samples: u32,
    pub exit_pressure_samples: u32,
    pub exit_scarcity_samples: u32,
    pub max_gap_ns: u64,
}

impl TemporalHysteresisPolicy {
    pub fn validate(&self) -> Result<(), TemporalError> {
        if self.enter_pressure_samples == 0
            || self.enter_scarcity_samples == 0
            || self.exit_pressure_samples == 0
            || self.exit_scarcity_samples == 0
            || self.max_gap_ns == 0
        {
            return Err(TemporalError::InvalidHysteresisPolicy);
        }
        Ok(())
    }
}

/// Stateful hysteresis with bounded persistence and gradual scarcity recovery.
///
/// The regulator does not infer missing samples or catch up after long gaps.
/// Equal clock ticks do not count as a new persistence sample.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TemporalPressureRegulator {
    domain: Option<ClockDomain>,
    last_ticks_ns: Option<u128>,
    stable: TemporalSignal,
    pending: Option<TemporalSignal>,
    pending_count: u32,
}

impl TemporalPressureRegulator {
    pub fn reset(&mut self) {
        self.domain = None;
        self.last_ticks_ns = None;
        self.stable = TemporalSignal::Unknown;
        self.pending = None;
        self.pending_count = 0;
    }

    pub fn state(&self) -> TemporalSignal {
        self.stable
    }

    pub fn observe(
        &mut self,
        signal: TemporalSignal,
        reference: &TemporalReference,
        policy: TemporalHysteresisPolicy,
    ) -> Result<TemporalSignal, TemporalError> {
        reference.validate()?;
        policy.validate()?;
        if reference.suspend_semantics == SuspendSemantics::Unknown {
            return Err(TemporalError::SuspendSemanticsUnknown);
        }
        if reference.suspend_semantics == SuspendSemantics::IncludesSuspend {
            return Err(TemporalError::SuspendIncludedInControlClock);
        }

        if let Some(domain) = self.domain.as_ref() {
            if domain != &reference.domain {
                return Err(TemporalError::ClockDomainMismatch);
            }
        } else {
            self.domain = Some(reference.domain.clone());
        }

        if let Some(previous) = self.last_ticks_ns {
            if reference.ticks_ns < previous {
                return Err(TemporalError::ClockRegression);
            }
            if reference.ticks_ns == previous {
                return Err(TemporalError::ZeroStep);
            }
            if reference.ticks_ns - previous > u128::from(policy.max_gap_ns) {
                self.last_ticks_ns = Some(reference.ticks_ns);
                self.pending = None;
                self.pending_count = 0;
                return Ok(TemporalSignal::Unknown);
            }
        }
        self.last_ticks_ns = Some(reference.ticks_ns);

        if signal == TemporalSignal::Unknown {
            self.pending = None;
            self.pending_count = 0;
            return Ok(TemporalSignal::Unknown);
        }

        if signal == self.stable {
            self.pending = None;
            self.pending_count = 0;
            return Ok(self.stable);
        }

        if self.pending == Some(signal) {
            self.pending_count = self.pending_count.saturating_add(1);
        } else {
            self.pending = Some(signal);
            self.pending_count = 1;
        }

        let threshold = match (self.stable, signal) {
            (TemporalSignal::Unknown, TemporalSignal::Normal) => 1,
            (TemporalSignal::Unknown | TemporalSignal::Normal, TemporalSignal::Pressure) => {
                policy.enter_pressure_samples
            }
            (
                TemporalSignal::Unknown | TemporalSignal::Normal | TemporalSignal::Pressure,
                TemporalSignal::Scarcity,
            ) => policy.enter_scarcity_samples,
            (TemporalSignal::Pressure, TemporalSignal::Normal) => policy.exit_pressure_samples,
            (TemporalSignal::Scarcity, TemporalSignal::Pressure | TemporalSignal::Normal) => {
                policy.exit_scarcity_samples
            }
            (_, TemporalSignal::Unknown) => 1,
            (stable, candidate) if stable == candidate => 1,
            _ => 1,
        };

        if self.pending_count >= threshold {
            self.stable = match (self.stable, signal) {
                (TemporalSignal::Scarcity, TemporalSignal::Pressure | TemporalSignal::Normal) => {
                    TemporalSignal::Pressure
                }
                (_, candidate) => candidate,
            };
            self.pending = None;
            self.pending_count = 0;
        }

        Ok(self.stable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn domain() -> ClockDomain {
        ClockDomain {
            source: "linux-monotonic".to_owned(),
            epoch: "boot-abc".to_owned(),
        }
    }

    fn reference(ticks_ns: u128) -> TemporalReference {
        TemporalReference {
            domain: domain(),
            ticks_ns,
            resolution_ns: 1_000,
            suspend_semantics: SuspendSemantics::ExcludesSuspend,
        }
    }

    fn sample(ticks_ns: u128) -> SampleTime {
        SampleTime {
            clock_domain: domain().encoded(),
            monotonic_ticks: ticks_ns,
            resolution_ns: Some(1_000),
            sequence: None,
        }
    }

    fn policy() -> FreshnessPolicy {
        FreshnessPolicy { max_age_ns: 10_000 }
    }

    #[test]
    fn fresh_and_stale_samples_are_distinguished() {
        assert_eq!(
            assess_sample(&sample(95_000), &reference(100_000), Some(policy())),
            TemporalAssessment::Fresh { age_ns: 6_000 }
        );
        assert_eq!(
            assess_sample(&sample(80_000), &reference(100_000), Some(policy())),
            TemporalAssessment::Stale {
                age_ns: 21_000,
                max_age_ns: 10_000
            }
        );
    }

    #[test]
    fn freshness_adds_resolution_margin_at_the_acceptance_boundary() {
        // Nominal age 9 us + 1 us clock granularity reaches the 10 us policy
        // exactly and remains acceptable.
        assert_eq!(
            assess_sample(&sample(91_000), &reference(100_000), Some(policy())),
            TemporalAssessment::Fresh { age_ns: 10_000 }
        );

        // One additional nanosecond crosses the policy boundary after the
        // quantization margin and must fail closed as stale.
        assert_eq!(
            assess_sample(&sample(90_999), &reference(100_000), Some(policy())),
            TemporalAssessment::Stale {
                age_ns: 10_001,
                max_age_ns: 10_000
            }
        );

        // Equal reported ticks are not interpreted as zero-age evidence.
        assert_eq!(
            assess_sample(&sample(100_000), &reference(100_000), Some(policy())),
            TemporalAssessment::Fresh { age_ns: 1_000 }
        );
    }

    #[test]
    fn observation_assessment_requires_explicit_freshness_and_valid_status() {
        let mut observation = MetricObservation {
            metric: crate::hardware_telemetry::MetricKind::CgroupMemoryCurrent,
            value: Some(10_u64),
            unit: crate::hardware_telemetry::MetricUnit::Bytes,
            status: ObservationStatus::Measured,
            provider_id: "test-provider".to_owned(),
            device_id: Some("cgroup:test".to_owned()),
            scope: crate::hardware_telemetry::MetricScope::Cgroup,
            sampled_at: Some(sample(100_000)),
            confidence: None,
            freshness_limit_ms: Some(1),
            estimation_method: None,
        };
        assert_eq!(
            assess_observation(&observation, &reference(100_000)),
            TemporalAssessment::Fresh { age_ns: 1_000 }
        );
        observation.freshness_limit_ms = None;
        assert_eq!(
            assess_observation(&observation, &reference(100_000)),
            TemporalAssessment::MissingFreshnessPolicy
        );
        observation.status = ObservationStatus::PermissionDenied;
        assert_eq!(
            assess_observation(&observation, &reference(100_000)),
            TemporalAssessment::Unknown
        );
    }

    #[test]
    fn sample_sequence_distinguishes_same_tick_observations_from_replay() {
        let mut guard = TemporalSequenceGuard::default();
        let mut first = sample(100_000);
        first.sequence = Some(10);
        let mut second = sample(100_000);
        second.sequence = Some(11);
        assert!(guard
            .observe_sample("provider:metric", &domain(), &first)
            .is_ok());
        assert!(guard
            .observe_sample("provider:metric", &domain(), &second)
            .is_ok());
        assert_eq!(
            guard.observe_sample("provider:metric", &domain(), &second),
            Err(TemporalError::SequenceRegression)
        );

        let mut missing = sample(100_000);
        missing.sequence = None;
        assert_eq!(
            guard.observe_sample("provider:other", &domain(), &missing),
            Err(TemporalError::SequenceUnavailable)
        );

        let mut mismatched = sample(100_000);
        mismatched.sequence = Some(12);
        mismatched.clock_domain = "other-clock@other-epoch".to_owned();
        assert_eq!(
            guard.observe_sample("provider:mismatched", &domain(), &mismatched),
            Err(TemporalError::ClockDomainMismatch)
        );
    }

    #[test]
    fn freshness_policy_cannot_claim_precision_below_clock_resolution() {
        let mut coarse_sample = sample(100_000);
        coarse_sample.resolution_ns = Some(20_000);
        assert_eq!(
            assess_sample(
                &coarse_sample,
                &reference(100_000),
                Some(FreshnessPolicy { max_age_ns: 10_000 })
            ),
            TemporalAssessment::InsufficientResolution
        );
        coarse_sample.resolution_ns = None;
        assert_eq!(
            assess_sample(&coarse_sample, &reference(100_000), Some(policy())),
            TemporalAssessment::UnknownResolution
        );
    }

    #[test]
    fn missing_policy_fails_closed() {
        assert_eq!(
            assess_sample(&sample(100_000), &reference(100_000), None),
            TemporalAssessment::MissingFreshnessPolicy
        );
    }

    #[test]
    fn future_samples_and_domain_mismatches_are_rejected() {
        assert!(matches!(
            assess_sample(&sample(100_001), &reference(100_000), Some(policy())),
            TemporalAssessment::FutureSample { ahead_by_ns: 1 }
        ));
        let mut foreign = sample(100_000);
        foreign.clock_domain = "another-clock@boot-abc".to_owned();
        assert_eq!(
            assess_sample(&foreign, &reference(100_000), Some(policy())),
            TemporalAssessment::ClockDomainMismatch
        );
    }

    #[test]
    fn epoch_mismatch_rejects_replayed_samples_from_another_boot() {
        let mut old_boot = sample(100_000);
        old_boot.clock_domain = "linux-monotonic@boot-old".to_owned();
        assert_eq!(
            assess_sample(&old_boot, &reference(100_000), Some(policy())),
            TemporalAssessment::EpochMismatch
        );
    }

    #[test]
    fn batch_sequence_guard_qualifies_independent_streams_transactionally() {
        use crate::hardware_telemetry::{
            MetricKind, MetricScope, ObservationStatus, SampleTime, TelemetryBatch,
        };

        let make_observation = |metric, device: Option<&str>, sequence| MetricObservation {
            metric,
            value: Some(1.0),
            unit: metric.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: "provider-a".to_owned(),
            device_id: device.map(str::to_owned),
            scope: MetricScope::Device,
            sampled_at: Some(SampleTime {
                clock_domain: domain().encoded(),
                monotonic_ticks: 10,
                resolution_ns: Some(10),
                sequence: Some(sequence),
            }),
            confidence: None,
            freshness_limit_ms: Some(100),
            estimation_method: None,
        };
        let batch = TelemetryBatch {
            provider_id: "provider-a".to_owned(),
            captured_at: sample(10),
            observations: vec![
                make_observation(MetricKind::DeviceTemperature, Some("device:0"), 1),
                make_observation(MetricKind::DeviceTemperature, Some("device:1"), 2),
            ],
        };

        let mut guard = TemporalSequenceGuard::default();
        assert_eq!(guard.observe_batch(&batch, &domain()), Ok(2));
        assert_eq!(
            guard.observe_batch(&batch, &domain()),
            Err(TemporalError::SequenceRegression)
        );

        let mut next = batch.clone();
        next.observations[0].sampled_at.as_mut().unwrap().sequence = Some(3);
        next.observations[1].sampled_at.as_mut().unwrap().sequence = Some(1);
        assert_eq!(
            guard.observe_batch(&next, &domain()),
            Err(TemporalError::SequenceRegression)
        );

        // The first stream's candidate update must not commit when the second fails.
        next.observations[1].sampled_at.as_mut().unwrap().sequence = Some(4);
        assert_eq!(guard.observe_batch(&next, &domain()), Ok(2));
    }

    #[test]
    fn batch_sequence_guard_rejects_missing_sequence_without_partial_commit() {
        use crate::hardware_telemetry::{
            MetricKind, MetricScope, ObservationStatus, TelemetryBatch,
        };

        let make_observation = |sequence| MetricObservation {
            metric: MetricKind::DeviceTemperature,
            value: Some(1.0),
            unit: MetricKind::DeviceTemperature.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: "provider-a".to_owned(),
            device_id: Some("device:0".to_owned()),
            scope: MetricScope::Device,
            sampled_at: Some(SampleTime {
                clock_domain: domain().encoded(),
                monotonic_ticks: 10,
                resolution_ns: Some(10),
                sequence,
            }),
            confidence: None,
            freshness_limit_ms: Some(100),
            estimation_method: None,
        };
        let first = TelemetryBatch {
            provider_id: "provider-a".to_owned(),
            captured_at: sample(10),
            observations: vec![make_observation(Some(1))],
        };
        let missing = TelemetryBatch {
            provider_id: "provider-a".to_owned(),
            captured_at: sample(10),
            observations: vec![make_observation(None)],
        };

        let mut guard = TemporalSequenceGuard::default();
        assert_eq!(
            guard.observe_batches(&[first.clone(), missing], &domain()),
            Err(TemporalError::SequenceUnavailable)
        );
        assert_eq!(guard.observe_batch(&first, &domain()), Ok(1));
    }

    #[test]
    fn sequence_guard_handles_coarse_clock_and_rejects_replay() {
        let mut guard = TemporalSequenceGuard::default();
        assert!(guard
            .observe("cgroup:self/memory.current", &domain(), 10)
            .is_ok());
        // Same quantized timestamp is not enough to infer replay.
        assert!(guard
            .observe("cgroup:self/memory.current", &domain(), 10)
            .is_ok());
        assert_eq!(
            guard.observe("cgroup:self/memory.current", &domain(), 9),
            Err(TemporalError::ClockRegression)
        );

        assert!(guard
            .observe_with_sequence("cgroup:self/memory.high", &domain(), 10, 1)
            .is_ok());
        assert!(guard
            .observe_with_sequence("cgroup:self/memory.high", &domain(), 10, 2)
            .is_ok());
        assert_eq!(
            guard.observe_with_sequence("cgroup:self/memory.high", &domain(), 10, 2),
            Err(TemporalError::SequenceRegression)
        );
    }

    #[test]
    fn control_step_is_bounded_and_never_catches_up_after_a_gap() {
        let mut clock = TemporalStepClock::default();
        clock.reset(&reference(1_000_000)).unwrap();
        let mut next = reference(1_050_000);
        assert!(
            (clock
                .advance(
                    &next,
                    TemporalStepPolicy {
                        max_step_ns: 100_000
                    }
                )
                .unwrap()
                - 0.00005)
                .abs()
                < 1e-12
        );
        next.ticks_ns = 2_000_000;
        assert_eq!(
            clock.advance(
                &next,
                TemporalStepPolicy {
                    max_step_ns: 100_000
                }
            ),
            Err(TemporalError::ExcessiveStep)
        );
    }

    fn hysteresis_policy() -> TemporalHysteresisPolicy {
        TemporalHysteresisPolicy {
            enter_pressure_samples: 3,
            enter_scarcity_samples: 2,
            exit_pressure_samples: 2,
            exit_scarcity_samples: 2,
            max_gap_ns: 100,
        }
    }

    fn active_reference(ticks_ns: u128) -> TemporalReference {
        TemporalReference {
            suspend_semantics: SuspendSemantics::ExcludesSuspend,
            ..reference(ticks_ns)
        }
    }

    #[test]
    fn pressure_requires_persistence_and_recovers_with_hysteresis() {
        let mut regulator = TemporalPressureRegulator::default();
        assert_eq!(
            regulator.observe(
                TemporalSignal::Normal,
                &active_reference(1),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Normal)
        );
        for tick in 2..4 {
            assert_eq!(
                regulator.observe(
                    TemporalSignal::Pressure,
                    &active_reference(tick),
                    hysteresis_policy()
                ),
                Ok(TemporalSignal::Normal)
            );
        }
        assert_eq!(
            regulator.observe(
                TemporalSignal::Pressure,
                &active_reference(4),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Pressure)
        );
        assert_eq!(
            regulator.observe(
                TemporalSignal::Normal,
                &active_reference(5),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Pressure)
        );
        assert_eq!(
            regulator.observe(
                TemporalSignal::Normal,
                &active_reference(6),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Normal)
        );
    }

    #[test]
    fn scarcity_enters_quickly_and_recovers_through_pressure() {
        let mut regulator = TemporalPressureRegulator::default();
        regulator
            .observe(
                TemporalSignal::Normal,
                &active_reference(1),
                hysteresis_policy(),
            )
            .unwrap();
        regulator
            .observe(
                TemporalSignal::Scarcity,
                &active_reference(2),
                hysteresis_policy(),
            )
            .unwrap();
        assert_eq!(
            regulator.observe(
                TemporalSignal::Scarcity,
                &active_reference(3),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Scarcity)
        );
        assert_eq!(
            regulator.observe(
                TemporalSignal::Normal,
                &active_reference(4),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Scarcity)
        );
        assert_eq!(
            regulator.observe(
                TemporalSignal::Normal,
                &active_reference(5),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Pressure)
        );
        assert_eq!(
            regulator.observe(
                TemporalSignal::Normal,
                &active_reference(6),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Pressure)
        );
        assert_eq!(
            regulator.observe(
                TemporalSignal::Normal,
                &active_reference(7),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Normal)
        );
    }

    #[test]
    fn unknown_signal_and_long_gap_never_become_normal_implicitly() {
        let mut regulator = TemporalPressureRegulator::default();
        regulator
            .observe(
                TemporalSignal::Normal,
                &active_reference(1),
                hysteresis_policy(),
            )
            .unwrap();
        assert_eq!(
            regulator.observe(
                TemporalSignal::Pressure,
                &active_reference(2),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Normal)
        );
        assert_eq!(
            regulator.observe(
                TemporalSignal::Unknown,
                &active_reference(3),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Unknown)
        );
        assert_eq!(
            regulator.observe(
                TemporalSignal::Pressure,
                &active_reference(200),
                hysteresis_policy()
            ),
            Ok(TemporalSignal::Unknown)
        );
        assert_eq!(regulator.state(), TemporalSignal::Normal);
    }

    #[test]
    fn hysteresis_requires_an_active_clock_that_excludes_suspend() {
        let mut regulator = TemporalPressureRegulator::default();
        let mut suspended_clock = active_reference(1);
        suspended_clock.suspend_semantics = SuspendSemantics::IncludesSuspend;
        assert_eq!(
            regulator.observe(
                TemporalSignal::Normal,
                &suspended_clock,
                hysteresis_policy()
            ),
            Err(TemporalError::SuspendIncludedInControlClock)
        );
    }

    #[test]
    fn hysteresis_rejects_domain_changes_and_non_advancing_ticks() {
        let mut regulator = TemporalPressureRegulator::default();
        regulator
            .observe(
                TemporalSignal::Normal,
                &active_reference(1),
                hysteresis_policy(),
            )
            .unwrap();
        assert_eq!(
            regulator.observe(
                TemporalSignal::Pressure,
                &active_reference(1),
                hysteresis_policy()
            ),
            Err(TemporalError::ZeroStep)
        );
        let mut foreign = active_reference(2);
        foreign.domain.epoch = "another-boot".to_owned();
        assert_eq!(
            regulator.observe(TemporalSignal::Pressure, &foreign, hysteresis_policy()),
            Err(TemporalError::ClockDomainMismatch)
        );
    }

    #[test]
    fn active_step_rejects_intervals_below_clock_resolution() {
        let mut clock = TemporalStepClock::default();
        let mut baseline = reference(1_000);
        baseline.resolution_ns = 10_000;
        clock.reset(&baseline).unwrap();
        let mut next = baseline.clone();
        next.ticks_ns = 6_000;
        assert_eq!(
            clock.advance(
                &next,
                TemporalStepPolicy {
                    max_step_ns: 100_000
                }
            ),
            Err(TemporalError::InsufficientResolution)
        );
        next.ticks_ns = 11_000;
        assert!(
            (clock
                .advance(
                    &next,
                    TemporalStepPolicy {
                        max_step_ns: 100_000
                    }
                )
                .unwrap()
                - 0.00001)
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn unchanged_control_clock_tick_is_a_zero_step_not_a_regression() {
        let mut clock = TemporalStepClock::default();
        let baseline = reference(1_000);
        clock.reset(&baseline).unwrap();
        assert_eq!(
            clock.advance(
                &baseline,
                TemporalStepPolicy {
                    max_step_ns: 10_000
                }
            ),
            Err(TemporalError::ZeroStep)
        );
    }

    #[test]
    fn suspend_inclusive_clock_cannot_drive_active_control_dt() {
        let mut clock = TemporalStepClock::default();
        let mut baseline = reference(1_000);
        baseline.suspend_semantics = SuspendSemantics::IncludesSuspend;
        clock.reset(&baseline).unwrap();
        let mut next = baseline.clone();
        next.ticks_ns = 2_000;
        assert_eq!(
            clock.advance(
                &next,
                TemporalStepPolicy {
                    max_step_ns: 10_000
                }
            ),
            Err(TemporalError::SuspendIncludedInControlClock)
        );
    }

    #[test]
    fn millisecond_policy_conversion_detects_overflow_and_zero() {
        assert_eq!(
            FreshnessPolicy::from_millis(0),
            Err(TemporalError::InvalidFreshnessPolicy)
        );
        assert_eq!(
            FreshnessPolicy::from_millis(u64::MAX),
            Err(TemporalError::ArithmeticOverflow)
        );
        assert_eq!(
            FreshnessPolicy::from_millis(5).unwrap().max_age_ns,
            5_000_000
        );
    }
}
