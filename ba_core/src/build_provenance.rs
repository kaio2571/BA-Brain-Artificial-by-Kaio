// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Build-time source identity for provenance-sensitive BA Core operations.
//!
//! The revision is embedded only when the relevant BA Core source tree is clean
//! and Git can identify the checked-out commit. It is not a cryptographic
//! attestation and must not be treated as a signature or supply-chain proof.

/// Return the full Git commit embedded by build.rs for a clean BA Core source tree.
///
/// Returns None for source archives, unavailable Git metadata, invalid revisions,
/// or builds where BA Core source files were modified or untracked.
pub fn compiled_source_revision() -> Option<&'static str> {
    let revision = option_env!("BA_BUILD_SOURCE_REVISION")?;
    if is_full_commit_sha(revision) {
        Some(revision)
    } else {
        None
    }
}

fn is_full_commit_sha(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_revision_is_unknown_or_a_full_git_commit() {
        if let Some(revision) = compiled_source_revision() {
            assert!(is_full_commit_sha(revision));
        }
    }

    #[test]
    fn full_commit_validation_rejects_short_or_non_hex_values() {
        assert!(is_full_commit_sha(
            "0123456789abcdef0123456789abcdef01234567"
        ));
        assert!(!is_full_commit_sha("0123456789abcdef"));
        assert!(!is_full_commit_sha(
            "0123456789abcdef0123456789abcdef0123456g"
        ));
        assert!(!is_full_commit_sha("unknown"));
    }
}
