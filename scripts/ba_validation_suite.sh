#!/usr/bin/env bash
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
set -uo pipefail
umask 077

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
repo_root="$(cd -- "$script_dir/.." && pwd -P)"

report_error() {
    local stage="$1"
    local message="$2"
    printf 'ERROR [BA-VALIDATION/%s]: %s\n' "$stage" "$message" >&2
}

usage() {
    cat <<'USAGE'
Uso:
  bash scripts/ba_validation_suite.sh
  bash scripts/ba_validation_suite.sh --software-only
  bash scripts/ba_validation_suite.sh --with-gate-c [--manager user|system]

Padrão:
  - formatação, Clippy e testes Rust (K.BA, BA Core e Bridge);
  - testes Python, sintaxe Bash e política GPL-3.0-only;
  - probe Linux temporal read-only.

--software-only:
  executa somente testes de software; não consulta providers físicos.

--with-gate-c:
  acrescenta preflight e ensaio mmap limitado.
  O manager padrão é user. Com --manager system, sudo é solicitado
  somente no passo Gate C, nunca para a bateria de software.

Variáveis:
  BA_RUST_TOOLCHAIN  toolchain Rust (padrão: 1.75.0).
  BA_PYTHON          Python a usar; detecta .venv/bin/python automaticamente.
USAGE
}

run_step() {
    local label="$1"
    shift
    local rc

    printf '\n========== %s ==========\n' "$label"
    if "$@"; then
        printf 'RESULT: PASS — %s\n' "$label"
        return 0
    else
        rc=$?
        report_error "$label" "A etapa falhou (status=$rc). Consulte o log completo."
        printf 'RESULT: FAIL — %s (status=%s)\n' "$label" "$rc" >&2
        return "$rc"
    fi
}

main() {
    local mode="host"
    local gate_c="false"
    local gate_c_manager="user"
    local toolchain="${BA_RUST_TOOLCHAIN:-1.75.0}"
    local python_bin="${BA_PYTHON:-}"
    local download_home="$HOME"
    local sudo_home rc
    local timestamp log_file
    local -a gate_c_command=()

    while (($#)); do
        case "$1" in
            --software-only)
                mode="software"
                shift
                ;;
            --with-gate-c)
                gate_c="true"
                shift
                ;;
            --manager)
                if (($# < 2)); then
                    report_error "arguments" "--manager exige user ou system."
                    usage >&2
                    return 2
                fi
                gate_c_manager="$2"
                shift 2
                ;;
            -h|--help)
                usage
                return 0
                ;;
            *)
                report_error "arguments" "Argumento desconhecido: $1"
                usage >&2
                return 2
                ;;
        esac
    done

    if [[ "$gate_c_manager" != "user" && "$gate_c_manager" != "system" ]]; then
        report_error "arguments" "Manager inválido: use user ou system."
        return 2
    fi
    if [[ "$gate_c" != "true" && "$gate_c_manager" != "user" ]]; then
        report_error "arguments" "--manager só pode ser usado com --with-gate-c."
        return 2
    fi
    if [[ ! -d "$repo_root" ]]; then
        report_error "startup" "Raiz do repositório não encontrada: $repo_root"
        return 2
    fi
    if ! cd "$repo_root"; then
        report_error "startup" "Não foi possível acessar a raiz do repositório."
        return 2
    fi

    if [[ -z "$python_bin" ]]; then
        if [[ -x "$repo_root/.venv/bin/python" ]]; then
            python_bin="$repo_root/.venv/bin/python"
        else
            python_bin="$(command -v python3 || true)"
        fi
    fi
    if [[ -z "$python_bin" || ! -x "$python_bin" ]]; then
        report_error "preflight" "Python não encontrado. Defina BA_PYTHON ou disponibilize python3."
        return 2
    fi
    if ! command -v rustup >/dev/null 2>&1; then
        report_error "preflight" "rustup não encontrado."
        return 2
    fi
    if ! "$python_bin" -m pytest --version >/dev/null 2>&1; then
        report_error "preflight" "pytest não encontrado em $python_bin. Instale com '$python_bin -m pip install pytest'."
        return 2
    fi
    if ! command -v git >/dev/null 2>&1; then
        report_error "preflight" "Git não encontrado."
        return 2
    fi

    if [[ -n "${SUDO_USER:-}" ]] && command -v getent >/dev/null 2>&1; then
        sudo_home="$(getent passwd "$SUDO_USER" | cut -d: -f6 || true)"
        if [[ -n "$sudo_home" && -d "$sudo_home" ]]; then
            download_home="$sudo_home"
        fi
    fi
    local download_dir="$download_home/Downloads"
    if [[ -n "${SUDO_USER:-}" && "$EUID" -eq 0 ]]; then
        if [[ ! -d "$download_dir" ]]; then
            if ! mkdir -p "$download_dir" || ! chown "$SUDO_USER" "$download_dir"; then
                report_error "logging" "Não foi possível preparar Downloads para o usuário $SUDO_USER."
                return 2
            fi
        fi
    elif ! mkdir -p "$download_dir"; then
        report_error "logging" "Não foi possível preparar a pasta $download_dir."
        return 2
    fi
    timestamp="$(date +%Y%m%d-%H%M%S)"
    log_file="$(mktemp "$download_dir/ba-validation-suite-$timestamp.XXXXXX.log")" || {
        report_error "logging" "Não foi possível criar um log privado e exclusivo em Downloads."
        return 2
    }
    if [[ -n "${SUDO_USER:-}" && "$EUID" -eq 0 ]] && ! chown "$SUDO_USER" "$log_file"; then
        rm -f -- "$log_file"
        report_error "logging" "Não foi possível atribuir o log ao usuário $SUDO_USER."
        return 2
    fi
    if ! exec > >(tee -a "$log_file") 2>&1; then
        report_error "logging" "Não foi possível iniciar o registro de saída."
        return 2
    fi

    echo "BA AUTOMATED VALIDATION SUITE"
    printf 'branch: '; git branch --show-current
    printf 'commit: '; git rev-parse HEAD
    printf 'worktree: '
    if [[ -z "$(git status --porcelain)" ]]; then
        echo clean
    else
        echo dirty
        git status --short
    fi
    printf 'kernel: '; uname -srmo
    printf 'rust toolchain: %s\npython: %s\nlog: %s\n' "$toolchain" "$python_bin" "$log_file"

    run_step "Rust ${toolchain} — K.BA formatting" rustup run "$toolchain" cargo fmt --manifest-path kba/Cargo.toml --all -- --check || return $?
    run_step "Rust ${toolchain} — K.BA Clippy" rustup run "$toolchain" cargo clippy --manifest-path kba/Cargo.toml --all-targets --all-features -- -D warnings || return $?
    run_step "Rust ${toolchain} — K.BA tests" rustup run "$toolchain" cargo test --manifest-path kba/Cargo.toml --all-targets || return $?

    if rustup toolchain list | grep -q '^stable-'; then
        run_step "Rust stable — K.BA formatting" rustup run stable cargo fmt --manifest-path kba/Cargo.toml --all -- --check || return $?
        run_step "Rust stable — K.BA Clippy" rustup run stable cargo clippy --manifest-path kba/Cargo.toml --all-targets --all-features -- -D warnings || return $?
        run_step "Rust stable — K.BA tests" rustup run stable cargo test --manifest-path kba/Cargo.toml --all-targets || return $?
    else
        echo "SKIP: Rust stable não instalado; CI GitHub continua verificando stable separadamente."
    fi

    run_step "Rust ${toolchain} — BA Core formatting" rustup run "$toolchain" cargo fmt --manifest-path ba_core/Cargo.toml --all -- --check || return $?
    run_step "Rust ${toolchain} — BA Core Clippy" rustup run "$toolchain" cargo clippy --manifest-path ba_core/Cargo.toml --all-targets --all-features -- -D warnings || return $?
    run_step "Rust ${toolchain} — BA Core tests" rustup run "$toolchain" cargo test --manifest-path ba_core/Cargo.toml --all-targets || return $?

    run_step "Rust ${toolchain} — Bridge formatting" rustup run "$toolchain" cargo fmt --manifest-path ba-kba-bridge/Cargo.toml --all -- --check || return $?
    run_step "Rust ${toolchain} — Bridge Clippy" rustup run "$toolchain" cargo clippy --manifest-path ba-kba-bridge/Cargo.toml --all-targets --all-features -- -D warnings || return $?
    run_step "Rust ${toolchain} — Bridge tests" rustup run "$toolchain" cargo test --manifest-path ba-kba-bridge/Cargo.toml --all-targets || return $?

    run_step "Python — K.BA memory and client tests" "$python_bin" -m pytest -q tests/unit/test_kba_memory.py tests/unit/test_kba_runtime_client.py || return $?
    run_step "Python — Gate C runner safety tests" "$python_bin" -m unittest discover -s tests/unit -p 'test_ba_gate_c_runner.py' -v || return $?
    run_step "Shell — Gate C runner syntax" bash -n scripts/ba_gate_c_runner.sh || return $?
    run_step "Shell — validation suite syntax" bash -n scripts/ba_validation_suite.sh || return $?
    run_step "License — GPL-3.0-only" bash scripts/check-license-policy.sh || return $?

    if [[ "$mode" == "host" ]]; then
        if [[ "$(uname -s)" != "Linux" ]]; then
            report_error "host-validation" "A validação dos providers físicos exige Linux."
            return 2
        fi
        run_step "BA Core — Linux host validation (read-only)" env RUSTUP_TOOLCHAIN="$toolchain" bash scripts/ba_temporal_host_validation.sh || return $?
    fi

    if [[ "$gate_c" == "true" ]]; then
        run_step "Gate C — cgroup/systemd preflight" bash scripts/ba_gate_c_runner.sh --preflight || return $?
        gate_c_command=(bash scripts/ba_gate_c_runner.sh --run --manager "$gate_c_manager")
        if [[ "$gate_c_manager" == "system" && "$EUID" -ne 0 ]]; then
            if ! command -v sudo >/dev/null 2>&1; then
                report_error "gate-c-permissions" "sudo não encontrado para o system manager."
                return 2
            fi
            gate_c_command=(sudo "${gate_c_command[@]}")
        fi
        run_step "Gate C — bounded mmap proof" "${gate_c_command[@]}" || return $?
    else
        echo "GATE C: não solicitado; nenhuma alocação física adicional foi executada."
    fi

    printf '\n========== FINAL REPOSITORY STATE ==========\n'
    git status --short
    echo "SUMMARY: BA VALIDATION SUITE PASS"
    printf 'RESULT: PASS\nLOG: %s\n' "$log_file"
    return 0
}

main "$@"
