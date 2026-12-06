// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Allocation-free, fail-closed identity assessment for a bounded inventory
//! of currently visible Block I/O parent devices and partition observations.
//!
//! This compares validated evidence within one firmware enumeration. It does
//! not create persistent device identity and never authorizes disk writes.

pub const MAX_DISK_CANDIDATES: usize = 64;
pub const MAX_PARTITION_CANDIDATES: usize = 256;
const ZERO_GUID: [u8; 16] = [0; 16];

/// Evidence state produced by the opt-in primary/backup GPT probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GptIdentityEvidence {
    /// No GPT probe was attempted, or the handle was not eligible for probing.
    NotProbed,
    /// A GPT probe ran but could not validate both copies consistently.
    Rejected,
    /// Both GPT copies validated and agreed on this Disk GUID.
    Validated { disk_guid: [u8; 16] },
}

/// One non-partition Block I/O candidate in the current firmware enumeration.
///
/// handle_index is a temporary ordinal used only to associate observations
/// during this invocation. It must never be persisted or treated as identity.
/// device_path_fingerprint is retained for diagnostics only and is never used
/// in identity, deduplication or authorization decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskIdentityCandidate {
    pub handle_index: u32,
    pub gpt: GptIdentityEvidence,
    pub device_path_fingerprint: Option<u64>,
}

/// Whether a partition handle was uniquely associated with a parent handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartitionParentEvidence {
    Unique(u32),
    Unresolved,
}

/// Result of comparing a partition Device Path GUID with the UniquePartitionGUID
/// values in a fully validated primary/backup GPT pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartitionGptCorrelation {
    Matched,
    Mismatched,
    NotChecked,
}

/// One logical-partition handle observation from the current firmware session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartitionIdentityCandidate {
    pub parent: PartitionParentEvidence,
    pub unique_partition_guid: Option<[u8; 16]>,
    pub gpt_correlation: PartitionGptCorrelation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityAssessmentStatus {
    GptNotProbed,
    GptRejected,
    InvalidEvidence,
    DuplicateDiskGuid {
        candidates: u32,
    },
    DuplicatePartitionGuid {
        occurrences: u32,
    },
    ConflictingPartitionEvidence {
        mismatches: u32,
    },
    InsufficientEvidence {
        unverified_disks: u32,
        unverified_partitions: u32,
    },
    /// Unique only among the disks supplied for this current inventory.
    UniqueInCurrentInventory,
    /// Disk GUID is unique and every attached partition correlation matches.
    CorroboratedInCurrentInventory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskIdentityAssessment {
    pub handle_index: u32,
    pub status: IdentityAssessmentStatus,
    pub same_disk_guid_candidates: u32,
    pub unverified_disk_candidates: u32,
    pub attached_partition_candidates: u32,
    pub matched_partition_candidates: u32,
    pub unverified_partition_candidates: u32,
    /// Partition handles whose parent could not be uniquely established.
    pub unresolved_partition_candidates: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityAssessmentError {
    TooManyDiskCandidates,
    TooManyPartitionCandidates,
    DiskCandidateNotFound,
    DuplicateHandleIndex,
}

/// Assess one disk against the complete bounded set of currently visible disks
/// and partition observations.
///
/// Comparisons use exact raw EFI_GUID byte values. The function is allocation
/// free and bounded by MAX_DISK_CANDIDATES and MAX_PARTITION_CANDIDATES.
/// It is evidence-only: no result grants authority to format, partition or
/// write any device.
pub fn assess_disk_identity(
    handle_index: u32,
    disks: &[DiskIdentityCandidate],
    partitions: &[PartitionIdentityCandidate],
) -> Result<DiskIdentityAssessment, IdentityAssessmentError> {
    if disks.len() > MAX_DISK_CANDIDATES {
        return Err(IdentityAssessmentError::TooManyDiskCandidates);
    }
    if partitions.len() > MAX_PARTITION_CANDIDATES {
        return Err(IdentityAssessmentError::TooManyPartitionCandidates);
    }

    let mut target: Option<DiskIdentityCandidate> = None;
    let mut target_count = 0_u32;

    for disk in disks {
        let same_handle_count = disks
            .iter()
            .filter(|candidate| candidate.handle_index == disk.handle_index)
            .count();
        if same_handle_count > 1 {
            return Err(IdentityAssessmentError::DuplicateHandleIndex);
        }

        if disk.handle_index == handle_index {
            target = Some(*disk);
            target_count = target_count.saturating_add(1);
        }
    }

    if target_count == 0 {
        return Err(IdentityAssessmentError::DiskCandidateNotFound);
    }
    if target_count != 1 {
        return Err(IdentityAssessmentError::DuplicateHandleIndex);
    }

    let candidate = target.expect("target count was checked");
    let unverified_disk_candidates = count_unvalidated_disks(disks);
    let unresolved_partition_candidates = count_unresolved_partitions(partitions);
    let disk_guid = match candidate.gpt {
        GptIdentityEvidence::NotProbed => {
            return Ok(empty_assessment(
                handle_index,
                IdentityAssessmentStatus::GptNotProbed,
                unresolved_partition_candidates,
                unverified_disk_candidates,
            ));
        }
        GptIdentityEvidence::Rejected => {
            return Ok(empty_assessment(
                handle_index,
                IdentityAssessmentStatus::GptRejected,
                unresolved_partition_candidates,
                unverified_disk_candidates,
            ));
        }
        GptIdentityEvidence::Validated { disk_guid } => disk_guid,
    };

    if disk_guid == ZERO_GUID {
        return Ok(empty_assessment(
            handle_index,
            IdentityAssessmentStatus::InvalidEvidence,
            unresolved_partition_candidates,
            unverified_disk_candidates,
        ));
    }

    let same_disk_guid_candidates = disks
        .iter()
        .filter(|disk| {
            matches!(
                disk.gpt,
                GptIdentityEvidence::Validated { disk_guid: other } if other == disk_guid
            )
        })
        .count() as u32;

    let attached_partition_candidates = count_attached_partitions(handle_index, partitions);

    if same_disk_guid_candidates > 1 {
        return Ok(DiskIdentityAssessment {
            handle_index,
            status: IdentityAssessmentStatus::DuplicateDiskGuid {
                candidates: same_disk_guid_candidates,
            },
            same_disk_guid_candidates,
            unverified_disk_candidates,
            attached_partition_candidates,
            matched_partition_candidates: 0,
            unverified_partition_candidates: attached_partition_candidates
                .saturating_add(unresolved_partition_candidates),
            unresolved_partition_candidates,
        });
    }

    let mut matched_partition_candidates = 0_u32;
    let mut unverified_partition_candidates = 0_u32;
    let mut mismatches = 0_u32;
    let mut invalid_evidence = false;
    let mut duplicate_partition_occurrences = 0_u32;

    for partition in partitions {
        if partition.parent != PartitionParentEvidence::Unique(handle_index) {
            continue;
        }

        match partition.unique_partition_guid {
            Some(guid) if guid == ZERO_GUID => invalid_evidence = true,
            Some(guid) => {
                let occurrences = partitions
                    .iter()
                    .filter(|other| other.unique_partition_guid == Some(guid))
                    .count() as u32;
                if occurrences > 1 {
                    duplicate_partition_occurrences =
                        duplicate_partition_occurrences.max(occurrences);
                }
            }
            None => invalid_evidence = true,
        }

        match partition.gpt_correlation {
            PartitionGptCorrelation::Matched => {
                if partition.unique_partition_guid.is_some() {
                    matched_partition_candidates = matched_partition_candidates.saturating_add(1);
                } else {
                    invalid_evidence = true;
                }
            }
            PartitionGptCorrelation::Mismatched => {
                mismatches = mismatches.saturating_add(1);
            }
            PartitionGptCorrelation::NotChecked => {
                unverified_partition_candidates = unverified_partition_candidates.saturating_add(1);
            }
        }
    }

    let status = if invalid_evidence {
        IdentityAssessmentStatus::InvalidEvidence
    } else if duplicate_partition_occurrences > 1 {
        IdentityAssessmentStatus::DuplicatePartitionGuid {
            occurrences: duplicate_partition_occurrences,
        }
    } else if mismatches > 0 {
        IdentityAssessmentStatus::ConflictingPartitionEvidence { mismatches }
    } else if unverified_disk_candidates > 0
        || unverified_partition_candidates > 0
        || unresolved_partition_candidates > 0
    {
        IdentityAssessmentStatus::InsufficientEvidence {
            unverified_disks: unverified_disk_candidates,
            unverified_partitions: unverified_partition_candidates
                .saturating_add(unresolved_partition_candidates),
        }
    } else if attached_partition_candidates > 0
        && matched_partition_candidates == attached_partition_candidates
    {
        IdentityAssessmentStatus::CorroboratedInCurrentInventory
    } else {
        IdentityAssessmentStatus::UniqueInCurrentInventory
    };

    Ok(DiskIdentityAssessment {
        handle_index,
        status,
        same_disk_guid_candidates,
        unverified_disk_candidates,
        attached_partition_candidates,
        matched_partition_candidates,
        unverified_partition_candidates: unverified_partition_candidates
            .saturating_add(unresolved_partition_candidates),
        unresolved_partition_candidates,
    })
}

fn count_attached_partitions(handle_index: u32, partitions: &[PartitionIdentityCandidate]) -> u32 {
    partitions
        .iter()
        .filter(|partition| partition.parent == PartitionParentEvidence::Unique(handle_index))
        .count() as u32
}

fn count_unvalidated_disks(disks: &[DiskIdentityCandidate]) -> u32 {
    disks
        .iter()
        .filter(|disk| !matches!(disk.gpt, GptIdentityEvidence::Validated { .. }))
        .count() as u32
}

fn count_unresolved_partitions(partitions: &[PartitionIdentityCandidate]) -> u32 {
    partitions
        .iter()
        .filter(|partition| partition.parent == PartitionParentEvidence::Unresolved)
        .count() as u32
}

fn empty_assessment(
    handle_index: u32,
    status: IdentityAssessmentStatus,
    unresolved_partition_candidates: u32,
    unverified_disk_candidates: u32,
) -> DiskIdentityAssessment {
    DiskIdentityAssessment {
        handle_index,
        status,
        same_disk_guid_candidates: 0,
        unverified_disk_candidates,
        attached_partition_candidates: 0,
        matched_partition_candidates: 0,
        unverified_partition_candidates: unresolved_partition_candidates,
        unresolved_partition_candidates,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    fn disk(index: u32, guid: [u8; 16], fingerprint: u64) -> DiskIdentityCandidate {
        DiskIdentityCandidate {
            handle_index: index,
            gpt: GptIdentityEvidence::Validated { disk_guid: guid },
            device_path_fingerprint: Some(fingerprint),
        }
    }

    fn partition(
        parent: u32,
        guid: [u8; 16],
        correlation: PartitionGptCorrelation,
    ) -> PartitionIdentityCandidate {
        PartitionIdentityCandidate {
            parent: PartitionParentEvidence::Unique(parent),
            unique_partition_guid: Some(guid),
            gpt_correlation: correlation,
        }
    }

    #[test]
    fn unique_disk_guid_is_only_current_inventory_evidence() {
        let disks = [disk(0, [0x11; 16], 0xaaaa)];
        let assessment = assess_disk_identity(0, &disks, &[]).unwrap();
        assert_eq!(
            assessment.status,
            IdentityAssessmentStatus::UniqueInCurrentInventory
        );
        assert_eq!(assessment.same_disk_guid_candidates, 1);
    }

    #[test]
    fn duplicate_disk_guid_marks_every_clone_ambiguous() {
        let disks = [disk(0, [0x11; 16], 1), disk(1, [0x11; 16], 2)];

        for handle in 0..=1 {
            let assessment = assess_disk_identity(handle, &disks, &[]).unwrap();
            assert_eq!(
                assessment.status,
                IdentityAssessmentStatus::DuplicateDiskGuid { candidates: 2 }
            );
        }
    }

    #[test]
    fn duplicate_partition_guid_across_different_disks_is_ambiguous() {
        let disks = [disk(0, [0x11; 16], 1), disk(1, [0x22; 16], 2)];
        let partitions = [
            partition(0, [0xaa; 16], PartitionGptCorrelation::Matched),
            partition(1, [0xaa; 16], PartitionGptCorrelation::Matched),
        ];

        assert_eq!(
            assess_disk_identity(0, &disks, &partitions).unwrap().status,
            IdentityAssessmentStatus::DuplicatePartitionGuid { occurrences: 2 }
        );
        assert_eq!(
            assess_disk_identity(1, &disks, &partitions).unwrap().status,
            IdentityAssessmentStatus::DuplicatePartitionGuid { occurrences: 2 }
        );
    }

    #[test]
    fn conflicting_partition_path_guid_fails_closed() {
        let disks = [disk(0, [0x11; 16], 1)];
        let partitions = [partition(
            0,
            [0xaa; 16],
            PartitionGptCorrelation::Mismatched,
        )];

        assert_eq!(
            assess_disk_identity(0, &disks, &partitions).unwrap().status,
            IdentityAssessmentStatus::ConflictingPartitionEvidence { mismatches: 1 }
        );
    }

    #[test]
    fn one_unchecked_partition_prevents_corroborated_status() {
        let disks = [disk(0, [0x11; 16], 1)];
        let partitions = [
            partition(0, [0xaa; 16], PartitionGptCorrelation::Matched),
            partition(0, [0xbb; 16], PartitionGptCorrelation::NotChecked),
        ];

        assert_eq!(
            assess_disk_identity(0, &disks, &partitions).unwrap().status,
            IdentityAssessmentStatus::InsufficientEvidence {
                unverified_disks: 0,
                unverified_partitions: 1
            }
        );
    }

    #[test]
    fn all_attached_partition_guids_must_match_for_corroboration() {
        let disks = [disk(0, [0x11; 16], 1)];
        let partitions = [
            partition(0, [0xaa; 16], PartitionGptCorrelation::Matched),
            partition(0, [0xbb; 16], PartitionGptCorrelation::Matched),
        ];
        let assessment = assess_disk_identity(0, &disks, &partitions).unwrap();
        assert_eq!(
            assessment.status,
            IdentityAssessmentStatus::CorroboratedInCurrentInventory
        );
        assert_eq!(assessment.matched_partition_candidates, 2);
    }

    #[test]
    fn unresolved_partition_is_not_silently_attached_to_a_disk() {
        let disks = [disk(0, [0x11; 16], 1)];
        let partitions = [PartitionIdentityCandidate {
            parent: PartitionParentEvidence::Unresolved,
            unique_partition_guid: Some([0xaa; 16]),
            gpt_correlation: PartitionGptCorrelation::NotChecked,
        }];

        assert_eq!(
            assess_disk_identity(0, &disks, &partitions).unwrap().status,
            IdentityAssessmentStatus::InsufficientEvidence {
                unverified_disks: 0,
                unverified_partitions: 1
            }
        );
    }

    #[test]
    fn unprobed_and_rejected_gpt_are_not_misreported_as_unique() {
        let unprobed = [DiskIdentityCandidate {
            handle_index: 0,
            gpt: GptIdentityEvidence::NotProbed,
            device_path_fingerprint: None,
        }];
        let rejected = [DiskIdentityCandidate {
            handle_index: 1,
            gpt: GptIdentityEvidence::Rejected,
            device_path_fingerprint: None,
        }];

        assert_eq!(
            assess_disk_identity(0, &unprobed, &[]).unwrap().status,
            IdentityAssessmentStatus::GptNotProbed
        );
        assert_eq!(
            assess_disk_identity(1, &rejected, &[]).unwrap().status,
            IdentityAssessmentStatus::GptRejected
        );
    }

    #[test]
    fn unvalidated_sibling_disk_prevents_unique_identity_claim() {
        let disks = [
            disk(0, [0x11; 16], 1),
            DiskIdentityCandidate {
                handle_index: 1,
                gpt: GptIdentityEvidence::NotProbed,
                device_path_fingerprint: None,
            },
        ];

        assert_eq!(
            assess_disk_identity(0, &disks, &[]).unwrap().status,
            IdentityAssessmentStatus::InsufficientEvidence {
                unverified_disks: 1,
                unverified_partitions: 0
            }
        );
    }

    #[test]
    fn identical_device_path_fingerprints_do_not_define_identity() {
        let disks = [disk(0, [0x11; 16], 0xdead), disk(1, [0x22; 16], 0xdead)];
        assert_eq!(
            assess_disk_identity(0, &disks, &[]).unwrap().status,
            IdentityAssessmentStatus::UniqueInCurrentInventory
        );
        assert_eq!(
            assess_disk_identity(1, &disks, &[]).unwrap().status,
            IdentityAssessmentStatus::UniqueInCurrentInventory
        );
    }

    #[test]
    fn zero_disk_or_partition_guid_is_invalid_evidence() {
        let disks = [disk(0, [0; 16], 1)];
        assert_eq!(
            assess_disk_identity(0, &disks, &[]).unwrap().status,
            IdentityAssessmentStatus::InvalidEvidence
        );

        let disks = [disk(0, [0x11; 16], 1)];
        let partitions = [PartitionIdentityCandidate {
            parent: PartitionParentEvidence::Unique(0),
            unique_partition_guid: Some([0; 16]),
            gpt_correlation: PartitionGptCorrelation::Matched,
        }];
        assert_eq!(
            assess_disk_identity(0, &disks, &partitions).unwrap().status,
            IdentityAssessmentStatus::InvalidEvidence
        );
    }

    #[test]
    fn duplicate_handle_indices_are_rejected() {
        let disks = [disk(0, [0x11; 16], 1), disk(0, [0x22; 16], 2)];
        assert_eq!(
            assess_disk_identity(0, &disks, &[]),
            Err(IdentityAssessmentError::DuplicateHandleIndex)
        );
    }

    #[test]
    fn missing_disk_and_oversized_inventories_fail_explicitly() {
        let disks = [disk(0, [0x11; 16], 1)];
        assert_eq!(
            assess_disk_identity(9, &disks, &[]),
            Err(IdentityAssessmentError::DiskCandidateNotFound)
        );

        let too_many_disks = vec![disk(0, [0x11; 16], 1); MAX_DISK_CANDIDATES + 1];
        assert_eq!(
            assess_disk_identity(0, &too_many_disks, &[]),
            Err(IdentityAssessmentError::TooManyDiskCandidates)
        );

        let too_many_partitions = vec![
            partition(0, [0xaa; 16], PartitionGptCorrelation::Matched);
            MAX_PARTITION_CANDIDATES + 1
        ];
        assert_eq!(
            assess_disk_identity(0, &disks, &too_many_partitions),
            Err(IdentityAssessmentError::TooManyPartitionCandidates)
        );
    }
}
