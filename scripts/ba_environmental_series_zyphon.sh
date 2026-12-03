#!/usr/bin/env bash
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
#
# Pin origin/main, build/test the three owning crates, then perform a sequential
# read-only Linux EnvironmentalSeries capture on the current host. The only
# application-data write is a new private Archive/Journal directory under
# ~/.local/state/ba. The directory is preserved for audit.

set -Eeuo pipefail

main() {
    ROOT="$(git rev-parse --show-toplevel 2>/dev/null)" || {
        echo "ERROR: execute this script from inside the BA repository." >&2
        return 2
    }

    umask 077
    mkdir -p "$HOME/Downloads"
    STAMP="$(date +%Y%m%d-%H%M%S)"
    LOG="$HOME/Downloads/ba-environmental-series-zyphon-$STAMP.log"
    STATE_PARENT="$HOME/.local/state/ba"

    SAMPLES="${1:-6}"
    INTERVAL_MS="${2:-250}"
    FRESHNESS_MS="${3:-3000}"
    MAX_SAMPLES="${4:-64}"

    if [[ $# -gt 4 ]]; then
        echo "usage: bash scripts/ba_environmental_series_zyphon.sh [sample-count] [interval-ms] [freshness-ms] [max-samples-per-stream]" >&2
        return 2
    fi

    if (
        set -Eeuo pipefail

        WORK_PARENT="$(mktemp -d /tmp/ba-env-series-parent.XXXXXX)"
        WORKTREE="$WORK_PARENT/worktree"
        cleanup_worktree() {
            if [[ -n "$WORKTREE" && -d "$WORKTREE" ]]; then
                git -C "$ROOT" worktree remove --force "$WORKTREE" >/dev/null 2>&1 || true
            fi
            if [[ -n "$WORK_PARENT" && -d "$WORK_PARENT" ]]; then
                rm -rf -- "$WORK_PARENT"
            fi
        }
        trap cleanup_worktree 0

        echo "=== BA ENVIRONMENTAL SERIES — ZYPHON ==="
        echo "started_at=$(date --iso-8601=seconds)"
        echo "root=$ROOT"
        echo "sample_count=$SAMPLES"
        echo "interval_ms=$INTERVAL_MS"
        echo "freshness_ms=$FRESHNESS_MS"
        echo "max_samples_per_stream=$MAX_SAMPLES"

        echo "=== FETCH AND PIN ORIGIN/MAIN ==="
        git -C "$ROOT" fetch --no-tags origin refs/heads/main:refs/remotes/origin/main
        SHA="$(git -C "$ROOT" rev-parse refs/remotes/origin/main)"
        echo "origin_main_sha=$SHA"
        git -C "$ROOT" cat-file -e "$SHA:ba-kba-bridge/examples/environmental_series_capture_probe.rs"
        git -C "$ROOT" cat-file -e "$SHA:scripts/ba_environmental_series_zyphon.sh"

        echo "=== CREATE ISOLATED DETACHED WORKTREE ==="
        git -C "$ROOT" worktree add --detach "$WORKTREE" "$SHA"
        cd "$WORKTREE"

        export CARGO_TARGET_DIR="$HOME/.cache/ba-environmental-series-target"
        export CARGO_BUILD_JOBS=2
        mkdir -p "$CARGO_TARGET_DIR"

        echo "=== VALIDATE K.BA ==="
        cargo test --manifest-path kba/Cargo.toml --all-targets

        echo "=== VALIDATE BA CORE ==="
        cargo test --manifest-path ba_core/Cargo.toml --all-targets

        echo "=== VALIDATE BRIDGE ==="
        cargo test --manifest-path ba-kba-bridge/Cargo.toml --all-targets

        echo "=== PREPARE PRIVATE JOURNAL ==="
        mkdir -p "$STATE_PARENT"
        JOURNAL_DIR="$(mktemp -d "$STATE_PARENT/environmental-series-zyphon-$STAMP.XXXXXX")"
        echo "journal_directory=$JOURNAL_DIR"
        stat -c 'journal_mode=%a' "$JOURNAL_DIR"

        SNAPSHOT_ID="environment-series-$STAMP"
        ORGANISM_ID="ba-zyphon"

        echo "=== BUILD AND RUN SEQUENTIAL CAPTURE ==="
        cargo run --manifest-path ba-kba-bridge/Cargo.toml --release --example environmental_series_capture_probe -- \
            "$SAMPLES" "$INTERVAL_MS" "$FRESHNESS_MS" "$MAX_SAMPLES" \
            "$JOURNAL_DIR" "$SNAPSHOT_ID" "$ORGANISM_ID" "$SHA"

        echo "=== HOST VALIDATION SUMMARY ==="
        echo "validated_sha=$SHA"
        echo "journal_directory=$JOURNAL_DIR"
        echo "journal_preserved=true"
        echo "host_resource_mutations=none"
        echo "execution_ledger_intent_created=false"
        echo "component_executor_invoked=false"
        echo "RESULT: PASS"
    ) >"$LOG" 2>&1; then
        RC=0
    else
        RC=$?
    fi

    echo "RESULT_CODE=$RC"
    echo "LOG=$LOG"
    tail -n 18 "$LOG"
    return "$RC"
}

main "$@"
