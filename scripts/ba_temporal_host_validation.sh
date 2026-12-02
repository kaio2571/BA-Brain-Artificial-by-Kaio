#!/usr/bin/env bash
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

repo_root="$(git rev-parse --show-toplevel)"
cd "$repo_root"

printf '\n========== BA TEMPORAL HOST VALIDATION ==========\n'
printf 'branch: '; git branch --show-current
printf 'commit: '; git rev-parse HEAD
printf 'kernel: '; uname -srmo
printf 'rustc: '; rustc --version
printf 'cargo: '; cargo --version

if [[ "$(uname -s)" != "Linux" ]]; then
    echo "ERROR: this validation requires Linux procfs and cgroup-v2."
    exit 2
fi

printf '\n========== READ-ONLY CLOCK IDENTITY ==========\n'
printf '/proc/uptime: '; cat /proc/uptime
printf 'boot_id: '; cat /proc/sys/kernel/random/boot_id
printf 'time_namespace: '; readlink /proc/self/ns/time

printf '\n========== READ-ONLY CGROUP V2 STATE ==========\n'
printf 'cgroup2 filesystem: '
if [[ -d /sys/fs/cgroup ]]; then
    stat -f -c '%T' /sys/fs/cgroup
else
    echo "not mounted at /sys/fs/cgroup"
fi
cgroup_path="$(awk -F: '$1 == "0" && $2 == "" { print $3; exit }' /proc/self/cgroup)"
printf 'process cgroup path: %s\n' "${cgroup_path:-unknown}"
if [[ -n "$cgroup_path" && "$cgroup_path" == /* && ! "$cgroup_path" =~ (^|/)\.\.(/|$) ]]; then
    cgroup_dir="/sys/fs/cgroup${cgroup_path}"
    for attribute in memory.current memory.max memory.high; do
        if [[ -r "$cgroup_dir/$attribute" ]]; then
            printf '%s: ' "$attribute"
            cat "$cgroup_dir/$attribute"
        else
            printf '%s: unavailable\n' "$attribute"
        fi
    done
else
    echo "cgroup path could not be resolved safely; no cgroup files were accessed."
fi

printf '\n========== BA CORE TESTS ON THIS HOST ==========\n'
cargo test --manifest-path "$repo_root/ba_core/Cargo.toml" --all-targets

printf '\n========== LIVE READ-ONLY PROVIDER PROBE ==========\n'
cargo run --manifest-path "$repo_root/ba_core/Cargo.toml" --release --example metabolic_probe

printf '\n========== FINAL REPOSITORY STATE ==========\n'
git status --short
echo "Validation completed. No cgroup, scheduler, firmware or hardware settings were written."
