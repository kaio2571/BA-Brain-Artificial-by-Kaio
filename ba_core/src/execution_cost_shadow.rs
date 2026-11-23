// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only bridge between exact execution-cost evidence and synthetic placement assessments.
//!
//! This module is intentionally a shadow observer. Whole-host RAPL measurements are
//! not attributed to individual CPU/GPU placements, and no historical profile changes
//! placement inputs, candidate scores, ordering, or hardware behavior.

use std::collections::BTreeSet;

use crate::body_awareness::DeviceKind;
use crate::body_simulation::PlacementAssessment;
use crate::execution_cost::{
    CostEstimateSummary, CostProfileCatalog, CostProfileError, HostFingerprint, WorkloadSpec,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowEvidenceStatus {
    ExactMatch,
    NoExactMatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowPolicy {
    ObservationOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnergyScopeBoundary {
    /// Package and nested-core values cover the host CPU package; neither is a
    /// measurement attributable to one simulated device placement.
    WholeHostRaplNotDeviceAttributed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowExecutionCostReport {
    pub requested_host: HostFingerprint,
    pub requested_workload: WorkloadSpec,
    pub requested_source_revision: String,
    pub evidence_status: ShadowEvidenceStatus,
    /// Package and nested-core summaries remain separate. No combined energy is exposed.
    pub reference_cost: Option<CostEstimateSummary>,
    /// Candidate assessments are copied without recalculation or re-ranking.
    pub placement_assessments: Vec<PlacementAssessment>,
    pub energy_scope_boundary: EnergyScopeBoundary,
    pub policy: ShadowPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShadowEvaluationError {
    BuildRevisionUnavailable,
    InvalidHost(CostProfileError),
    InvalidWorkload(CostProfileError),
    InvalidSourceRevision,
    DuplicatePlacement(u32),
    InvalidPlacement(u32, &'static str),
    InvalidReferenceProfile(CostProfileError),
}

/// Attach an exact historical cost reference to placement results without using it
/// to score or rank devices.
///
/// The supplied revision is caller-selected and is not independently verified
/// against the compiled binary. Use evaluate_compiled_execution_cost_shadow for
/// the stronger current-build path; retain this function for explicit historical
/// or externally attested revision queries.
///
/// A match requires the full host fingerprint, complete workload specification and
/// exact source revision. A miss remains explicit; there is no interpolation,
/// nearest-profile fallback or cross-host extrapolation.
///
/// This function does not compare device-level synthetic energy with whole-host RAPL
/// energy. Those measurements have incompatible attribution scopes.
pub fn evaluate_execution_cost_shadow(
    catalog: &CostProfileCatalog,
    host: &HostFingerprint,
    workload: WorkloadSpec,
    source_revision: &str,
    placements: &[PlacementAssessment],
) -> Result<ShadowExecutionCostReport, ShadowEvaluationError> {
    host.validate()
        .map_err(ShadowEvaluationError::InvalidHost)?;
    workload
        .validate()
        .map_err(ShadowEvaluationError::InvalidWorkload)?;

    if source_revision.len() != 40
        || !source_revision
            .chars()
            .all(|value| value.is_ascii_hexdigit())
    {
        return Err(ShadowEvaluationError::InvalidSourceRevision);
    }

    let mut placement_ids = BTreeSet::new();
    for placement in placements {
        if !placement_ids.insert(placement.device_id) {
            return Err(ShadowEvaluationError::DuplicatePlacement(
                placement.device_id,
            ));
        }

        let latency_components = [
            placement.queue_wait_ms,
            placement.input_transfer_ms,
            placement.execution_ms,
            placement.output_transfer_ms,
            placement.synchronization_ms,
            placement.total_latency_ms,
        ];
        if latency_components
            .iter()
            .any(|value| !value.is_finite() || *value < 0.0)
        {
            return Err(ShadowEvaluationError::InvalidPlacement(
                placement.device_id,
                "latency",
            ));
        }
        if !placement.energy_mj.is_finite() || placement.energy_mj < 0.0 {
            return Err(ShadowEvaluationError::InvalidPlacement(
                placement.device_id,
                "energy_mj",
            ));
        }
        if !valid_fraction(placement.quality_fraction)
            || !valid_fraction(placement.reliability_fraction)
        {
            return Err(ShadowEvaluationError::InvalidPlacement(
                placement.device_id,
                "quality_or_reliability",
            ));
        }
        if placement.feasible == placement.block.is_some() {
            return Err(ShadowEvaluationError::InvalidPlacement(
                placement.device_id,
                "feasibility_block",
            ));
        }
        if !matches!(placement.kind, DeviceKind::Cpu | DeviceKind::Gpu) {
            return Err(ShadowEvaluationError::InvalidPlacement(
                placement.device_id,
                "compute_device_kind",
            ));
        }
    }

    let reference_cost = catalog
        .find_exact(host, workload, source_revision)
        .map(|profile| profile.summarize())
        .transpose()
        .map_err(ShadowEvaluationError::InvalidReferenceProfile)?;

    let evidence_status = if reference_cost.is_some() {
        ShadowEvidenceStatus::ExactMatch
    } else {
        ShadowEvidenceStatus::NoExactMatch
    };

    Ok(ShadowExecutionCostReport {
        requested_host: host.clone(),
        requested_workload: workload,
        requested_source_revision: source_revision.to_owned(),
        evidence_status,
        reference_cost,
        placement_assessments: placements.to_vec(),
        energy_scope_boundary: EnergyScopeBoundary::WholeHostRaplNotDeviceAttributed,
        policy: ShadowPolicy::ObservationOnly,
    })
}

/// Evaluate the shadow bridge using the source revision embedded in this binary.
///
/// This is the preferred entry point for observations of the currently running
/// build. It refuses to claim a source revision when build.rs detected a dirty
/// BA Core source tree or Git metadata was unavailable.
pub fn evaluate_compiled_execution_cost_shadow(
    catalog: &CostProfileCatalog,
    host: &HostFingerprint,
    workload: WorkloadSpec,
    placements: &[PlacementAssessment],
) -> Result<ShadowExecutionCostReport, ShadowEvaluationError> {
    let source_revision = crate::build_provenance::compiled_source_revision()
        .ok_or(ShadowEvaluationError::BuildRevisionUnavailable)?;

    evaluate_execution_cost_shadow(catalog, host, workload, source_revision, placements)
}

fn valid_fraction(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body_simulation::{PlacementAssessment, PlacementBlock};
    use crate::execution_cost::target_host_reference_matrix;

    fn placement_assessments() -> Vec<PlacementAssessment> {
        vec![
            PlacementAssessment {
                device_id: 1,
                kind: DeviceKind::Cpu,
                feasible: true,
                block: None,
                queue_wait_ms: 0.2,
                input_transfer_ms: 0.1,
                execution_ms: 2.0,
                output_transfer_ms: 0.1,
                synchronization_ms: 0.1,
                total_latency_ms: 2.5,
                energy_mj: 12.0,
                quality_fraction: 0.99,
                reliability_fraction: 0.995,
            },
            PlacementAssessment {
                device_id: 2,
                kind: DeviceKind::Gpu,
                feasible: false,
                block: Some(PlacementBlock::InsufficientMemory),
                queue_wait_ms: 0.1,
                input_transfer_ms: 0.4,
                execution_ms: 0.8,
                output_transfer_ms: 0.2,
                synchronization_ms: 0.2,
                total_latency_ms: 1.7,
                energy_mj: 8.0,
                quality_fraction: 0.99,
                reliability_fraction: 0.99,
            },
        ]
    }

    #[test]
    fn exact_match_attaches_reference_without_changing_placement_assessments() {
        let catalog = target_host_reference_matrix().unwrap();
        let profile = &catalog.profiles()[0];
        let placements = placement_assessments();
        let expected_summary = profile.summarize().unwrap();

        let report = evaluate_execution_cost_shadow(
            &catalog,
            &profile.host,
            profile.workload,
            &profile.source_revision,
            &placements,
        )
        .unwrap();

        assert_eq!(report.evidence_status, ShadowEvidenceStatus::ExactMatch);
        assert_eq!(report.reference_cost, Some(expected_summary));
        assert_eq!(report.placement_assessments, placements);
        assert_eq!(
            report.energy_scope_boundary,
            EnergyScopeBoundary::WholeHostRaplNotDeviceAttributed
        );
        assert_eq!(report.policy, ShadowPolicy::ObservationOnly);

        let reference = report.reference_cost.unwrap();
        assert!(reference.package.mean_incremental_energy_j > 0.0);
        assert!(reference.nested_core.mean_incremental_energy_j > 0.0);
        assert_ne!(reference.package, reference.nested_core);
    }

    #[test]
    fn source_revision_mismatch_returns_no_reference_without_fallback() {
        let catalog = target_host_reference_matrix().unwrap();
        let profile = &catalog.profiles()[0];
        let placements = placement_assessments();

        let report = evaluate_execution_cost_shadow(
            &catalog,
            &profile.host,
            profile.workload,
            "0000000000000000000000000000000000000000",
            &placements,
        )
        .unwrap();

        assert_eq!(report.evidence_status, ShadowEvidenceStatus::NoExactMatch);
        assert!(report.reference_cost.is_none());
        assert_eq!(report.placement_assessments, placements);
        assert_eq!(report.policy, ShadowPolicy::ObservationOnly);
    }

    #[test]
    fn host_and_workload_mismatches_return_no_exact_reference() {
        let catalog = target_host_reference_matrix().unwrap();
        let profile = &catalog.profiles()[0];
        let placements = placement_assessments();

        let mut different_host = profile.host.clone();
        different_host.logical_threads += 1;
        let host_report = evaluate_execution_cost_shadow(
            &catalog,
            &different_host,
            profile.workload,
            &profile.source_revision,
            &placements,
        )
        .unwrap();
        assert_eq!(
            host_report.evidence_status,
            ShadowEvidenceStatus::NoExactMatch
        );

        let mut different_workload = profile.workload;
        different_workload.iterations += 1;
        let workload_report = evaluate_execution_cost_shadow(
            &catalog,
            &profile.host,
            different_workload,
            &profile.source_revision,
            &placements,
        )
        .unwrap();
        assert_eq!(
            workload_report.evidence_status,
            ShadowEvidenceStatus::NoExactMatch
        );
    }

    #[test]
    fn every_embedded_profile_can_be_resolved_only_by_its_exact_identity() {
        let catalog = target_host_reference_matrix().unwrap();

        for profile in catalog.profiles() {
            let report = evaluate_execution_cost_shadow(
                &catalog,
                &profile.host,
                profile.workload,
                &profile.source_revision,
                &[],
            )
            .unwrap();
            assert_eq!(report.evidence_status, ShadowEvidenceStatus::ExactMatch);
            assert_eq!(report.reference_cost, Some(profile.summarize().unwrap()));
        }
    }

    #[test]
    fn compiled_revision_path_uses_only_embedded_build_identity() {
        let catalog = target_host_reference_matrix().unwrap();
        let profile = &catalog.profiles()[0];
        let placements = placement_assessments();

        match crate::build_provenance::compiled_source_revision() {
            Some(revision) => {
                let report = evaluate_compiled_execution_cost_shadow(
                    &catalog,
                    &profile.host,
                    profile.workload,
                    &placements,
                )
                .unwrap();

                assert_eq!(report.requested_source_revision, revision);
                assert_eq!(
                    report.evidence_status,
                    if catalog
                        .find_exact(&profile.host, profile.workload, revision)
                        .is_some()
                    {
                        ShadowEvidenceStatus::ExactMatch
                    } else {
                        ShadowEvidenceStatus::NoExactMatch
                    }
                );
                assert_eq!(report.placement_assessments, placements);
            }
            None => assert_eq!(
                evaluate_compiled_execution_cost_shadow(
                    &catalog,
                    &profile.host,
                    profile.workload,
                    &placements,
                ),
                Err(ShadowEvaluationError::BuildRevisionUnavailable)
            ),
        }
    }

    #[test]
    fn invalid_source_revision_is_rejected() {
        let catalog = target_host_reference_matrix().unwrap();
        let profile = &catalog.profiles()[0];

        assert_eq!(
            evaluate_execution_cost_shadow(
                &catalog,
                &profile.host,
                profile.workload,
                "not-a-commit",
                &placement_assessments(),
            ),
            Err(ShadowEvaluationError::InvalidSourceRevision)
        );
    }

    #[test]
    fn duplicate_or_invalid_placement_assessments_are_rejected() {
        let catalog = target_host_reference_matrix().unwrap();
        let profile = &catalog.profiles()[0];

        let mut duplicate = placement_assessments();
        duplicate[1].device_id = duplicate[0].device_id;
        assert_eq!(
            evaluate_execution_cost_shadow(
                &catalog,
                &profile.host,
                profile.workload,
                &profile.source_revision,
                &duplicate,
            ),
            Err(ShadowEvaluationError::DuplicatePlacement(1))
        );

        let mut invalid_energy = placement_assessments();
        invalid_energy[0].energy_mj = f64::NAN;
        assert_eq!(
            evaluate_execution_cost_shadow(
                &catalog,
                &profile.host,
                profile.workload,
                &profile.source_revision,
                &invalid_energy,
            ),
            Err(ShadowEvaluationError::InvalidPlacement(1, "energy_mj"))
        );
    }
}
