#!/usr/bin/env bash
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
#
# Validação integrada de continuidade BA 35% no Zyphon.
# Fixa o SHA de origin/main, testa as três crates e executa:
# Linux Shadow -> IntegratedAdaptiveLoop -> Journal -> Archive P2 -> Restore P3.
# Não ativa fenótipos nem executa componentes. O systemd scope é temporário e limitado.

set -Eeuo pipefail
umask 077

REMOTE="origin"
BRANCH="main"
REQUIRED_P1="928e947ebd16453f332e0f523138887bd480be04"
REQUIRED_P2="2cf18c2adddb879cf128c563548e9f6fcacba0a4"
REQUIRED_P3="6bdba28662e108f3e6b72871a09951681b1acae0"
REQUIRED_ENV_SERIES="ebe10a1a7e614114ee452d783ae0fd9e9ec4a981"
REQUIRED_LEDGER="68df940fc2ad7763339dc0f5316aaa288606ceab"

BRIDGE_MANIFEST="ba-kba-bridge/Cargo.toml"
SHADOW_EXAMPLE="temporal_shadow_cycle_probe"
DEVELOPMENTAL_EXAMPLE="developmental_validation_probe"

STAMP="$(date +%Y%m%d-%H%M%S)"
DOWNLOADS="$HOME/Downloads"
LOG=""
STATE_DIR="$HOME/.local/state/ba"
WORKTREE=""
TMP_OUTPUT=""
ROOT=""
JOURNAL=""

fail() {
    local stage="$1"
    local message="$2"
    local status=1
    if [[ "$#" -ge 3 ]]; then status="$3"; fi
    printf 'ERROR [BA-CONTINUITY/%s]: %s\nRESULT: FAIL\nLOG: %s\n' \
        "$stage" "$message" "$LOG" >&3
    if [[ -n "$LOG" ]]; then
        printf 'ERROR [BA-CONTINUITY/%s]: %s\n' "$stage" "$message" >>"$LOG"
    fi
    exit "$status"
}

cleanup() {
    local rc=$?
    if [[ -n "$TMP_OUTPUT" && -d "$TMP_OUTPUT" ]]; then
        rm -rf -- "$TMP_OUTPUT"
    fi
    if [[ -n "$WORKTREE" && -d "$WORKTREE" && -n "$ROOT" && -n "$LOG" ]]; then
        git -C "$ROOT" -c core.hooksPath=/dev/null worktree remove --force "$WORKTREE" >>"$LOG" 2>&1 || true
    fi
    if [[ -n "$JOURNAL" && -d "$JOURNAL" && -n "$LOG" ]]; then
        printf 'journal_preserved=%s\n' "$JOURNAL" >>"$LOG"
    fi
    if [[ "$rc" -ne 0 ]]; then
        printf 'RESULT: FAIL (status=%s)\nLOG: %s\n' "$rc" "$LOG" >&3
    fi
}
trap cleanup EXIT
exec 3>&1

mkdir -p "$DOWNLOADS" "$STATE_DIR" || {
    printf 'ERROR [BA-CONTINUITY/logging]: não foi possível preparar Downloads/estado BA.\n' >&2
    exit 2
}
LOG="$(mktemp "$DOWNLOADS/ba-continuity-35-zyphon-$STAMP.XXXXXX.log")" || {
    printf 'ERROR [BA-CONTINUITY/logging]: não foi possível criar log exclusivo em Downloads.\n' >&2
    exit 2
}
exec >>"$LOG" 2>&1

printf '%s\n' '=== BA CONTINUITY 35% — ZYPHON VALIDATION ==='
printf 'started_at=%s\n' "$(date --iso-8601=seconds)"
printf 'host=%s\n' "$(hostname)"
printf 'kernel=%s\n' "$(uname -srmo)"
printf 'rustc=%s\n' "$(rustc --version 2>&1 || true)"
printf 'cargo=%s\n' "$(cargo --version 2>&1 || true)"

if [[ "$(uname -s)" != "Linux" ]]; then
    fail "platform" "Esta validação exige Linux, procfs e cgroup v2." 2
fi
for command_name in git cargo rustc systemd-run stat grep awk mktemp python3 tr; do
    command -v "$command_name" >/dev/null 2>&1 ||
        fail "dependencies" "Comando ausente: $command_name." 2
done

ROOT="$(git rev-parse --show-toplevel 2>/dev/null)" ||
    fail "repository" "Execute de dentro do clone BA-Brain-Artificial-by-Kaio." 2
cd "$ROOT" || fail "repository" "Não foi possível acessar $ROOT."
REMOTE_URL="$(git remote get-url "$REMOTE" 2>/dev/null)" ||
    fail "remote" "Remote '$REMOTE' não configurado."
case "$REMOTE_URL" in
    "https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio"|"https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio.git"|"git@github.com:kaio2571/BA-Brain-Artificial-by-Kaio"|"git@github.com:kaio2571/BA-Brain-Artificial-by-Kaio.git"|"ssh://git@github.com/kaio2571/BA-Brain-Artificial-by-Kaio"|"ssh://git@github.com/kaio2571/BA-Brain-Artificial-by-Kaio.git")
        printf 'repository=%s\nremote_identity=verified\n' "$ROOT"
        ;;
    *)
        # Do not print remote URLs: they may contain embedded credentials.
        fail "remote" "Remote '$REMOTE' não corresponde ao repositório canônico autorizado." 2
        ;;
esac

printf '\n=== READ-ONLY CGROUP PREFLIGHT ===\n'
[[ -r /sys/fs/cgroup/cgroup.controllers ]] ||
    fail "cgroup" "cgroup v2 não está montado." 2
CGROUP_FS="$(stat -f -c '%T' /sys/fs/cgroup 2>/dev/null || true)"
[[ "$CGROUP_FS" == "cgroup2fs" ]] ||
    fail "cgroup" "Esperado cgroup2fs; encontrado '$CGROUP_FS'." 2
grep -qw memory /sys/fs/cgroup/cgroup.controllers ||
    fail "cgroup" "Controlador memory indisponível." 2
printf 'cgroup_fs=%s\n' "$CGROUP_FS"
printf 'memory_controller=available\n'
printf 'current_cgroup=%s\n' "$(awk -F: '$1 == "0" && $2 == "" {print $3; exit}' /proc/self/cgroup)"
printf 'boot_id=%s\n' "$(cat /proc/sys/kernel/random/boot_id)"

printf '\n=== FETCH AND PIN MAIN ===\n'
git -c core.hooksPath=/dev/null fetch --no-tags "$REMOTE_URL" "+refs/heads/$BRANCH:refs/remotes/$REMOTE/$BRANCH" ||
    fail "git-fetch" "Não foi possível buscar $REMOTE/$BRANCH." 2
REMOTE_MAIN="$(git rev-parse "refs/remotes/$REMOTE/$BRANCH^{commit}")" ||
    fail "git-ref" "Não foi possível resolver origin/main."
printf 'validation_sha=%s\n' "$REMOTE_MAIN"

for required_sha in \
    "$REQUIRED_P1" "$REQUIRED_P2" "$REQUIRED_P3" \
    "$REQUIRED_ENV_SERIES" "$REQUIRED_LEDGER"; do
    git cat-file -e "$required_sha^{commit}" 2>/dev/null ||
        fail "revision" "Commit obrigatório ausente: $required_sha." 2
    git merge-base --is-ancestor "$required_sha" "$REMOTE_MAIN" ||
        fail "revision" "origin/main não contém o commit obrigatório $required_sha." 2
done
printf 'p1_archive_merge=verified\np2_typed_persistence_merge=verified\n'
printf 'p3_restore_merge=verified\nenvironmental_series_merge=verified\n'
printf 'ledger_reconciliation_lease_journal_merge=verified\n'

WORKTREE="/tmp/ba-continuity-35-$STAMP"
[[ ! -e "$WORKTREE" ]] ||
    fail "worktree" "Caminho temporário já existe: $WORKTREE" 2
git -c core.hooksPath=/dev/null worktree add --detach "$WORKTREE" "$REMOTE_MAIN" ||
    fail "worktree" "Não foi possível preparar worktree isolada." 2
[[ "$(git -C "$WORKTREE" rev-parse HEAD)" == "$REMOTE_MAIN" ]] ||
    fail "worktree" "SHA da worktree não corresponde a origin/main."
printf 'validation_worktree=%s\n' "$WORKTREE"

export CARGO_TARGET_DIR="$HOME/.cache/ba-continuity-35-target"
export CARGO_BUILD_JOBS=2
mkdir -p "$CARGO_TARGET_DIR" ||
    fail "cache" "Não foi possível preparar CARGO_TARGET_DIR." 2
TMP_OUTPUT="$(mktemp -d "/tmp/ba-continuity-35-output-$STAMP.XXXXXX")" ||
    fail "tmp" "Não foi possível criar diretório de saída." 1

run_step() {
    local label="$1"
    shift
    local safe_label
    safe_label="$(printf '%s' "$label" | tr -c 'A-Za-z0-9._-' '_')"
    local output="$TMP_OUTPUT/$safe_label.log"
    local rc
    printf '\n========== %s ==========\n' "$label"
    if "$@" >"$output" 2>&1; then
        cat "$output" >>"$LOG"
        printf 'RESULT: PASS — %s\n' "$label"
    else
        rc=$?
        cat "$output" >>"$LOG"
        fail "$safe_label" "Etapa falhou (status=$rc)." "$rc"
    fi
}

printf '\n=== STAGE 0: FULL SOFTWARE TESTS ON PINNED MAIN ===\n'
run_step "K.BA full test suite" \
    cargo test --manifest-path "$WORKTREE/kba/Cargo.toml" --all-targets
run_step "BA Core full test suite" \
    cargo test --manifest-path "$WORKTREE/ba_core/Cargo.toml" --all-targets
run_step "BA Core K.BA Bridge full test suite" \
    cargo test --manifest-path "$WORKTREE/ba-kba-bridge/Cargo.toml" --all-targets
run_step "Continuity script shell syntax" \
    bash -n "$WORKTREE/scripts/ba_continuity_35_validation.sh"
run_step "GPL-3.0-only license policy" \
    bash -c 'cd "$1" && bash scripts/check-license-policy.sh' _ "$WORKTREE"

printf '\n=== BUILD RELEASE PROBES ===\n'
run_step "Build live Linux Shadow probe" \
    cargo build --manifest-path "$WORKTREE/$BRIDGE_MANIFEST" \
    --release --example "$SHADOW_EXAMPLE"
run_step "Build developmental P2/P3 probe" \
    cargo build --manifest-path "$WORKTREE/$BRIDGE_MANIFEST" \
    --release --example "$DEVELOPMENTAL_EXAMPLE"

TARGET_DIR="$(cargo metadata --manifest-path "$WORKTREE/$BRIDGE_MANIFEST" \
    --no-deps --format-version 1 |
    python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')" ||
    fail "cargo-metadata" "Não foi possível localizar target directory."
SHADOW_BIN="$TARGET_DIR/release/examples/$SHADOW_EXAMPLE"
DEVELOPMENTAL_BIN="$TARGET_DIR/release/examples/$DEVELOPMENTAL_EXAMPLE"
[[ -x "$SHADOW_BIN" && -x "$DEVELOPMENTAL_BIN" ]] ||
    fail "build-artifacts" "Executáveis release ausentes."

JOURNAL="$(mktemp -d "$STATE_DIR/continuity-35-$STAMP.XXXXXX")" ||
    fail "journal" "Não foi possível criar Journal privado."
[[ "$(stat -c '%a' "$JOURNAL")" == "700" ]] ||
    fail "journal" "Journal novo não está em modo 0700."
printf 'journal_directory=%s\njournal_mode=0700\n' "$JOURNAL"

read_value() {
    local key="$1" file="$2"
    grep -E "^$key=" "$file" | tail -n 1 | cut -d= -f2- || true
}
require_value() {
    local file="$1" key="$2" expected="$3" actual
    actual="$(read_value "$key" "$file")"
    [[ "$actual" == "$expected" ]] ||
        fail "assertion" "$key esperado '$expected', recebido '$actual'." 1
}

printf '\n=== STAGE 1: LIVE LINUX SHADOW + INTEGRATED TICK ===\n'
printf 'scope_memory_high=3G\nscope_memory_max=4G\nscope_memory_swap_max=0\n'
printf 'policy_profile_source=ba-three-front-zyphon-20261203-075551.log\n'
printf 'policy_freshness_ms=3000\npolicy_cpu_reserve=0.20\npolicy_max_evolution_cpu=0.10\n'
printf 'policy_ram_reserve_bytes=536870912\npolicy_max_evolution_ram_bytes=268435456\n'
printf 'policy_min_confidence=0.80\npolicy_min_cpu_headroom=0.05\n'
printf 'policy_min_ram_headroom_bytes=67108864\n'
printf 'policy_cgroup_hard_threshold_bytes=67108864\n'
printf 'policy_cgroup_soft_threshold_bytes=134217728\npolicy_pressure_scale_bps=5000\n'
printf 'policy_hysteresis_samples=2,2,2,3\npolicy_max_hysteresis_gap_ms=5000\n'
printf 'policy_max_step_ms=1000\npolicy_cpu_sample_interval_ms=250\n'
printf 'host_settings_mutated=none\n'

SHADOW_OUTPUT="$TMP_OUTPUT/shadow.log"
if systemd-run \
    --user --scope --collect \
    --unit="ba-continuity-35-shadow-$STAMP" \
    --property=MemoryHigh=3G \
    --property=MemoryMax=4G \
    --property=MemorySwapMax=0 \
    -- "$SHADOW_BIN" \
    3000 0.20 0.10 \
    536870912 268435456 \
    0.80 0.05 \
    67108864 67108864 134217728 \
    5000 2 2 2 3 5000 1000 250 \
    "$JOURNAL" >"$SHADOW_OUTPUT" 2>&1; then
    cat "$SHADOW_OUTPUT" >>"$LOG"
else
    rc=$?
    cat "$SHADOW_OUTPUT" >>"$LOG"
    fail "shadow-probe" "Shadow probe falhou (status=$rc)." "$rc"
fi

require_value "$SHADOW_OUTPUT" "probe_result" "completed"
require_value "$SHADOW_OUTPUT" "shadow_candidate_accepted" "true"
require_value "$SHADOW_OUTPUT" "integrated_cycle_recorded" "true"
require_value "$SHADOW_OUTPUT" "shadow_journal_integrity" "verified"
require_value "$SHADOW_OUTPUT" "shadow_adaptation_applied" "false"
require_value "$SHADOW_OUTPUT" "execution_ledger_intent_created" "false"
require_value "$SHADOW_OUTPUT" "component_executor_invoked" "false"
require_value "$SHADOW_OUTPUT" "os_hardware_mutations" "none"
require_value "$SHADOW_OUTPUT" "shadow_journal_only" "true"
SHADOW_CYCLE_ID="$(read_value "shadow_cycle_id" "$SHADOW_OUTPUT")"
[[ "$SHADOW_CYCLE_ID" =~ ^shadow-cycle-[0-9]+-[0-9]+$ ]] ||
    fail "shadow-id" "shadow_cycle_id ausente ou inválido."
printf 'shadow_cycle_id=%s\n' "$SHADOW_CYCLE_ID"
printf 'shadow_integrated_tick=PASS\nshadow_read_only_safety=PASS\n'

printf '\n=== STAGE 2: P2 PERSISTENCE + P3 RESTORE ON SAME JOURNAL ===\n'
DEVELOPMENTAL_OUTPUT="$TMP_OUTPUT/developmental.log"
if "$DEVELOPMENTAL_BIN" "$JOURNAL" "$SHADOW_CYCLE_ID" \
    >"$DEVELOPMENTAL_OUTPUT" 2>&1; then
    cat "$DEVELOPMENTAL_OUTPUT" >>"$LOG"
else
    rc=$?
    cat "$DEVELOPMENTAL_OUTPUT" >>"$LOG"
    fail "developmental-probe" "Persist/restore probe falhou (status=$rc)." "$rc"
fi

require_value "$DEVELOPMENTAL_OUTPUT" "probe_result" "completed"
require_value "$DEVELOPMENTAL_OUTPUT" "source_shadow_cycle_id" "$SHADOW_CYCLE_ID"
require_value "$DEVELOPMENTAL_OUTPUT" "journal_integrity" "verified"
require_value "$DEVELOPMENTAL_OUTPUT" "journal_reopen_integrity" "verified"
require_value "$DEVELOPMENTAL_OUTPUT" "developmental_episode_recovered_after_reopen" "true"
require_value "$DEVELOPMENTAL_OUTPUT" "organism_state_restore_round_trip" "verified"
require_value "$DEVELOPMENTAL_OUTPUT" "organism_state_restore_read_only" "true"
require_value "$DEVELOPMENTAL_OUTPUT" "organism_state_active_phenotype_promoted" "false"
require_value "$DEVELOPMENTAL_OUTPUT" "recovery_scope" "close_reopen_not_crash_injection"
require_value "$DEVELOPMENTAL_OUTPUT" "runtime_execution" "false"
require_value "$DEVELOPMENTAL_OUTPUT" "host_resource_mutations" "none"
require_value "$DEVELOPMENTAL_OUTPUT" "hereditary_state_mutated" "false"
require_value "$DEVELOPMENTAL_OUTPUT" "structural_connectome_rewiring" "false"
printf 'p2_persistence=PASS\np3_restore_round_trip=PASS\n'
printf 'journal_reopen=PASS\nphenotype_promotion=NOT_PERFORMED\n'
printf 'crash_injection=NOT_TESTED\n'

printf '\n=== FINAL ===\n'
printf 'validation_sha=%s\n' "$REMOTE_MAIN"
printf 'p1_archive=PASS\np2_typed_persistence=PASS\np3_read_only_restore=PASS\n'
printf 'environmental_series_tests=PASS\nledger_reconciliation_lease_tests=PASS\n'
printf 'shadow_integrated_tick=PASS\ndevelopmental_journal_link=PASS\n'
printf 'organism_state_restore_round_trip=verified\n'
printf 'recovery_scope=close_reopen_not_crash_injection\n'
printf 'host_resource_mutations=none\n'
printf 'journal_preserved=%s\n' "$JOURNAL"
printf 'RESULT: PASS\n'
printf 'RESULT: PASS\nLOG: %s\nVALIDATION_SHA: %s\nJOURNAL: %s\n' \
    "$LOG" "$REMOTE_MAIN" "$JOURNAL" >&3
