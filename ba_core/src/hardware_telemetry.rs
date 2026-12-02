// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Typed, provenance-preserving hardware telemetry contracts for Brain Artificial (BA).
//!
//! This module defines observations and read-only provider boundaries. It does not
//! probe hardware, access operating-system sensors, schedule work, or change devices.

use std::collections::BTreeSet;

/// A physical or operational quantity. Values are never compared across units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MetricUnit {
    Fraction,
    Bytes,
    BytesPerSecond,
    Milliseconds,
    Megahertz,
    Celsius,
    Watts,
    Joules,
    /// Number of CPU cores consumed on average over a measured interval.
    /// Values greater than one are valid on multicore hosts.
    Cores,
}

/// A normalized metric understood by the body model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MetricKind {
    CpuUtilization,
    CpuFrequency,
    MemoryUsed,
    MemoryCapacity,
    MemoryAvailable,
    MemoryFree,
    ProcessMemoryResident,
    CgroupMemoryCurrent,
    CgroupMemoryLimit,
    CgroupMemoryHigh,
    CgroupSwapCurrent,
    CgroupSwapLimit,
    SystemMemoryPressureSome,
    SystemMemoryPressureFull,
    CgroupMemoryPressureSome,
    CgroupMemoryPressureFull,
    CgroupCpuCoresUsed,
    MemoryBandwidth,
    GpuUtilization,
    GpuMemoryUsed,
    GpuMemoryCapacity,
    GpuTemperature,
    DeviceTemperature,
    GpuPower,
    StorageReadBandwidth,
    StorageWriteBandwidth,
    StorageLatency,
    InterconnectBandwidth,
    InterconnectUtilization,
    QueueWait,
    ExecutionTime,
    TransferTime,
    SynchronizationTime,
}

impl MetricKind {
    pub const fn expected_unit(self) -> MetricUnit {
        match self {
            Self::CpuUtilization
            | Self::GpuUtilization
            | Self::InterconnectUtilization
            | Self::SystemMemoryPressureSome
            | Self::SystemMemoryPressureFull
            | Self::CgroupMemoryPressureSome
            | Self::CgroupMemoryPressureFull => MetricUnit::Fraction,
            Self::CpuFrequency => MetricUnit::Megahertz,
            Self::CgroupCpuCoresUsed => MetricUnit::Cores,
            Self::MemoryUsed
            | Self::MemoryCapacity
            | Self::MemoryAvailable
            | Self::MemoryFree
            | Self::ProcessMemoryResident
            | Self::CgroupMemoryCurrent
            | Self::CgroupMemoryLimit
            | Self::CgroupMemoryHigh
            | Self::CgroupSwapCurrent
            | Self::CgroupSwapLimit
            | Self::GpuMemoryUsed
            | Self::GpuMemoryCapacity => MetricUnit::Bytes,
            Self::MemoryBandwidth
            | Self::StorageReadBandwidth
            | Self::StorageWriteBandwidth
            | Self::InterconnectBandwidth => MetricUnit::BytesPerSecond,
            Self::GpuTemperature | Self::DeviceTemperature => MetricUnit::Celsius,
            Self::GpuPower => MetricUnit::Watts,
            Self::StorageLatency
            | Self::QueueWait
            | Self::ExecutionTime
            | Self::TransferTime
            | Self::SynchronizationTime => MetricUnit::Milliseconds,
        }
    }
}

/// Describes how much of the computer a measurement represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MetricScope {
    System,
    Process,
    Device,
    ComputeEngine,
    MemoryDomain,
    Cgroup,
    StorageDevice,
    InterconnectLink,
}

/// The epistemic state of an observation. Missing data is never a numeric zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObservationStatus {
    Measured,
    Estimated,
    Unsupported,
    PermissionDenied,
    Faulted,
    Stale,
    TemporarilyUnavailable,
    /// The queried resource has no configured finite limit.
    Unbounded,
}

/// Monotonic timestamp whose ticks are nanoseconds and are meaningful only inside its clock domain.
///
/// `resolution_ns` describes the clock's resolution; it does not define the tick unit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SampleTime {
    pub clock_domain: String,
    pub monotonic_ticks: u128,
    pub resolution_ns: Option<u64>,
    /// Provider-owned monotonically increasing sample sequence, when available.
    pub sequence: Option<u64>,
}

impl SampleTime {
    pub fn validate(&self) -> Result<(), TelemetryError> {
        if self.clock_domain.trim().is_empty() {
            return Err(TelemetryError::InvalidValue("clock_domain"));
        }
        if self.resolution_ns == Some(0) {
            return Err(TelemetryError::InvalidValue("resolution_ns"));
        }
        if self.sequence == Some(0) {
            return Err(TelemetryError::InvalidValue("sequence"));
        }
        Ok(())
    }
}

/// A single typed observation with source, scope, time and confidence metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct MetricObservation<T> {
    pub metric: MetricKind,
    pub value: Option<T>,
    pub unit: MetricUnit,
    pub status: ObservationStatus,
    pub provider_id: String,
    pub device_id: Option<String>,
    pub scope: MetricScope,
    pub sampled_at: Option<SampleTime>,
    pub confidence: Option<f32>,
    pub freshness_limit_ms: Option<u64>,
    /// Required for estimated values; describes the estimation method.
    pub estimation_method: Option<String>,
}

impl<T> MetricObservation<T> {
    pub fn validate(&self) -> Result<(), TelemetryError> {
        if self.provider_id.trim().is_empty() {
            return Err(TelemetryError::InvalidValue("provider_id"));
        }
        if self
            .device_id
            .as_ref()
            .is_some_and(|id| id.trim().is_empty())
        {
            return Err(TelemetryError::InvalidValue("device_id"));
        }
        if self.unit != self.metric.expected_unit() {
            return Err(TelemetryError::UnitMismatch {
                metric: self.metric,
                expected: self.metric.expected_unit(),
                actual: self.unit,
            });
        }
        if self.freshness_limit_ms == Some(0) {
            return Err(TelemetryError::InvalidValue("freshness_limit_ms"));
        }
        if let Some(confidence) = self.confidence {
            if !confidence.is_finite() || !(0.0..=1.0).contains(&confidence) {
                return Err(TelemetryError::InvalidValue("confidence"));
            }
        }
        if let Some(sample_time) = &self.sampled_at {
            sample_time.validate()?;
        }

        match self.status {
            ObservationStatus::Measured => {
                if self.value.is_none() || self.sampled_at.is_none() {
                    return Err(TelemetryError::MissingRequiredField(
                        "measured_value_or_time",
                    ));
                }
            }
            ObservationStatus::Estimated => {
                if self.value.is_none() || self.sampled_at.is_none() {
                    return Err(TelemetryError::MissingRequiredField(
                        "estimated_value_or_time",
                    ));
                }
                if self.confidence.is_none()
                    || self
                        .estimation_method
                        .as_ref()
                        .map_or(true, |method| method.trim().is_empty())
                {
                    return Err(TelemetryError::MissingRequiredField(
                        "estimated_confidence_or_method",
                    ));
                }
            }
            ObservationStatus::Unsupported
            | ObservationStatus::PermissionDenied
            | ObservationStatus::TemporarilyUnavailable
            | ObservationStatus::Unbounded => {
                if self.value.is_some() {
                    return Err(TelemetryError::UnexpectedValueForUnavailableMetric);
                }
            }
            ObservationStatus::Faulted => {
                if self.value.is_some() {
                    return Err(TelemetryError::UnexpectedValueForFaultedMetric);
                }
            }
            ObservationStatus::Stale => {
                if self.sampled_at.is_none() {
                    return Err(TelemetryError::MissingRequiredField("stale_sample_time"));
                }
            }
        }
        Ok(())
    }
}

impl MetricObservation<f64> {
    /// Validate numeric domains for normalized fractions and physical quantities.
    pub fn validate_numeric_value(&self) -> Result<(), TelemetryError> {
        if let Some(value) = self.value {
            if !value.is_finite() {
                return Err(TelemetryError::InvalidValue("metric_value"));
            }
            if self.unit == MetricUnit::Fraction && !(0.0..=1.0).contains(&value) {
                return Err(TelemetryError::InvalidValue("fraction_value"));
            }
            if self.unit != MetricUnit::Celsius && value < 0.0 {
                return Err(TelemetryError::InvalidValue("negative_physical_value"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TelemetryError {
    InvalidValue(&'static str),
    UnitMismatch {
        metric: MetricKind,
        expected: MetricUnit,
        actual: MetricUnit,
    },
    MissingRequiredField(&'static str),
    UnexpectedValueForUnavailableMetric,
    UnexpectedValueForFaultedMetric,
    EmptyBatch,
    ProviderMismatch,
    DuplicateObservation(MetricKind),
    EmptyCapabilities,
    DuplicateCapability(MetricKind),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TelemetryBatch {
    pub provider_id: String,
    pub captured_at: SampleTime,
    pub observations: Vec<MetricObservation<f64>>,
}

impl TelemetryBatch {
    /// Validate provenance, observation semantics and duplicate metric/device/scope tuples.
    pub fn validate(&self) -> Result<(), TelemetryError> {
        if self.provider_id.trim().is_empty() {
            return Err(TelemetryError::InvalidValue("batch_provider_id"));
        }
        self.captured_at.validate()?;
        if self.observations.is_empty() {
            return Err(TelemetryError::EmptyBatch);
        }

        let mut keys = BTreeSet::new();
        for observation in &self.observations {
            observation.validate()?;
            observation.validate_numeric_value()?;
            if observation.provider_id != self.provider_id {
                return Err(TelemetryError::ProviderMismatch);
            }
            let key = (
                observation.metric,
                observation.device_id.as_deref().unwrap_or(""),
                observation.scope,
            );
            if !keys.insert(key) {
                return Err(TelemetryError::DuplicateObservation(observation.metric));
            }
        }
        Ok(())
    }
}

/// Declared observation capabilities; it does not imply that every metric is available now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderCapabilities {
    pub provider_id: String,
    pub supported_metrics: Vec<MetricKind>,
    pub supported_scopes: Vec<MetricScope>,
    pub requires_elevated_permissions: bool,
    /// Minimum safe polling interval declared by the provider, if known.
    pub minimum_interval_ms: Option<u64>,
    /// True only when the adapter surface exposed to BA is query-only.
    pub query_only: bool,
}

impl ProviderCapabilities {
    pub fn validate(&self) -> Result<(), TelemetryError> {
        if self.provider_id.trim().is_empty()
            || self.supported_metrics.is_empty()
            || self.supported_scopes.is_empty()
            || self.minimum_interval_ms == Some(0)
        {
            return Err(TelemetryError::EmptyCapabilities);
        }
        if !self.query_only {
            return Err(TelemetryError::InvalidValue("provider_must_be_query_only"));
        }
        let mut metrics = BTreeSet::new();
        for metric in &self.supported_metrics {
            if !metrics.insert(*metric) {
                return Err(TelemetryError::DuplicateCapability(*metric));
            }
        }
        let mut scopes = BTreeSet::new();
        for scope in &self.supported_scopes {
            if !scopes.insert(*scope) {
                return Err(TelemetryError::InvalidValue("duplicate_scope"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderError {
    UnsupportedRequest,
    PermissionDenied,
    TemporarilyUnavailable,
    Faulted,
    InvalidResponse(TelemetryError),
}

/// Hardware adapters implement only a read-only snapshot boundary.
pub trait BodyTelemetryProvider {
    fn provider_id(&self) -> &str;
    fn capabilities(&self) -> &ProviderCapabilities;
    fn snapshot(&self) -> Result<TelemetryBatch, ProviderError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time() -> SampleTime {
        SampleTime {
            clock_domain: "linux-monotonic".to_owned(),
            monotonic_ticks: 42,
            resolution_ns: Some(1),
            sequence: None,
        }
    }

    fn measured(metric: MetricKind, value: f64) -> MetricObservation<f64> {
        MetricObservation {
            metric,
            value: Some(value),
            unit: metric.expected_unit(),
            status: ObservationStatus::Measured,
            provider_id: "fixture".to_owned(),
            device_id: Some("gpu-0".to_owned()),
            scope: MetricScope::Device,
            sampled_at: Some(time()),
            confidence: None,
            freshness_limit_ms: Some(1_000),
            estimation_method: None,
        }
    }

    #[test]
    fn sample_sequence_must_be_positive_when_present() {
        let mut timestamp = time();
        timestamp.sequence = Some(1);
        assert!(timestamp.validate().is_ok());
        timestamp.sequence = Some(0);
        assert_eq!(
            timestamp.validate(),
            Err(TelemetryError::InvalidValue("sequence"))
        );
    }

    #[test]
    fn measured_observation_requires_value_and_timestamp() {
        let mut observation = measured(MetricKind::GpuUtilization, 0.75);
        assert!(observation.validate().is_ok());
        observation.sampled_at = None;
        assert_eq!(
            observation.validate(),
            Err(TelemetryError::MissingRequiredField(
                "measured_value_or_time"
            ))
        );
    }

    #[test]
    fn unavailable_sensor_is_not_encoded_as_zero() {
        let mut observation = measured(MetricKind::GpuTemperature, 0.0);
        observation.value = None;
        observation.status = ObservationStatus::Unsupported;
        observation.sampled_at = None;
        assert!(observation.validate().is_ok());
        observation.value = Some(0.0);
        assert_eq!(
            observation.validate(),
            Err(TelemetryError::UnexpectedValueForUnavailableMetric)
        );
    }

    #[test]
    fn permission_denied_and_faulted_sensors_remain_explicit_states() {
        for status in [
            ObservationStatus::PermissionDenied,
            ObservationStatus::Faulted,
        ] {
            let mut observation = measured(MetricKind::GpuPower, 0.0);
            observation.status = status;
            observation.value = None;
            observation.sampled_at = None;
            assert!(observation.validate().is_ok());
            observation.value = Some(0.0);
            let expected = if status == ObservationStatus::Faulted {
                TelemetryError::UnexpectedValueForFaultedMetric
            } else {
                TelemetryError::UnexpectedValueForUnavailableMetric
            };
            assert_eq!(observation.validate(), Err(expected));
        }
    }

    #[test]
    fn batch_rejects_non_finite_and_out_of_range_sensor_values() {
        let mut batch = TelemetryBatch {
            provider_id: "fixture".to_owned(),
            captured_at: time(),
            observations: vec![measured(MetricKind::GpuUtilization, f64::NAN)],
        };
        assert_eq!(
            batch.validate(),
            Err(TelemetryError::InvalidValue("metric_value"))
        );
        batch.observations[0].value = Some(1.5);
        assert_eq!(
            batch.validate(),
            Err(TelemetryError::InvalidValue("fraction_value"))
        );
    }

    #[test]
    fn estimated_value_requires_confidence_and_method() {
        let mut observation = measured(MetricKind::MemoryBandwidth, 10_000.0);
        observation.status = ObservationStatus::Estimated;
        observation.confidence = Some(0.8);
        observation.estimation_method = Some("counter-delta".to_owned());
        assert!(observation.validate().is_ok());
        observation.confidence = None;
        assert_eq!(
            observation.validate(),
            Err(TelemetryError::MissingRequiredField(
                "estimated_confidence_or_method"
            ))
        );
    }

    #[test]
    fn confidence_and_units_are_validated() {
        let mut observation = measured(MetricKind::CpuUtilization, 0.5);
        observation.confidence = Some(1.1);
        assert_eq!(
            observation.validate(),
            Err(TelemetryError::InvalidValue("confidence"))
        );
        observation.confidence = None;
        observation.unit = MetricUnit::Bytes;
        assert!(matches!(
            observation.validate(),
            Err(TelemetryError::UnitMismatch { .. })
        ));
    }

    #[test]
    fn numeric_values_reject_nan_negative_counters_and_invalid_fractions() {
        let mut observation = measured(MetricKind::GpuUtilization, 0.5);
        assert!(observation.validate_numeric_value().is_ok());
        observation.value = Some(1.1);
        assert_eq!(
            observation.validate_numeric_value(),
            Err(TelemetryError::InvalidValue("fraction_value"))
        );
        observation.metric = MetricKind::GpuMemoryUsed;
        observation.unit = MetricUnit::Bytes;
        observation.value = Some(-1.0);
        assert_eq!(
            observation.validate_numeric_value(),
            Err(TelemetryError::InvalidValue("negative_physical_value"))
        );
        observation.value = Some(f64::NAN);
        assert_eq!(
            observation.validate_numeric_value(),
            Err(TelemetryError::InvalidValue("metric_value"))
        );
    }

    #[test]
    fn stale_values_keep_their_timestamp_but_are_not_fresh() {
        let mut observation = measured(MetricKind::StorageLatency, 3.0);
        observation.status = ObservationStatus::Stale;
        assert!(observation.validate().is_ok());
        observation.sampled_at = None;
        assert_eq!(
            observation.validate(),
            Err(TelemetryError::MissingRequiredField("stale_sample_time"))
        );
    }

    #[test]
    fn clock_domains_must_be_named_and_resolution_nonzero() {
        let mut sample_time = time();
        sample_time.clock_domain.clear();
        assert_eq!(
            sample_time.validate(),
            Err(TelemetryError::InvalidValue("clock_domain"))
        );
        sample_time.clock_domain = "clock-a".to_owned();
        sample_time.resolution_ns = Some(0);
        assert_eq!(
            sample_time.validate(),
            Err(TelemetryError::InvalidValue("resolution_ns"))
        );
    }

    #[test]
    fn batch_rejects_mixed_providers_and_duplicate_observations() {
        let batch = TelemetryBatch {
            provider_id: "fixture".to_owned(),
            captured_at: time(),
            observations: vec![
                measured(MetricKind::GpuUtilization, 0.5),
                measured(MetricKind::GpuUtilization, 0.6),
            ],
        };
        assert_eq!(
            batch.validate(),
            Err(TelemetryError::DuplicateObservation(
                MetricKind::GpuUtilization
            ))
        );

        let mut mixed = batch;
        mixed.observations.truncate(1);
        mixed.observations[0].provider_id = "other".to_owned();
        assert_eq!(mixed.validate(), Err(TelemetryError::ProviderMismatch));
    }

    #[test]
    fn capabilities_must_be_query_only_and_unique() {
        let mut capabilities = ProviderCapabilities {
            provider_id: "fixture".to_owned(),
            supported_metrics: vec![MetricKind::CpuUtilization],
            supported_scopes: vec![MetricScope::System],
            requires_elevated_permissions: false,
            minimum_interval_ms: Some(100),
            query_only: true,
        };
        assert!(capabilities.validate().is_ok());
        capabilities.query_only = false;
        assert_eq!(
            capabilities.validate(),
            Err(TelemetryError::InvalidValue("provider_must_be_query_only"))
        );
    }

    #[test]
    fn provider_capability_is_not_a_guarantee_of_a_current_reading() {
        let capabilities = ProviderCapabilities {
            provider_id: "fixture".to_owned(),
            supported_metrics: vec![MetricKind::GpuTemperature],
            supported_scopes: vec![MetricScope::Device],
            requires_elevated_permissions: false,
            minimum_interval_ms: Some(1_000),
            query_only: true,
        };
        assert!(capabilities.validate().is_ok());
        let mut reading = measured(MetricKind::GpuTemperature, 0.0);
        reading.value = None;
        reading.status = ObservationStatus::TemporarilyUnavailable;
        reading.sampled_at = None;
        assert!(reading.validate().is_ok());
    }
}
