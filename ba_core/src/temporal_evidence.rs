// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Provider-specific temporal qualification for BodySurvey observations.
//!
//! This module is a read-only evidence view. Callers explicitly supply clock
//! references and freshness policies; independent provider clocks are never
//! aligned, inferred from the survey marker, or treated as one global timeline.
//! Sequence state is caller-owned and is advanced independently per stream.

use std::collections::BTreeMap;

use crate::body_survey::{BodySnapshot, ProviderReport};
use crate::hardware_telemetry::{
    MetricKind, MetricObservation, ObservationStatus, SampleTime, TelemetryError,
};
use crate::temporal_regulation::{
    assess_observation_with_policy, ClockDomain, FreshnessPolicy, SuspendSemantics,
    TemporalAssessment, TemporalError, TemporalReference, TemporalSequenceGuard,
};

/// One explicit clock reference owned by a telemetry provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderClockReference {
    pub provider_id: String,
    pub reference: TemporalReference,
}

/// One explicit freshness policy for a provider/metric pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderMetricFreshnessPolicy {
    pub provider_id: String,
    pub metric: MetricKind,
    pub policy: FreshnessPolicy,
}

/// Configuration errors cover invalid provider identifiers, ambiguous registry entries
/// and freshness clocks whose suspend semantics cannot establish suspend-inclusive age.
/// Invalid temporal resolutions and freshness limits remain visible as per-observation
/// assessments instead of being silently repaired or replaced with defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalEvidenceConfigurationError {
    EmptyProviderId,
    DuplicateClockReference,
    DuplicateFreshnessPolicy,
    FreshnessClockMustIncludeSuspend,
}

/// Explicit references and policies for independently clocked providers.
///
/// Clock references are keyed by provider and exact clock epoch. Freshness policies
/// are keyed by provider and metric, matching the policy granularity used by the
/// temporal contract. Missing entries are never replaced with inferred defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TemporalEvidenceConfiguration {
    clock_references: BTreeMap<(String, ClockDomain), TemporalReference>,
    freshness_policies: BTreeMap<(String, MetricKind), FreshnessPolicy>,
}

impl TemporalEvidenceConfiguration {
    pub fn new(
        clock_references: impl IntoIterator<Item = ProviderClockReference>,
        freshness_policies: impl IntoIterator<Item = ProviderMetricFreshnessPolicy>,
    ) -> Result<Self, TemporalEvidenceConfigurationError> {
        let mut configuration = Self::default();

        for entry in clock_references {
            if entry.provider_id.trim().is_empty() {
                return Err(TemporalEvidenceConfigurationError::EmptyProviderId);
            }
            if entry.reference.suspend_semantics != SuspendSemantics::IncludesSuspend {
                return Err(TemporalEvidenceConfigurationError::FreshnessClockMustIncludeSuspend);
            }
            let key = (entry.provider_id, entry.reference.domain.clone());
            if configuration
                .clock_references
                .insert(key, entry.reference)
                .is_some()
            {
                return Err(TemporalEvidenceConfigurationError::DuplicateClockReference);
            }
        }

        for entry in freshness_policies {
            if entry.provider_id.trim().is_empty() {
                return Err(TemporalEvidenceConfigurationError::EmptyProviderId);
            }
            let key = (entry.provider_id, entry.metric);
            if configuration
                .freshness_policies
                .insert(key, entry.policy)
                .is_some()
            {
                return Err(TemporalEvidenceConfigurationError::DuplicateFreshnessPolicy);
            }
        }

        Ok(configuration)
    }

    fn freshness_policy(&self, provider_id: &str, metric: MetricKind) -> Option<FreshnessPolicy> {
        self.freshness_policies
            .get(&(provider_id.to_owned(), metric))
            .copied()
    }

    fn clock_reference_for<'a>(
        &'a self,
        provider_id: &str,
        sample: &SampleTime,
    ) -> Option<(&'a TemporalReference, ClockReferenceMatch)> {
        let mut same_source = None;
        let mut provider_fallback = None;

        for ((registered_provider, _), reference) in &self.clock_references {
            if registered_provider != provider_id {
                continue;
            }

            if reference.domain.encoded() == sample.clock_domain {
                return Some((reference, ClockReferenceMatch::Exact));
            }

            if same_source.is_none()
                && sample
                    .clock_domain
                    .starts_with(&format!("{}@", reference.domain.source))
            {
                same_source = Some(reference);
            }

            if provider_fallback.is_none() {
                provider_fallback = Some(reference);
            }
        }

        same_source
            .map(|reference| (reference, ClockReferenceMatch::EpochMismatch))
            .or_else(|| {
                provider_fallback
                    .map(|reference| (reference, ClockReferenceMatch::ClockDomainMismatch))
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClockReferenceMatch {
    Exact,
    EpochMismatch,
    ClockDomainMismatch,
}

/// Independent replay qualification for one observation stream.
///
/// Freshness and sequence are deliberately separate dimensions: a sample may be
/// fresh but replayed, or sequence-qualified but stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalSequenceAssessment {
    NotAttemptedNoTimestamp,
    NotAttemptedNoMatchingClockReference,
    Qualified,
    Rejected(TemporalError),
}

/// Temporal evidence for one provider observation, retaining both source timestamps.
#[derive(Clone, Debug, PartialEq)]
pub struct TemporalObservationEvidence {
    /// Batch capture marker; never substituted for the observation timestamp.
    pub batch_captured_at: SampleTime,
    pub observation: MetricObservation<f64>,
    pub temporal_assessment: TemporalAssessment,
    pub sequence_assessment: TemporalSequenceAssessment,
}

/// Read-only assessment view of one BodySurvey snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct TemporalEvidenceSnapshot {
    /// Survey collection marker, retained for provenance but never used for freshness.
    pub collected_at: SampleTime,
    /// Provider success/failure reports are retained without collapsing coverage.
    pub provider_reports: Vec<ProviderReport>,
    pub observations: Vec<TemporalObservationEvidence>,
}

/// Input data that fails the existing telemetry contract is rejected before any
/// sequence state is advanced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TemporalEvidenceError {
    InvalidBatch {
        provider_id: String,
        error: TelemetryError,
    },
}

/// Assess all validated observations in a BodySurvey snapshot.
///
/// Each observation uses its own sampled_at timestamp and an exact provider/clock
/// reference. Freshness policy is independently selected by provider and metric.
/// Sequence state is keyed by provider, metric, scope and device, with the clock
/// domain/epoch additionally enforced by TemporalSequenceGuard.
///
/// Sequence updates are isolated: a rejected stream does not roll back successful
/// updates from other independent streams. All batches are validated before the
/// guard is touched, so malformed input cannot partially advance temporal state.
pub fn assess_body_snapshot(
    snapshot: &BodySnapshot,
    configuration: &TemporalEvidenceConfiguration,
    sequence_guard: &mut TemporalSequenceGuard,
) -> Result<TemporalEvidenceSnapshot, TemporalEvidenceError> {
    for batch in &snapshot.batches {
        batch
            .validate()
            .map_err(|error| TemporalEvidenceError::InvalidBatch {
                provider_id: batch.provider_id.clone(),
                error,
            })?;
    }

    let mut candidate_guard = sequence_guard.clone();
    let mut observations = Vec::new();

    for batch in &snapshot.batches {
        for observation in &batch.observations {
            let (temporal_assessment, matching_reference) =
                assess_observation_time(observation, configuration);

            let sequence_assessment = match (observation.sampled_at.as_ref(), matching_reference) {
                (None, _) => TemporalSequenceAssessment::NotAttemptedNoTimestamp,
                (Some(_), None) => TemporalSequenceAssessment::NotAttemptedNoMatchingClockReference,
                (Some(sample), Some(reference)) => {
                    let stream_key = observation_stream_key(observation);
                    // observe_sample validates before writing, so a rejected stream leaves
                    // this candidate guard unchanged while successful streams stay committed.
                    match candidate_guard.observe_sample(&stream_key, &reference.domain, sample) {
                        Ok(()) => TemporalSequenceAssessment::Qualified,
                        Err(error) => TemporalSequenceAssessment::Rejected(error),
                    }
                }
            };

            observations.push(TemporalObservationEvidence {
                batch_captured_at: batch.captured_at.clone(),
                observation: observation.clone(),
                temporal_assessment,
                sequence_assessment,
            });
        }
    }

    *sequence_guard = candidate_guard;

    Ok(TemporalEvidenceSnapshot {
        collected_at: snapshot.collected_at.clone(),
        provider_reports: snapshot.providers.clone(),
        observations,
    })
}

fn assess_observation_time<'a>(
    observation: &MetricObservation<f64>,
    configuration: &'a TemporalEvidenceConfiguration,
) -> (TemporalAssessment, Option<&'a TemporalReference>) {
    if !matches!(
        observation.status,
        ObservationStatus::Measured
            | ObservationStatus::Estimated
            | ObservationStatus::Stale
            | ObservationStatus::Unbounded
    ) {
        return (TemporalAssessment::Unknown, None);
    }

    let Some(sample) = observation.sampled_at.as_ref() else {
        return (TemporalAssessment::Unknown, None);
    };

    if sample.validate().is_err() {
        return (TemporalAssessment::InvalidResolution, None);
    }

    let Some((reference, domain_match)) =
        configuration.clock_reference_for(&observation.provider_id, sample)
    else {
        return (TemporalAssessment::Unknown, None);
    };

    match domain_match {
        ClockReferenceMatch::Exact => {
            let policy =
                configuration.freshness_policy(&observation.provider_id, observation.metric);
            (
                assess_observation_with_policy(observation, reference, policy),
                Some(reference),
            )
        }
        ClockReferenceMatch::EpochMismatch => {
            if reference.validate().is_err() {
                (TemporalAssessment::InvalidResolution, None)
            } else {
                (TemporalAssessment::EpochMismatch, None)
            }
        }
        ClockReferenceMatch::ClockDomainMismatch => (TemporalAssessment::ClockDomainMismatch, None),
    }
}

fn observation_stream_key(observation: &MetricObservation<f64>) -> String {
    let device_id = observation.device_id.as_deref().unwrap_or("");
    format!(
        "provider:{}:{}|metric:{:?}|scope:{:?}|device:{}:{}",
        observation.provider_id.len(),
        observation.provider_id,
        observation.metric,
        observation.scope,
        device_id.len(),
        device_id
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body_survey::{BodySnapshot, ProviderStatus};
    use crate::hardware_telemetry::{MetricScope, ProviderError, TelemetryBatch};
    use crate::temporal_regulation::SuspendSemantics;

    fn reference(source: &str, epoch: &str, ticks_ns: u128) -> TemporalReference {
        TemporalReference {
            domain: ClockDomain {
                source: source.to_owned(),
                epoch: epoch.to_owned(),
            },
            ticks_ns,
            resolution_ns: 1,
            suspend_semantics: SuspendSemantics::IncludesSuspend,
        }
    }

    fn sample(domain: &str, ticks: u128, sequence: Option<u64>) -> SampleTime {
        SampleTime {
            clock_domain: domain.to_owned(),
            monotonic_ticks: ticks,
            resolution_ns: Some(1),
            sequence,
        }
    }

    fn measured(
        provider_id: &str,
        metric: MetricKind,
        scope: MetricScope,
        device_id: Option<&str>,
        sampled_at: SampleTime,
    ) -> MetricObservation<f64> {
        MetricObservation {
            metric,
            value: Some(0.5),
            unit: metric.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: provider_id.to_owned(),
            device_id: device_id.map(str::to_owned),
            scope,
            sampled_at: Some(sampled_at),
            confidence: None,
            freshness_limit_ms: None,
            estimation_method: None,
        }
    }

    fn snapshot(batches: Vec<TelemetryBatch>, providers: Vec<ProviderReport>) -> BodySnapshot {
        BodySnapshot {
            collected_at: sample("ba-body-survey-monotonic", 90_000, None),
            providers,
            batches,
        }
    }

    fn batch(
        provider_id: &str,
        captured_at: SampleTime,
        observations: Vec<MetricObservation<f64>>,
    ) -> TelemetryBatch {
        TelemetryBatch {
            provider_id: provider_id.to_owned(),
            captured_at,
            observations,
        }
    }

    fn provider_reference(
        provider_id: &str,
        reference: TemporalReference,
    ) -> ProviderClockReference {
        ProviderClockReference {
            provider_id: provider_id.to_owned(),
            reference,
        }
    }

    fn freshness(
        provider_id: &str,
        metric: MetricKind,
        max_age_ns: u64,
    ) -> ProviderMetricFreshnessPolicy {
        ProviderMetricFreshnessPolicy {
            provider_id: provider_id.to_owned(),
            metric,
            policy: FreshnessPolicy { max_age_ns },
        }
    }

    #[test]
    fn provider_observation_clocks_are_used_instead_of_batch_or_survey_markers() {
        let observation = measured(
            "cpu-a",
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
            sample("sensor-clock@boot-a", 9_000, Some(1)),
        );
        let batch = batch(
            "cpu-a",
            sample("batch-clock@boot-a", 1, Some(1)),
            vec![observation],
        );
        let reports = vec![
            ProviderReport {
                provider_id: "cpu-a".to_owned(),
                status: ProviderStatus::Available,
                metrics_reported: 1,
                error: None,
            },
            ProviderReport {
                provider_id: "gpu-a".to_owned(),
                status: ProviderStatus::PermissionDenied,
                metrics_reported: 0,
                error: Some(ProviderError::PermissionDenied),
            },
        ];
        let snapshot = snapshot(vec![batch], reports);
        let configuration = TemporalEvidenceConfiguration::new(
            vec![provider_reference(
                "cpu-a",
                reference("sensor-clock", "boot-a", 10_000),
            )],
            vec![freshness("cpu-a", MetricKind::CpuUtilization, 2_000)],
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let evidence = assess_body_snapshot(&snapshot, &configuration, &mut guard).unwrap();

        assert_eq!(evidence.observations.len(), 1);
        assert_eq!(
            evidence.observations[0].temporal_assessment,
            TemporalAssessment::Fresh { age_ns: 1_001 }
        );
        assert_eq!(
            evidence.observations[0].sequence_assessment,
            TemporalSequenceAssessment::Qualified
        );
        assert_eq!(
            evidence.observations[0].batch_captured_at.clock_domain,
            "batch-clock@boot-a"
        );
        assert_eq!(
            evidence.collected_at.clock_domain,
            "ba-body-survey-monotonic"
        );
        assert_eq!(evidence.provider_reports, snapshot.providers);
        assert_eq!(
            evidence.provider_reports[1].status,
            ProviderStatus::PermissionDenied
        );
    }

    #[test]
    fn missing_reference_is_unknown_and_never_fresh_by_default() {
        let batch = batch(
            "cpu-a",
            sample("capture@boot-a", 100, Some(1)),
            vec![measured(
                "cpu-a",
                MetricKind::CpuUtilization,
                MetricScope::System,
                None,
                sample("sensor-clock@boot-a", 90, Some(1)),
            )],
        );
        let snapshot = snapshot(vec![batch], Vec::new());
        let configuration = TemporalEvidenceConfiguration::new(
            Vec::<ProviderClockReference>::new(),
            vec![freshness("cpu-a", MetricKind::CpuUtilization, 1_000)],
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let evidence = assess_body_snapshot(&snapshot, &configuration, &mut guard).unwrap();

        assert_eq!(
            evidence.observations[0].temporal_assessment,
            TemporalAssessment::Unknown
        );
        assert_eq!(
            evidence.observations[0].sequence_assessment,
            TemporalSequenceAssessment::NotAttemptedNoMatchingClockReference
        );
    }

    #[test]
    fn missing_freshness_policy_is_explicit_but_sequence_can_be_qualified() {
        let batch = batch(
            "cpu-a",
            sample("capture@boot-a", 100, Some(1)),
            vec![measured(
                "cpu-a",
                MetricKind::CpuUtilization,
                MetricScope::System,
                None,
                sample("sensor-clock@boot-a", 90, Some(1)),
            )],
        );
        let snapshot = snapshot(vec![batch], Vec::new());
        let configuration = TemporalEvidenceConfiguration::new(
            vec![provider_reference(
                "cpu-a",
                reference("sensor-clock", "boot-a", 100),
            )],
            Vec::<ProviderMetricFreshnessPolicy>::new(),
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let evidence = assess_body_snapshot(&snapshot, &configuration, &mut guard).unwrap();

        assert_eq!(
            evidence.observations[0].temporal_assessment,
            TemporalAssessment::MissingFreshnessPolicy
        );
        assert_eq!(
            evidence.observations[0].sequence_assessment,
            TemporalSequenceAssessment::Qualified
        );
    }

    #[test]
    fn epoch_mismatch_is_reported_even_when_freshness_policy_is_missing() {
        let batch = batch(
            "cpu-a",
            sample("capture@boot-b", 100, Some(1)),
            vec![measured(
                "cpu-a",
                MetricKind::CpuUtilization,
                MetricScope::System,
                None,
                sample("sensor-clock@boot-b", 90, Some(1)),
            )],
        );
        let snapshot = snapshot(vec![batch], Vec::new());
        let configuration = TemporalEvidenceConfiguration::new(
            vec![provider_reference(
                "cpu-a",
                reference("sensor-clock", "boot-a", 100),
            )],
            Vec::<ProviderMetricFreshnessPolicy>::new(),
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let evidence = assess_body_snapshot(&snapshot, &configuration, &mut guard).unwrap();

        assert_eq!(
            evidence.observations[0].temporal_assessment,
            TemporalAssessment::EpochMismatch
        );
        assert_eq!(
            evidence.observations[0].sequence_assessment,
            TemporalSequenceAssessment::NotAttemptedNoMatchingClockReference
        );
    }

    #[test]
    fn unrelated_clock_source_is_reported_as_domain_mismatch() {
        let batch = batch(
            "cpu-a",
            sample("capture@boot-a", 100, Some(1)),
            vec![measured(
                "cpu-a",
                MetricKind::CpuUtilization,
                MetricScope::System,
                None,
                sample("different-clock@boot-a", 90, Some(1)),
            )],
        );
        let snapshot = snapshot(vec![batch], Vec::new());
        let configuration = TemporalEvidenceConfiguration::new(
            vec![provider_reference(
                "cpu-a",
                reference("sensor-clock", "boot-a", 100),
            )],
            vec![freshness("cpu-a", MetricKind::CpuUtilization, 1_000)],
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let evidence = assess_body_snapshot(&snapshot, &configuration, &mut guard).unwrap();

        assert_eq!(
            evidence.observations[0].temporal_assessment,
            TemporalAssessment::ClockDomainMismatch
        );
    }

    #[test]
    fn unknown_and_invalid_resolutions_remain_explicit() {
        let unknown_resolution = {
            let mut value = sample("sensor-clock@boot-a", 90, Some(1));
            value.resolution_ns = None;
            value
        };
        let mut invalid_reference = reference("invalid-clock", "boot-a", 100);
        invalid_reference.resolution_ns = 0;

        let batch = batch(
            "cpu-a",
            sample("capture@boot-a", 100, Some(1)),
            vec![
                measured(
                    "cpu-a",
                    MetricKind::CpuUtilization,
                    MetricScope::System,
                    None,
                    unknown_resolution,
                ),
                measured(
                    "cpu-a",
                    MetricKind::GpuUtilization,
                    MetricScope::Device,
                    Some("gpu-0"),
                    sample("invalid-clock@boot-a", 90, Some(1)),
                ),
            ],
        );
        let snapshot = snapshot(vec![batch], Vec::new());
        let configuration = TemporalEvidenceConfiguration::new(
            vec![
                provider_reference("cpu-a", reference("sensor-clock", "boot-a", 100)),
                provider_reference("cpu-a", invalid_reference),
            ],
            vec![
                freshness("cpu-a", MetricKind::CpuUtilization, 1_000),
                freshness("cpu-a", MetricKind::GpuUtilization, 1_000),
            ],
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let evidence = assess_body_snapshot(&snapshot, &configuration, &mut guard).unwrap();

        assert_eq!(
            evidence.observations[0].temporal_assessment,
            TemporalAssessment::UnknownResolution
        );
        assert_eq!(
            evidence.observations[1].temporal_assessment,
            TemporalAssessment::InvalidResolution
        );
    }

    #[test]
    fn future_and_provider_declared_stale_samples_are_not_treated_as_fresh() {
        let mut stale = measured(
            "cpu-a",
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
            sample("sensor-clock@boot-a", 990, Some(1)),
        );
        stale.status = ObservationStatus::Stale;
        let future = measured(
            "cpu-a",
            MetricKind::GpuUtilization,
            MetricScope::Device,
            Some("gpu-0"),
            sample("sensor-clock@boot-a", 1_005, Some(1)),
        );
        let batch = batch(
            "cpu-a",
            sample("capture@boot-a", 1, Some(1)),
            vec![stale, future],
        );
        let snapshot = snapshot(vec![batch], Vec::new());
        let configuration = TemporalEvidenceConfiguration::new(
            vec![provider_reference(
                "cpu-a",
                reference("sensor-clock", "boot-a", 1_000),
            )],
            vec![
                freshness("cpu-a", MetricKind::CpuUtilization, 100),
                freshness("cpu-a", MetricKind::GpuUtilization, 100),
            ],
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let evidence = assess_body_snapshot(&snapshot, &configuration, &mut guard).unwrap();

        assert!(matches!(
            evidence.observations[0].temporal_assessment,
            TemporalAssessment::Stale { .. }
        ));
        assert_eq!(
            evidence.observations[1].temporal_assessment,
            TemporalAssessment::FutureSample { ahead_by_ns: 5 }
        );
    }

    #[test]
    fn sequence_state_is_isolated_by_provider_and_metric_stream() {
        let first = measured(
            "cpu-a",
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
            sample("sensor-a@boot-a", 90, Some(1)),
        );
        let second = measured(
            "cpu-b",
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
            sample("sensor-b@boot-b", 90, Some(1)),
        );
        let batch_a = batch("cpu-a", sample("capture-a@boot-a", 1, Some(1)), vec![first]);
        let batch_b = batch(
            "cpu-b",
            sample("capture-b@boot-b", 1, Some(1)),
            vec![second],
        );
        let snapshot = snapshot(vec![batch_a, batch_b], Vec::new());
        let configuration = TemporalEvidenceConfiguration::new(
            vec![
                provider_reference("cpu-a", reference("sensor-a", "boot-a", 100)),
                provider_reference("cpu-b", reference("sensor-b", "boot-b", 100)),
            ],
            vec![
                freshness("cpu-a", MetricKind::CpuUtilization, 100),
                freshness("cpu-b", MetricKind::CpuUtilization, 100),
            ],
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let evidence = assess_body_snapshot(&snapshot, &configuration, &mut guard).unwrap();

        assert_eq!(
            evidence
                .observations
                .iter()
                .map(|item| item.sequence_assessment)
                .collect::<Vec<_>>(),
            vec![
                TemporalSequenceAssessment::Qualified,
                TemporalSequenceAssessment::Qualified
            ]
        );
    }

    #[test]
    fn replay_is_rejected_without_blocking_the_next_sequence() {
        let make_snapshot = |sequence| {
            let observation = measured(
                "cpu-a",
                MetricKind::CpuUtilization,
                MetricScope::System,
                None,
                sample(
                    "sensor-clock@boot-a",
                    90 + u128::from(sequence),
                    Some(sequence),
                ),
            );
            snapshot(
                vec![batch(
                    "cpu-a",
                    sample("capture@boot-a", 1, Some(sequence)),
                    vec![observation],
                )],
                Vec::new(),
            )
        };
        let configuration = TemporalEvidenceConfiguration::new(
            vec![provider_reference(
                "cpu-a",
                reference("sensor-clock", "boot-a", 1_000),
            )],
            vec![freshness("cpu-a", MetricKind::CpuUtilization, 2_000)],
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let first = assess_body_snapshot(&make_snapshot(1), &configuration, &mut guard).unwrap();
        let replay = assess_body_snapshot(&make_snapshot(1), &configuration, &mut guard).unwrap();
        let next = assess_body_snapshot(&make_snapshot(2), &configuration, &mut guard).unwrap();

        assert_eq!(
            first.observations[0].sequence_assessment,
            TemporalSequenceAssessment::Qualified
        );
        assert_eq!(
            replay.observations[0].sequence_assessment,
            TemporalSequenceAssessment::Rejected(TemporalError::SequenceRegression)
        );
        assert_eq!(
            next.observations[0].sequence_assessment,
            TemporalSequenceAssessment::Qualified
        );
    }

    #[test]
    fn missing_sequence_does_not_advance_the_stream_guard() {
        let make_snapshot = |sequence| {
            let observation = measured(
                "cpu-a",
                MetricKind::CpuUtilization,
                MetricScope::System,
                None,
                sample("sensor-clock@boot-a", 90, sequence),
            );
            snapshot(
                vec![batch(
                    "cpu-a",
                    sample("capture@boot-a", 1, Some(1)),
                    vec![observation],
                )],
                Vec::new(),
            )
        };
        let configuration = TemporalEvidenceConfiguration::new(
            vec![provider_reference(
                "cpu-a",
                reference("sensor-clock", "boot-a", 100),
            )],
            vec![freshness("cpu-a", MetricKind::CpuUtilization, 100)],
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let missing =
            assess_body_snapshot(&make_snapshot(None), &configuration, &mut guard).unwrap();
        let next =
            assess_body_snapshot(&make_snapshot(Some(1)), &configuration, &mut guard).unwrap();

        assert_eq!(
            missing.observations[0].sequence_assessment,
            TemporalSequenceAssessment::Rejected(TemporalError::SequenceUnavailable)
        );
        assert_eq!(
            next.observations[0].sequence_assessment,
            TemporalSequenceAssessment::Qualified
        );
    }

    #[test]
    fn invalid_batch_is_rejected_before_sequence_state_changes() {
        let configuration = TemporalEvidenceConfiguration::new(
            vec![provider_reference(
                "cpu-a",
                reference("sensor-clock", "boot-a", 100),
            )],
            vec![freshness("cpu-a", MetricKind::CpuUtilization, 100)],
        )
        .unwrap();
        let invalid_observation = measured(
            "cpu-a",
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
            {
                let mut value = sample("sensor-clock@boot-a", 90, Some(1));
                value.resolution_ns = Some(0);
                value
            },
        );
        let invalid = snapshot(
            vec![batch(
                "cpu-a",
                sample("capture@boot-a", 1, Some(1)),
                vec![invalid_observation],
            )],
            Vec::new(),
        );

        let mut guard = TemporalSequenceGuard::default();
        let before = guard.clone();
        assert!(matches!(
            assess_body_snapshot(&invalid, &configuration, &mut guard),
            Err(TemporalEvidenceError::InvalidBatch { .. })
        ));
        assert_eq!(guard, before);
    }

    #[test]
    fn duplicate_registry_entries_are_rejected() {
        let clock = provider_reference("cpu-a", reference("sensor-clock", "boot-a", 100));
        assert_eq!(
            TemporalEvidenceConfiguration::new(
                vec![clock.clone(), clock],
                Vec::<ProviderMetricFreshnessPolicy>::new(),
            ),
            Err(TemporalEvidenceConfigurationError::DuplicateClockReference)
        );
        let policy = freshness("cpu-a", MetricKind::CpuUtilization, 100);
        assert_eq!(
            TemporalEvidenceConfiguration::new(
                Vec::<ProviderClockReference>::new(),
                vec![policy.clone(), policy],
            ),
            Err(TemporalEvidenceConfigurationError::DuplicateFreshnessPolicy)
        );
    }

    #[test]
    fn freshness_clock_must_include_suspend() {
        for semantics in [SuspendSemantics::ExcludesSuspend, SuspendSemantics::Unknown] {
            let mut clock = reference("sensor-clock", "boot-a", 100);
            clock.suspend_semantics = semantics;
            assert_eq!(
                TemporalEvidenceConfiguration::new(
                    vec![provider_reference("cpu-a", clock)],
                    Vec::<ProviderMetricFreshnessPolicy>::new(),
                ),
                Err(TemporalEvidenceConfigurationError::FreshnessClockMustIncludeSuspend)
            );
        }
    }

    #[test]
    fn observation_stream_key_separates_metric_scope_and_device() {
        let first = measured(
            "cpu-a",
            MetricKind::GpuUtilization,
            MetricScope::Device,
            Some("gpu-0"),
            sample("sensor-clock@boot-a", 90, Some(1)),
        );
        let second = measured(
            "cpu-a",
            MetricKind::GpuUtilization,
            MetricScope::Device,
            Some("gpu-1"),
            sample("sensor-clock@boot-a", 90, Some(1)),
        );
        let third = measured(
            "cpu-a",
            MetricKind::CpuUtilization,
            MetricScope::System,
            None,
            sample("sensor-clock@boot-a", 90, Some(1)),
        );
        let batch = batch(
            "cpu-a",
            sample("capture@boot-a", 1, Some(1)),
            vec![first, second, third],
        );
        let snapshot = snapshot(vec![batch], Vec::new());
        let configuration = TemporalEvidenceConfiguration::new(
            vec![provider_reference(
                "cpu-a",
                reference("sensor-clock", "boot-a", 100),
            )],
            vec![
                freshness("cpu-a", MetricKind::GpuUtilization, 100),
                freshness("cpu-a", MetricKind::CpuUtilization, 100),
            ],
        )
        .unwrap();

        let mut guard = TemporalSequenceGuard::default();
        let evidence = assess_body_snapshot(&snapshot, &configuration, &mut guard).unwrap();

        assert!(evidence
            .observations
            .iter()
            .all(|item| { item.sequence_assessment == TemporalSequenceAssessment::Qualified }));
    }
}
