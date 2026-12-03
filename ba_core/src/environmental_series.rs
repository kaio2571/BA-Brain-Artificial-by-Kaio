// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded temporal aggregation of independently qualified environmental streams.
//!
//! This module does not read sensors, align unrelated clocks, interpolate missing
//! observations or actuate the host. Callers first qualify each BodySurvey with
//! TemporalEvidence; this module then retains only fresh, sequence-qualified,
//! finite observations and computes trends inside one provider clock epoch.

use crate::hardware_telemetry::{
    MetricKind, MetricObservation, MetricScope, MetricUnit, ObservationStatus, SampleTime,
};
use crate::temporal_evidence::{TemporalEvidenceSnapshot, TemporalSequenceAssessment};
use crate::temporal_regulation::TemporalAssessment;
use std::collections::{BTreeMap, VecDeque};

pub const MAX_ENVIRONMENTAL_SERIES_SAMPLES: usize = 4096;
/// Hard cap on distinct provider/metric/scope/device/clock streams.
pub const MAX_ENVIRONMENTAL_SERIES_STREAMS: usize = 256;
pub const ENVIRONMENTAL_SERIES_CHECKPOINT_SCHEMA: u16 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvironmentalSeriesPolicy {
    pub max_samples_per_stream: usize,
}

impl EnvironmentalSeriesPolicy {
    pub fn validate(&self) -> Result<(), EnvironmentalSeriesError> {
        if self.max_samples_per_stream == 0
            || self.max_samples_per_stream > MAX_ENVIRONMENTAL_SERIES_SAMPLES
        {
            return Err(EnvironmentalSeriesError::InvalidCapacity);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvironmentalSeriesError {
    InvalidCapacity,
    UnsupportedCheckpointSchema,
    TooManyStreams,
    InvalidCheckpoint,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalSeriesSample {
    pub sampled_at: SampleTime,
    pub value: f64,
    pub unit: MetricUnit,
    pub status: ObservationStatus,
    pub confidence: Option<f32>,
    pub freshness_limit_ms: Option<u64>,
    pub estimation_method: Option<String>,
    pub temporal_age_ns: u128,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalSeriesStream {
    pub stream_id: String,
    pub provider_id: String,
    pub metric: MetricKind,
    pub scope: MetricScope,
    pub device_id: Option<String>,
    pub clock_domain: String,
    pub unit: MetricUnit,
    pub samples: VecDeque<EnvironmentalSeriesSample>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnvironmentalSeriesIngestReceipt {
    pub accepted_samples: usize,
    pub rejected_not_fresh: usize,
    pub rejected_unqualified: usize,
    pub rejected_without_value: usize,
    pub rejected_invalid: usize,
    pub rejected_out_of_order: usize,
    pub rejected_stream_capacity: usize,
    pub evicted_samples: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalTrend {
    pub stream_id: String,
    pub provider_id: String,
    pub metric: MetricKind,
    pub scope: MetricScope,
    pub device_id: Option<String>,
    pub clock_domain: String,
    pub unit: MetricUnit,
    pub sample_count: usize,
    pub first_sequence: u64,
    pub last_sequence: u64,
    pub elapsed_ns: u128,
    pub delta: f64,
    pub rate_per_second: f64,
}

/// Versioned, storage-neutral checkpoint. A persistence adapter can encode this
/// DTO without making BA Core depend on SQLite, K.BA or a serializer.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalSeriesCheckpoint {
    pub schema_version: u16,
    pub policy: EnvironmentalSeriesPolicy,
    pub streams: Vec<EnvironmentalSeriesStream>,
}

/// A bounded collection of independent provider/metric/device/epoch streams.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalSeries {
    policy: EnvironmentalSeriesPolicy,
    streams: BTreeMap<String, EnvironmentalSeriesStream>,
}

impl EnvironmentalSeries {
    pub fn new(policy: EnvironmentalSeriesPolicy) -> Result<Self, EnvironmentalSeriesError> {
        policy.validate()?;
        Ok(Self {
            policy,
            streams: BTreeMap::new(),
        })
    }

    /// Append one already-assessed snapshot. Invalid, stale, unqualified or
    /// out-of-order inputs are counted and excluded; they never advance a stream.
    pub fn ingest(
        &mut self,
        snapshot: &TemporalEvidenceSnapshot,
    ) -> EnvironmentalSeriesIngestReceipt {
        let mut receipt = EnvironmentalSeriesIngestReceipt::default();

        for evidence in &snapshot.observations {
            if !matches!(
                evidence.temporal_assessment,
                TemporalAssessment::Fresh { .. }
            ) {
                receipt.rejected_not_fresh += 1;
                continue;
            }
            if evidence.sequence_assessment != TemporalSequenceAssessment::Qualified {
                receipt.rejected_unqualified += 1;
                continue;
            }

            let observation = &evidence.observation;
            if !matches!(
                observation.status,
                ObservationStatus::Measured | ObservationStatus::Estimated
            ) {
                receipt.rejected_invalid += 1;
                continue;
            }
            if observation.validate().is_err() {
                receipt.rejected_invalid += 1;
                continue;
            }
            let Some(value) = observation.value else {
                receipt.rejected_without_value += 1;
                continue;
            };
            if !value.is_finite() {
                receipt.rejected_invalid += 1;
                continue;
            }
            let Some(sampled_at) = observation.sampled_at.as_ref() else {
                receipt.rejected_invalid += 1;
                continue;
            };
            let Some(sequence) = sampled_at.sequence else {
                receipt.rejected_unqualified += 1;
                continue;
            };

            let stream_id = stream_key(observation, &sampled_at.clock_domain);
            if !self.streams.contains_key(&stream_id)
                && self.streams.len() >= MAX_ENVIRONMENTAL_SERIES_STREAMS
            {
                receipt.rejected_stream_capacity += 1;
                continue;
            }
            let stream = self.streams.entry(stream_id.clone()).or_insert_with(|| {
                EnvironmentalSeriesStream {
                    stream_id: stream_id.clone(),
                    provider_id: observation.provider_id.clone(),
                    metric: observation.metric,
                    scope: observation.scope,
                    device_id: observation.device_id.clone(),
                    clock_domain: sampled_at.clock_domain.clone(),
                    unit: observation.unit,
                    samples: VecDeque::new(),
                }
            });

            let sequence_or_clock_regressed = stream.samples.back().is_some_and(|previous| {
                let previous_sequence = previous.sampled_at.sequence.unwrap_or(0);
                sequence <= previous_sequence
                    || sampled_at.monotonic_ticks < previous.sampled_at.monotonic_ticks
            });
            if stream.unit != observation.unit
                || stream.clock_domain != sampled_at.clock_domain
                || sequence_or_clock_regressed
            {
                receipt.rejected_out_of_order += 1;
                continue;
            }

            let age_ns = match evidence.temporal_assessment {
                TemporalAssessment::Fresh { age_ns } => age_ns,
                _ => 0,
            };
            stream.samples.push_back(EnvironmentalSeriesSample {
                sampled_at: sampled_at.clone(),
                value,
                unit: observation.unit,
                status: observation.status,
                confidence: observation.confidence,
                freshness_limit_ms: observation.freshness_limit_ms,
                estimation_method: observation.estimation_method.clone(),
                temporal_age_ns: age_ns,
            });
            receipt.accepted_samples += 1;

            while stream.samples.len() > self.policy.max_samples_per_stream {
                stream.samples.pop_front();
                receipt.evicted_samples += 1;
            }
        }

        receipt
    }

    /// Export an ordered checkpoint that preserves source identity, clock epoch,
    /// sample sequence, freshness policy and estimation provenance.
    pub fn checkpoint(&self) -> EnvironmentalSeriesCheckpoint {
        EnvironmentalSeriesCheckpoint {
            schema_version: ENVIRONMENTAL_SERIES_CHECKPOINT_SCHEMA,
            policy: self.policy,
            streams: self.streams.values().cloned().collect(),
        }
    }

    /// Restore a checkpoint only after validating its complete bounded envelope.
    /// Historical samples are not reclassified as Fresh: their original age and
    /// source timestamp remain evidence, not a new permission to drive control.
    pub fn from_checkpoint(
        checkpoint: EnvironmentalSeriesCheckpoint,
    ) -> Result<Self, EnvironmentalSeriesError> {
        if checkpoint.schema_version != ENVIRONMENTAL_SERIES_CHECKPOINT_SCHEMA {
            return Err(EnvironmentalSeriesError::UnsupportedCheckpointSchema);
        }
        checkpoint.policy.validate()?;
        if checkpoint.streams.len() > MAX_ENVIRONMENTAL_SERIES_STREAMS {
            return Err(EnvironmentalSeriesError::TooManyStreams);
        }

        let mut streams = BTreeMap::new();
        for stream in checkpoint.streams {
            if stream.provider_id.trim().is_empty()
                || stream.clock_domain.trim().is_empty()
                || stream.unit != stream.metric.expected_unit()
                || stream.samples.is_empty()
                || stream.samples.len() > checkpoint.policy.max_samples_per_stream
            {
                return Err(EnvironmentalSeriesError::InvalidCheckpoint);
            }
            let expected_id = stream_key_fields(
                &stream.provider_id,
                stream.metric,
                stream.scope,
                stream.device_id.as_deref(),
                &stream.clock_domain,
            );
            if stream.stream_id != expected_id {
                return Err(EnvironmentalSeriesError::InvalidCheckpoint);
            }

            let mut previous_sequence = None;
            let mut previous_tick = None;
            for sample in &stream.samples {
                sample
                    .sampled_at
                    .validate()
                    .map_err(|_| EnvironmentalSeriesError::InvalidCheckpoint)?;
                let sequence = sample
                    .sampled_at
                    .sequence
                    .ok_or(EnvironmentalSeriesError::InvalidCheckpoint)?;
                if sample.sampled_at.clock_domain != stream.clock_domain
                    || sample.unit != stream.unit
                    || !matches!(
                        sample.status,
                        ObservationStatus::Measured | ObservationStatus::Estimated
                    )
                    || !sample.value.is_finite()
                    || (sample.unit == MetricUnit::Fraction
                        && !(0.0..=1.0).contains(&sample.value))
                    || (sample.unit != MetricUnit::Celsius && sample.value < 0.0)
                    || sample
                        .confidence
                        .is_some_and(|value| !value.is_finite() || !(0.0..=1.0).contains(&value))
                    || (sample.status == ObservationStatus::Estimated
                        && (sample.confidence.is_none()
                            || sample
                                .estimation_method
                                .as_deref()
                                .map_or(true, |value| value.trim().is_empty())))
                    || sample.freshness_limit_ms == Some(0)
                    || previous_sequence.is_some_and(|previous| sequence <= previous)
                    || previous_tick.is_some_and(|previous| {
                        sample.sampled_at.monotonic_ticks < previous
                    })
                {
                    return Err(EnvironmentalSeriesError::InvalidCheckpoint);
                }
                previous_sequence = Some(sequence);
                previous_tick = Some(sample.sampled_at.monotonic_ticks);
            }

            if streams.insert(stream.stream_id.clone(), stream).is_some() {
                return Err(EnvironmentalSeriesError::InvalidCheckpoint);
            }
        }

        Ok(Self {
            policy: checkpoint.policy,
            streams,
        })
    }

    pub fn stream_count(&self) -> usize {
        self.streams.len()
    }

    pub fn streams(&self) -> impl Iterator<Item = &EnvironmentalSeriesStream> {
        self.streams.values()
    }

    /// Estimate endpoint slope only when two samples share the same exact
    /// provider clock domain and have positive elapsed monotonic time.
    pub fn trends(&self) -> Vec<EnvironmentalTrend> {
        self.streams
            .values()
            .filter_map(|stream| {
                let first = stream.samples.front()?;
                let last = stream.samples.back()?;
                if stream.samples.len() < 2
                    || first.sampled_at.clock_domain != last.sampled_at.clock_domain
                {
                    return None;
                }
                let elapsed_ns = last
                    .sampled_at
                    .monotonic_ticks
                    .checked_sub(first.sampled_at.monotonic_ticks)?;
                if elapsed_ns == 0 {
                    return None;
                }
                let first_sequence = first.sampled_at.sequence?;
                let last_sequence = last.sampled_at.sequence?;
                let delta = last.value - first.value;
                let elapsed_seconds = elapsed_ns as f64 / 1_000_000_000.0;
                let rate_per_second = delta / elapsed_seconds;
                if !delta.is_finite() || !rate_per_second.is_finite() {
                    return None;
                }
                Some(EnvironmentalTrend {
                    stream_id: stream.stream_id.clone(),
                    provider_id: stream.provider_id.clone(),
                    metric: stream.metric,
                    scope: stream.scope,
                    device_id: stream.device_id.clone(),
                    clock_domain: stream.clock_domain.clone(),
                    unit: stream.unit,
                    sample_count: stream.samples.len(),
                    first_sequence,
                    last_sequence,
                    elapsed_ns,
                    delta,
                    rate_per_second,
                })
            })
            .collect()
    }
}

fn stream_key(observation: &MetricObservation<f64>, clock_domain: &str) -> String {
    stream_key_fields(
        &observation.provider_id,
        observation.metric,
        observation.scope,
        observation.device_id.as_deref(),
        clock_domain,
    )
}

fn stream_key_fields(
    provider_id: &str,
    metric: MetricKind,
    scope: MetricScope,
    device_id: Option<&str>,
    clock_domain: &str,
) -> String {
    let device = device_id.unwrap_or("");
    format!(
        "provider:{}:{}|metric:{:?}|scope:{:?}|device:{}:{}|clock:{}:{}",
        provider_id.len(),
        provider_id,
        metric,
        scope,
        device.len(),
        device,
        clock_domain.len(),
        clock_domain
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporal_evidence::TemporalObservationEvidence;
    use crate::temporal_regulation::TemporalAssessment;

    fn evidence(
        value: f64,
        ticks_ns: u128,
        sequence: u64,
        clock_domain: &str,
        assessment: TemporalAssessment,
        sequence_assessment: TemporalSequenceAssessment,
    ) -> TemporalObservationEvidence {
        let sampled_at = SampleTime {
            clock_domain: clock_domain.to_owned(),
            monotonic_ticks: ticks_ns,
            resolution_ns: Some(1),
            sequence: Some(sequence),
        };
        TemporalObservationEvidence {
            batch_captured_at: sampled_at.clone(),
            observation: MetricObservation {
                metric: MetricKind::CpuUtilization,
                value: Some(value),
                unit: MetricUnit::Fraction,
                status: ObservationStatus::Measured,
                provider_id: "linux-procfs-v1".to_owned(),
                device_id: None,
                scope: MetricScope::System,
                sampled_at: Some(sampled_at),
                confidence: Some(1.0),
                freshness_limit_ms: Some(1000),
                estimation_method: None,
            },
            temporal_assessment: assessment,
            sequence_assessment,
        }
    }

    fn snapshot(observations: Vec<TemporalObservationEvidence>) -> TemporalEvidenceSnapshot {
        TemporalEvidenceSnapshot {
            collected_at: SampleTime {
                clock_domain: "survey-marker".to_owned(),
                monotonic_ticks: 0,
                resolution_ns: Some(1),
                sequence: None,
            },
            provider_reports: Vec::new(),
            observations,
        }
    }

    fn series(capacity: usize) -> EnvironmentalSeries {
        EnvironmentalSeries::new(EnvironmentalSeriesPolicy {
            max_samples_per_stream: capacity,
        })
        .unwrap()
    }

    #[test]
    fn retains_bounded_samples_and_estimates_trend_inside_one_clock_domain() {
        let mut series = series(2);
        assert_eq!(
            series
                .ingest(&snapshot(vec![evidence(
                    0.1,
                    1_000_000_000,
                    1,
                    "boot-A",
                    TemporalAssessment::Fresh { age_ns: 1 },
                    TemporalSequenceAssessment::Qualified,
                )]))
                .accepted_samples,
            1
        );
        let receipt = series.ingest(&snapshot(vec![evidence(
            0.4,
            2_000_000_000,
            2,
            "boot-A",
            TemporalAssessment::Fresh { age_ns: 1 },
            TemporalSequenceAssessment::Qualified,
        )]));
        assert_eq!(receipt.accepted_samples, 1);
        assert_eq!(series.stream_count(), 1);
        let trends = series.trends();
        assert_eq!(trends.len(), 1);
        assert!((trends[0].rate_per_second - 0.3).abs() < 1e-9);

        let receipt = series.ingest(&snapshot(vec![evidence(
            0.6,
            3_000_000_000,
            3,
            "boot-A",
            TemporalAssessment::Fresh { age_ns: 1 },
            TemporalSequenceAssessment::Qualified,
        )]));
        assert_eq!(receipt.evicted_samples, 1);
        assert_eq!(series.streams().next().unwrap().samples.len(), 2);
    }

    #[test]
    fn never_combines_provider_clock_epochs() {
        let mut series = series(4);
        series.ingest(&snapshot(vec![evidence(
            0.1,
            1_000_000_000,
            1,
            "boot-A",
            TemporalAssessment::Fresh { age_ns: 1 },
            TemporalSequenceAssessment::Qualified,
        )]));
        series.ingest(&snapshot(vec![evidence(
            0.9,
            2_000_000_000,
            1,
            "boot-B",
            TemporalAssessment::Fresh { age_ns: 1 },
            TemporalSequenceAssessment::Qualified,
        )]));
        assert_eq!(series.stream_count(), 2);
        assert!(series.trends().is_empty());
    }

    #[test]
    fn stale_or_unqualified_samples_never_enter_the_series() {
        let mut series = series(4);
        let receipt = series.ingest(&snapshot(vec![
            evidence(
                0.8,
                1_000_000_000,
                1,
                "boot-A",
                TemporalAssessment::Stale {
                    age_ns: 2_000_000,
                    max_age_ns: 1_000_000,
                },
                TemporalSequenceAssessment::Qualified,
            ),
            evidence(
                0.5,
                2_000_000_000,
                2,
                "boot-A",
                TemporalAssessment::Fresh { age_ns: 1 },
                TemporalSequenceAssessment::NotAttemptedNoMatchingClockReference,
            ),
        ]));
        assert_eq!(receipt.rejected_not_fresh, 1);
        assert_eq!(receipt.rejected_unqualified, 1);
        assert_eq!(receipt.accepted_samples, 0);
        assert_eq!(series.stream_count(), 0);
    }

    #[test]
    fn rejects_sequence_regression_even_when_ticks_increase() {
        let mut series = series(4);
        series.ingest(&snapshot(vec![evidence(
            0.1,
            1_000_000_000,
            2,
            "boot-A",
            TemporalAssessment::Fresh { age_ns: 1 },
            TemporalSequenceAssessment::Qualified,
        )]));
        let receipt = series.ingest(&snapshot(vec![evidence(
            0.2,
            2_000_000_000,
            1,
            "boot-A",
            TemporalAssessment::Fresh { age_ns: 1 },
            TemporalSequenceAssessment::Qualified,
        )]));
        assert_eq!(receipt.rejected_out_of_order, 1);
        assert_eq!(series.streams().next().unwrap().samples.len(), 1);
    }

    #[test]
    fn rejects_unbounded_history_configuration() {
        assert_eq!(
            EnvironmentalSeries::new(EnvironmentalSeriesPolicy {
                max_samples_per_stream: MAX_ENVIRONMENTAL_SERIES_SAMPLES + 1,
            }),
            Err(EnvironmentalSeriesError::InvalidCapacity)
        );
    }

    #[test]
    fn checkpoint_round_trip_preserves_clock_freshness_and_estimation_provenance() {
        let mut series = series(8);
        let first = evidence(
            0.2,
            1_000_000_000,
            1,
            "boot-A",
            TemporalAssessment::Fresh { age_ns: 25 },
            TemporalSequenceAssessment::Qualified,
        );
        let mut second = evidence(
            0.4,
            2_000_000_000,
            2,
            "boot-A",
            TemporalAssessment::Fresh { age_ns: 50 },
            TemporalSequenceAssessment::Qualified,
        );
        second.observation.status = ObservationStatus::Estimated;
        second.observation.confidence = Some(0.85);
        second.observation.freshness_limit_ms = Some(750);
        second.observation.estimation_method = Some("bounded_rolling_mean".to_owned());

        let receipt = series.ingest(&snapshot(vec![first, second]));
        assert_eq!(receipt.accepted_samples, 2);

        let checkpoint = series.checkpoint();
        assert_eq!(checkpoint.schema_version, ENVIRONMENTAL_SERIES_CHECKPOINT_SCHEMA);
        let restored = EnvironmentalSeries::from_checkpoint(checkpoint.clone()).unwrap();
        assert_eq!(restored, series);
        assert_eq!(restored.trends(), series.trends());

        let restored_sample = &restored.streams().next().unwrap().samples[1];
        assert_eq!(restored_sample.freshness_limit_ms, Some(750));
        assert_eq!(
            restored_sample.estimation_method.as_deref(),
            Some("bounded_rolling_mean")
        );
        assert_eq!(restored_sample.temporal_age_ns, 50);
    }

    #[test]
    fn checkpoint_restore_rejects_schema_regression_and_sequence_replay() {
        let mut series = series(4);
        series.ingest(&snapshot(vec![evidence(
            0.1,
            1_000_000_000,
            1,
            "boot-A",
            TemporalAssessment::Fresh { age_ns: 1 },
            TemporalSequenceAssessment::Qualified,
        )]));
        series.ingest(&snapshot(vec![evidence(
            0.2,
            2_000_000_000,
            2,
            "boot-A",
            TemporalAssessment::Fresh { age_ns: 1 },
            TemporalSequenceAssessment::Qualified,
        )]));
        let checkpoint = series.checkpoint();

        let mut unsupported = checkpoint.clone();
        unsupported.schema_version = ENVIRONMENTAL_SERIES_CHECKPOINT_SCHEMA + 1;
        assert_eq!(
            EnvironmentalSeries::from_checkpoint(unsupported),
            Err(EnvironmentalSeriesError::UnsupportedCheckpointSchema)
        );

        let mut replayed = checkpoint;
        replayed.streams[0].samples[1].sampled_at.sequence = Some(1);
        assert_eq!(
            EnvironmentalSeries::from_checkpoint(replayed),
            Err(EnvironmentalSeriesError::InvalidCheckpoint)
        );
    }

    #[test]
    fn caps_distinct_provider_streams_and_preserves_a_bounded_checkpoint() {
        let mut series = series(2);
        let observations = (0..=MAX_ENVIRONMENTAL_SERIES_STREAMS)
            .map(|index| {
                let mut item = evidence(
                    0.5,
                    1_000_000_000,
                    1,
                    "boot-A",
                    TemporalAssessment::Fresh { age_ns: 1 },
                    TemporalSequenceAssessment::Qualified,
                );
                item.observation.provider_id = format!("provider-{index}");
                item
            })
            .collect();
        let receipt = series.ingest(&snapshot(observations));
        assert_eq!(receipt.accepted_samples, MAX_ENVIRONMENTAL_SERIES_STREAMS);
        assert_eq!(receipt.rejected_stream_capacity, 1);
        assert_eq!(series.stream_count(), MAX_ENVIRONMENTAL_SERIES_STREAMS);
        assert_eq!(
            EnvironmentalSeries::from_checkpoint(series.checkpoint()).unwrap(),
            series
        );
    }
}
