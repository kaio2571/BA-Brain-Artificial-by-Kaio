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
    if ! mkdir -p "$HOME/Downloads"; then
        echo "ERROR [BA-ENV-SERIES/logging]: não foi possível preparar ~/Downloads." >&2
        return 2
    fi
    STAMP="$(date +%Y%m%d-%H%M%S)"
    LOG="$(mktemp "$HOME/Downloads/ba-environmental-series-zyphon-$STAMP.XXXXXX.log")" || {
        echo "ERROR [BA-ENV-SERIES/logging]: não foi possível criar um log exclusivo em ~/Downloads." >&2
        return 2
    }
    STATE_PARENT="$HOME/.local/state/ba"

    report_error() {
        local stage="$1"
        local message="$2"
        printf 'ERROR [BA-ENV-SERIES/%s]: %s\n' "$stage" "$message" >&2
        printf 'ERROR [BA-ENV-SERIES/%s]: %s\n' "$stage" "$message" >>"$LOG"
        printf 'LOG=%s\n' "$LOG" >&2
    }

    SAMPLES="${1:-6}"
    INTERVAL_MS="${2:-250}"
    FRESHNESS_MS="${3:-3000}"
    MAX_SAMPLES="${4:-64}"

    if [[ $# -gt 4 ]]; then
        report_error "arguments" "esperado no máximo quatro parâmetros."
        echo "usage: bash scripts/ba_environmental_series_zyphon.sh [sample-count] [interval-ms] [freshness-ms] [max-samples-per-stream]" >&2
        return 2
    fi

    # Validate the complete CLI envelope before fetching or compiling remote code.
    if [[ ! "$SAMPLES" =~ ^[1-9][0-9]{0,2}$ ]] || (( SAMPLES < 2 || SAMPLES > 128 )); then
        report_error "arguments" "sample-count deve estar entre 2 e 128."
        return 2
    fi
    if [[ ! "$INTERVAL_MS" =~ ^[1-9][0-9]{0,4}$ ]] || (( INTERVAL_MS > 60000 )); then
        report_error "arguments" "interval-ms deve estar entre 1 e 60000."
        return 2
    fi
    if [[ ! "$FRESHNESS_MS" =~ ^[1-9][0-9]{0,5}$ ]] || (( FRESHNESS_MS > 300000 )); then
        report_error "arguments" "freshness-ms deve estar entre 1 e 300000."
        return 2
    fi
    if [[ ! "$MAX_SAMPLES" =~ ^[1-9][0-9]{0,3}$ ]] || (( MAX_SAMPLES < 2 || MAX_SAMPLES > 4096 )); then
        report_error "arguments" "max-samples-per-stream deve estar entre 2 e 4096."
        return 2
    fi
    if (( SAMPLES * INTERVAL_MS > 600000 )); then
        report_error "arguments" "janela total de amostragem limitada a 600000 ms."
        return 2
    fi

    if (
        set -Eeuo pipefail

        WORK_PARENT="$(mktemp -d /tmp/ba-env-series-parent.XXXXXX)" || {
            echo "ERROR [BA-ENV-SERIES/worktree]: não foi possível criar diretório temporário." >&2
            exit 1
        }
        WORKTREE="$WORK_PARENT/worktree"
        run_required() {
            local stage="$1"
            shift
            local rc
            if "$@"; then
                return 0
            else
                rc=$?
                echo "ERROR [BA-ENV-SERIES/$stage]: etapa falhou (status=$rc)." >&2
                return "$rc"
            fi
        }
        cleanup_worktree() {
            if [[ -n "$WORKTREE" && -d "$WORKTREE" ]]; then
                git -C "$ROOT" -c core.hooksPath=/dev/null worktree remove --force "$WORKTREE" >/dev/null 2>&1 || true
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
        echo "sampling_window_max_ms=600000"

        REMOTE_URL="$(git -C "$ROOT" remote get-url origin 2>/dev/null)" || {
            echo "ERROR [BA-ENV-SERIES/remote]: remote origin não configurado ou ilegível." >&2
            exit 2
        }
        case "$REMOTE_URL" in
            "https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio"|"https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio.git"|"git@github.com:kaio2571/BA-Brain-Artificial-by-Kaio"|"git@github.com:kaio2571/BA-Brain-Artificial-by-Kaio.git"|"ssh://git@github.com/kaio2571/BA-Brain-Artificial-by-Kaio"|"ssh://git@github.com/kaio2571/BA-Brain-Artificial-by-Kaio.git")
                echo "origin_identity=verified"
                ;;
            *)
                # Do not print remote URLs: they may contain embedded credentials.
                echo "ERROR [BA-ENV-SERIES/remote]: origin não corresponde ao repositório canônico autorizado." >&2
                exit 2
                ;;
        esac

        echo "=== FETCH AND PIN ORIGIN/MAIN ==="
        run_required "fetch" git -C "$ROOT" -c core.hooksPath=/dev/null fetch --no-tags "$REMOTE_URL" refs/heads/main:refs/remotes/origin/main || exit $?
        if SHA="$(git -C "$ROOT" rev-parse refs/remotes/origin/main)"; then
            :
        else
            rc=$?
            echo "ERROR [BA-ENV-SERIES/revision]: não foi possível resolver origin/main (status=$rc)." >&2
            exit "$rc"
        fi
        echo "origin_main_sha=$SHA"
        run_required "revision" git -C "$ROOT" cat-file -e "$SHA:ba-kba-bridge/examples/environmental_series_capture_probe.rs" || exit $?
        run_required "revision" git -C "$ROOT" cat-file -e "$SHA:scripts/ba_environmental_series_zyphon.sh" || exit $?

        echo "=== CREATE ISOLATED DETACHED WORKTREE ==="
        run_required "worktree" git -C "$ROOT" -c core.hooksPath=/dev/null worktree add --detach "$WORKTREE" "$SHA" || exit $?
        run_required "worktree" cd "$WORKTREE" || exit $?

        export CARGO_TARGET_DIR="$HOME/.cache/ba-environmental-series-target"
        export CARGO_BUILD_JOBS=2
        run_required "cargo-cache" mkdir -p "$CARGO_TARGET_DIR" || exit $?

        echo "=== VALIDATE K.BA ==="
        run_required "kba-tests" cargo test --manifest-path kba/Cargo.toml --all-targets || exit $?

        echo "=== VALIDATE BA CORE ==="
        run_required "ba-core-tests" cargo test --manifest-path ba_core/Cargo.toml --all-targets || exit $?

        echo "=== VALIDATE BRIDGE ==="
        run_required "bridge-tests" cargo test --manifest-path ba-kba-bridge/Cargo.toml --all-targets || exit $?

        echo "=== PREPARE PRIVATE JOURNAL ==="
        run_required "journal" mkdir -p "$STATE_PARENT" || exit $?
        JOURNAL_DIR="$(mktemp -d "$STATE_PARENT/environmental-series-zyphon-$STAMP.XXXXXX")" || {
            echo "ERROR [BA-ENV-SERIES/journal]: não foi possível criar o diretório privado." >&2
            exit 1
        }
        echo "journal_directory=$JOURNAL_DIR"
        JOURNAL_MODE="$(stat -c '%a' "$JOURNAL_DIR")" || {
            echo "ERROR [BA-ENV-SERIES/journal]: não foi possível verificar as permissões do Journal." >&2
            exit 1
        }
        echo "journal_mode=$JOURNAL_MODE"
        if [[ "$JOURNAL_MODE" != "700" ]]; then
            echo "ERROR [BA-ENV-SERIES/journal]: o diretório precisa estar em modo 0700." >&2
            exit 1
        fi

        SNAPSHOT_ID="environment-series-$STAMP"
        ORGANISM_ID="ba-zyphon"

        echo "=== BUILD AND RUN SEQUENTIAL CAPTURE ==="
        run_required "environmental-probe" cargo run --manifest-path ba-kba-bridge/Cargo.toml --release --example environmental_series_capture_probe -- \
            "$SAMPLES" "$INTERVAL_MS" "$FRESHNESS_MS" "$MAX_SAMPLES" \
            "$JOURNAL_DIR" "$SNAPSHOT_ID" "$ORGANISM_ID" "$SHA" || exit $?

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
