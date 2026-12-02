// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Lightweight aggregation of independent read-only body telemetry providers.
//!
//! A failed sensor/provider never erases successful observations from other
//! providers. The survey preserves provenance and per-provider status instead
//! of collapsing the body into a single health score.

use crate::hardware_telemetry::{
    BodyTelemetryProvider, MetricObservation, ProviderError, SampleTime, TelemetryBatch,
    TelemetryError,
};
use std::collections::BTreeSet;
use std::sync::OnceLock;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderStatus {
    Available,
    Unsupported,
    PermissionDenied,
    TemporarilyUnavailable,
    Faulted,
    InvalidResponse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderReport {
    pub provider_id: String,
    pub status: ProviderStatus,
    pub metrics_reported: usize,
    pub error: Option<ProviderError>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BodySnapshot {
    /// Survey-level clock. Individual provider timestamps remain authoritative
    /// for rate calculations and may use different clock domains.
    pub collected_at: SampleTime,
    pub providers: Vec<ProviderReport>,
    pub batches: Vec<TelemetryBatch>,
}

impl BodySnapshot {
    /// Iterate through all observations without discarding provider provenance.
    pub fn observations(&self) -> impl Iterator<Item = &MetricObservation<f64>> {
        self.batches
            .iter()
            .flat_map(|batch| batch.observations.iter())
    }

    pub fn provider_report(&self, provider_id: &str) -> Option<&ProviderReport> {
        self.providers
            .iter()
            .find(|report| report.provider_id == provider_id)
    }
}

/// Stateless, synchronous survey coordinator. It does not schedule, mutate or
/// retain hardware state; providers own their own calibration/baselines.
pub struct BodySurvey;

impl BodySurvey {
    pub fn collect(providers: &[&dyn BodyTelemetryProvider]) -> BodySnapshot {
        let mut reports = Vec::with_capacity(providers.len());
        let mut batches = Vec::with_capacity(providers.len());
        let mut seen_provider_ids = BTreeSet::new();

        for provider in providers {
            let provider_id = provider.provider_id().to_owned();
            if provider_id.trim().is_empty() || !seen_provider_ids.insert(provider_id.clone()) {
                reports.push(invalid_report(
                    provider_id,
                    TelemetryError::InvalidValue("empty_or_duplicate_provider_id"),
                ));
                continue;
            }

            let capabilities = provider.capabilities();
            if capabilities.provider_id != provider_id {
                reports.push(invalid_report(
                    provider_id,
                    TelemetryError::ProviderMismatch,
                ));
                continue;
            }
            if let Err(error) = capabilities.validate() {
                reports.push(invalid_report(provider_id, error));
                continue;
            }

            match provider.snapshot() {
                Ok(batch) => {
                    if batch.provider_id != provider_id {
                        reports.push(invalid_report(
                            provider_id,
                            TelemetryError::ProviderMismatch,
                        ));
                        continue;
                    }
                    if let Err(error) = batch.validate() {
                        reports.push(invalid_report(provider_id, error));
                        continue;
                    }
                    if batch.observations.iter().any(|observation| {
                        !capabilities.supported_metrics.contains(&observation.metric)
                            || !capabilities.supported_scopes.contains(&observation.scope)
                    }) {
                        reports.push(invalid_report(
                            provider_id,
                            TelemetryError::InvalidValue("undeclared_provider_capability"),
                        ));
                        continue;
                    }

                    let metrics_reported = batch.observations.len();
                    reports.push(ProviderReport {
                        provider_id,
                        status: ProviderStatus::Available,
                        metrics_reported,
                        error: None,
                    });
                    batches.push(batch);
                }
                Err(error) => reports.push(report_from_error(provider_id, error)),
            }
        }

        BodySnapshot {
            collected_at: monotonic_sample_time(),
            providers: reports,
            batches,
        }
    }
}

fn invalid_report(provider_id: String, error: TelemetryError) -> ProviderReport {
    ProviderReport {
        provider_id,
        status: ProviderStatus::InvalidResponse,
        metrics_reported: 0,
        error: Some(ProviderError::InvalidResponse(error)),
    }
}

fn report_from_error(provider_id: String, error: ProviderError) -> ProviderReport {
    let status = match &error {
        ProviderError::UnsupportedRequest => ProviderStatus::Unsupported,
        ProviderError::PermissionDenied => ProviderStatus::PermissionDenied,
        ProviderError::TemporarilyUnavailable => ProviderStatus::TemporarilyUnavailable,
        ProviderError::Faulted => ProviderStatus::Faulted,
        ProviderError::InvalidResponse(_) => ProviderStatus::InvalidResponse,
    };
    ProviderReport {
        provider_id,
        status,
        metrics_reported: 0,
        error: Some(error),
    }
}

fn monotonic_sample_time() -> SampleTime {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);
    SampleTime {
        clock_domain: "ba-body-survey-monotonic".to_owned(),
        monotonic_ticks: origin.elapsed().as_nanos(),
        resolution_ns: None,
        sequence: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware_telemetry::{
        MetricKind, MetricObservation, MetricScope, MetricUnit, ObservationStatus,
        ProviderCapabilities,
    };

    struct MockProvider {
        id: String,
        capabilities: ProviderCapabilities,
        result: Result<TelemetryBatch, ProviderError>,
    }

    impl BodyTelemetryProvider for MockProvider {
        fn provider_id(&self) -> &str {
            &self.id
        }

        fn capabilities(&self) -> &ProviderCapabilities {
            &self.capabilities
        }

        fn snapshot(&self) -> Result<TelemetryBatch, ProviderError> {
            self.result.clone()
        }
    }

    fn provider(id: &str, metric: MetricKind, scope: MetricScope, value: f64) -> MockProvider {
        let capabilities = ProviderCapabilities {
            provider_id: id.to_owned(),
            supported_metrics: vec![metric],
            supported_scopes: vec![scope],
            requires_elevated_permissions: false,
            minimum_interval_ms: None,
            query_only: true,
        };
        let sample_time = SampleTime {
            clock_domain: format!("{id}-clock"),
            monotonic_ticks: 100,
            resolution_ns: None,
            sequence: None,
        };
        let observation = MetricObservation {
            metric,
            value: Some(value),
            unit: metric.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: id.to_owned(),
            device_id: None,
            scope,
            sampled_at: Some(sample_time.clone()),
            confidence: None,
            freshness_limit_ms: None,
            estimation_method: None,
        };
        MockProvider {
            id: id.to_owned(),
            capabilities,
            result: Ok(TelemetryBatch {
                provider_id: id.to_owned(),
                captured_at: sample_time,
                observations: vec![observation],
            }),
        }
    }

    #[test]
    fn aggregates_successful_providers_without_losing_provenance() {
        let cpu = provider(
            "cpu-provider",
            MetricKind::CpuUtilization,
            MetricScope::System,
            0.4,
        );
        let ram = provider(
            "ram-provider",
            MetricKind::MemoryCapacity,
            MetricScope::MemoryDomain,
            16_000_000_000.0,
        );
        let survey = BodySurvey::collect(&[&cpu, &ram]);

        assert_eq!(survey.batches.len(), 2);
        assert_eq!(survey.providers.len(), 2);
        assert_eq!(survey.observations().count(), 2);
        assert_eq!(
            survey.provider_report("cpu-provider").unwrap().status,
            ProviderStatus::Available
        );
        assert_eq!(
            survey
                .provider_report("ram-provider")
                .unwrap()
                .metrics_reported,
            1
        );
    }

    #[test]
    fn one_unavailable_provider_does_not_erase_other_observations() {
        let cpu = provider(
            "cpu-provider",
            MetricKind::CpuUtilization,
            MetricScope::System,
            0.4,
        );
        let unavailable = MockProvider {
            id: "gpu-provider".to_owned(),
            capabilities: ProviderCapabilities {
                provider_id: "gpu-provider".to_owned(),
                supported_metrics: vec![MetricKind::GpuUtilization],
                supported_scopes: vec![MetricScope::Device],
                requires_elevated_permissions: false,
                minimum_interval_ms: None,
                query_only: true,
            },
            result: Err(ProviderError::PermissionDenied),
        };
        let survey = BodySurvey::collect(&[&cpu, &unavailable]);

        assert_eq!(survey.batches.len(), 1);
        assert_eq!(survey.observations().count(), 1);
        assert_eq!(
            survey.provider_report("gpu-provider").unwrap().status,
            ProviderStatus::PermissionDenied
        );
    }

    #[test]
    fn capability_identity_mismatch_blocks_the_provider() {
        let mut mismatched = provider(
            "cpu-provider",
            MetricKind::CpuUtilization,
            MetricScope::System,
            0.4,
        );
        mismatched.capabilities.provider_id = "other-provider".to_owned();
        let survey = BodySurvey::collect(&[&mismatched]);

        assert!(survey.batches.is_empty());
        assert_eq!(survey.providers[0].status, ProviderStatus::InvalidResponse);
    }

    #[test]
    fn malformed_batch_is_rejected_without_affecting_other_providers() {
        let good = provider(
            "good-provider",
            MetricKind::CpuUtilization,
            MetricScope::System,
            0.4,
        );
        let mut bad = provider(
            "bad-provider",
            MetricKind::GpuUtilization,
            MetricScope::Device,
            0.5,
        );
        bad.result.as_mut().unwrap().observations[0].unit = MetricUnit::Bytes;
        let survey = BodySurvey::collect(&[&good, &bad]);

        assert_eq!(survey.batches.len(), 1);
        assert_eq!(
            survey.provider_report("bad-provider").unwrap().status,
            ProviderStatus::InvalidResponse
        );
    }

    #[test]
    fn undeclared_metric_or_scope_is_rejected() {
        let mut mismatched = provider(
            "cpu-provider",
            MetricKind::CpuUtilization,
            MetricScope::System,
            0.4,
        );
        let observation = &mut mismatched.result.as_mut().unwrap().observations[0];
        observation.metric = MetricKind::MemoryCapacity;
        observation.unit = MetricUnit::Bytes;
        observation.scope = MetricScope::MemoryDomain;
        let survey = BodySurvey::collect(&[&mismatched]);

        assert!(survey.batches.is_empty());
        assert_eq!(survey.providers[0].status, ProviderStatus::InvalidResponse);
    }

    #[test]
    fn duplicate_provider_ids_are_not_silently_merged() {
        let first = provider(
            "same-provider",
            MetricKind::CpuUtilization,
            MetricScope::System,
            0.4,
        );
        let second = provider(
            "same-provider",
            MetricKind::CpuUtilization,
            MetricScope::System,
            0.6,
        );
        let survey = BodySurvey::collect(&[&first, &second]);

        assert_eq!(survey.batches.len(), 1);
        assert_eq!(survey.providers[1].status, ProviderStatus::InvalidResponse);
    }

    #[test]
    fn unsupported_provider_is_reported_without_fabricating_a_measurement() {
        let unsupported = MockProvider {
            id: "unsupported-provider".to_owned(),
            capabilities: ProviderCapabilities {
                provider_id: "unsupported-provider".to_owned(),
                supported_metrics: vec![MetricKind::GpuTemperature],
                supported_scopes: vec![MetricScope::Device],
                requires_elevated_permissions: false,
                minimum_interval_ms: None,
                query_only: true,
            },
            result: Err(ProviderError::UnsupportedRequest),
        };
        let survey = BodySurvey::collect(&[&unsupported]);

        assert!(survey.batches.is_empty());
        assert_eq!(survey.providers[0].status, ProviderStatus::Unsupported);
        assert_eq!(survey.observations().count(), 0);
    }
}
