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
use crate::temporal_evidence::TemporalSequenceAssessment;
use crate::temporal_evidence::{TemporalEvidenceSnapshot, TemporalObservationEvidence};
use crate::temporal_regulation::TemporalAssessment;
use std::collections::{BTreeMap, VecDeque};

pub const MAX_ENVIRONMENTAL_SERIES_SAMPLES: usize = 4096;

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
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalSeriesSample {
    pub sampled_at: SampleTime,
    pub value: f64,
    pub unit: MetricUnit,
    pub status: ObservationStatus,
    pub confidence: Option<f32>,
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

            if stream.unit != observation.unit
                || stream.clock_domain != sampled_at.clock_domain
                || stream.samples.back().is_some_and(|previous| {
                    let previous_sequence = previous.sampled_at.sequence.unwrap_or(0);
                    sequence <= previous_sequence
                        || sampled_at.monotonic_ticks < previous.sampled_at.monotonic_ticks
                })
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
    let device = observation.device_id.as_deref().unwrap_or("");
    format!(
        "provider:{}:{}|metric:{:?}|scope:{:?}|device:{}:{}|clock:{}:{}",
        observation.provider_id.len(),
        observation.provider_id,
        observation.metric,
        observation.scope,
        device.len(),
        device,
        clock_domain.len(),
        clock_domain
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporal_evidence::{TemporalEvidenceSnapshot, TemporalSequenceAssessment};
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
}
