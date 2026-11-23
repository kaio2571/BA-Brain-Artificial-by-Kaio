// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git_output(repository: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repository)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    String::from_utf8(output.stdout)
        .ok()
        .map(|value| value.trim().to_owned())
}

fn valid_commit_sha(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn emit_git_inputs(repository: &Path) {
    for git_path in ["HEAD", "index", "packed-refs"] {
        if let Some(path) = git_output(repository, &["rev-parse", "--git-path", git_path]) {
            let path = PathBuf::from(path);
            let path = if path.is_absolute() {
                path
            } else {
                repository.join(path)
            };
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }

    if let Some(reference) = git_output(repository, &["symbolic-ref", "--quiet", "HEAD"]) {
        if let Some(path) = git_output(repository, &["rev-parse", "--git-path", &reference]) {
            let path = PathBuf::from(path);
            let path = if path.is_absolute() {
                path
            } else {
                repository.join(path)
            };
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=examples");

    let manifest_dir = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").expect("Cargo provides CARGO_MANIFEST_DIR"),
    );

    let Some(repository_root) =
        git_output(&manifest_dir, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
    else {
        println!("cargo:rustc-env=BA_BUILD_SOURCE_REVISION=unknown");
        return;
    };

    emit_git_inputs(&repository_root);

    let package_relative = manifest_dir
        .strip_prefix(&repository_root)
        .unwrap_or(Path::new("ba_core"));
    let package_relative = package_relative.to_string_lossy();

    let mut status_args = vec!["status", "--porcelain=v1", "--untracked-files=all", "--"];
    let source_paths = [
        format!("{package_relative}/Cargo.toml"),
        format!("{package_relative}/build.rs"),
        format!("{package_relative}/src"),
        format!("{package_relative}/examples"),
    ];
    status_args.extend(source_paths.iter().map(String::as_str));

    let source_is_dirty = match git_output(&repository_root, &status_args) {
        Some(status) => !status.is_empty(),
        None => true,
    };

    let revision = git_output(&repository_root, &["rev-parse", "--verify", "HEAD"])
        .filter(|value| valid_commit_sha(value));

    if source_is_dirty {
        println!("cargo:rustc-env=BA_BUILD_SOURCE_REVISION=unknown");
        println!(
            "cargo:warning=BA source tree is modified; compiled source revision is unavailable"
        );
    } else if let Some(revision) = revision {
        println!("cargo:rustc-env=BA_BUILD_SOURCE_REVISION={revision}");
    } else {
        println!("cargo:rustc-env=BA_BUILD_SOURCE_REVISION=unknown");
        println!("cargo:warning=Git source revision is unavailable; execution-cost shadow matching is disabled");
    }
}
