#!/usr/bin/env bash
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
set -Eeuo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
repo_root="$(cd -- "$script_dir/.." && pwd -P)"
cd "$repo_root"

mode="host"
gate_c="false"
gate_c_manager="user"
toolchain="${BA_RUST_TOOLCHAIN:-1.75.0}"
python_bin="${BA_PYTHON:-}"

usage() {
    cat <<'USAGE'
Uso:
  bash scripts/ba_validation_suite.sh
  bash scripts/ba_validation_suite.sh --software-only
  bash scripts/ba_validation_suite.sh --with-gate-c [--manager user|system]

Padrão:
  - executa formatação, Clippy e testes Rust (K.BA, BA Core e Bridge);
  - executa os testes Python da ponte K.BA e do runner;
  - verifica a política GPL-3.0-only;
  - executa o probe Linux temporal read-only.

--software-only:
  executa apenas testes de software; não consulta providers físicos.

--with-gate-c:
  além da suíte completa, executa o preflight e o ensaio mmap limitado.
  O manager padrão é user. Ao escolher --manager system, o script solicita
  sudo apenas no passo Gate C; nenhum outro teste é executado como root.

Variáveis:
  BA_RUST_TOOLCHAIN  toolchain Rust usado para os crates BA Core/K.BA/Bridge.
  BA_PYTHON          interpretador Python; por padrão usa .venv/bin/python se existir.
USAGE
}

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
            (($# >= 2)) || { echo "--manager exige user ou system." >&2; exit 2; }
            gate_c_manager="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Argumento desconhecido: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

[[ "$gate_c_manager" == "user" || "$gate_c_manager" == "system" ]] || {
    echo "Manager inválido: use user ou system." >&2
    exit 2
}
if [[ "$gate_c" != "true" && "$gate_c_manager" != "user" ]]; then
    echo "--manager só pode ser usado com --with-gate-c." >&2
    exit 2
fi

download_home="$HOME"
if [[ -n "${SUDO_USER:-}" ]] && command -v getent >/dev/null 2>&1; then
    sudo_home="$(getent passwd "$SUDO_USER" | cut -d: -f6)"
    if [[ -n "$sudo_home" && -d "$sudo_home" ]]; then
        download_home="$sudo_home"
    fi
fi
download_dir="$download_home/Downloads"
mkdir -p "$download_dir"
timestamp="$(date +%Y%m%d-%H%M%S)"
log_file="$download_dir/ba-validation-suite-$timestamp.log"
exec > >(tee -a "$log_file") 2>&1

run_step() {
    local label="$1"
    shift
    printf '\n========== %s ==========\n' "$label"
    "$@"
    printf 'RESULT: PASS — %s\n' "$label"
}

echo "BA AUTOMATED VALIDATION SUITE"
printf 'branch: '; git branch --show-current
printf 'commit: '; git rev-parse HEAD
printf 'worktree: '; if [[ -z "$(git status --porcelain)" ]]; then echo clean; else echo dirty; git status --short; fi
printf 'kernel: '; uname -srmo
printf 'rust toolchain: %s\n' "$toolchain"
printf 'log: %s\n' "$log_file"

command -v rustup >/dev/null 2>&1 || { echo "ERROR: rustup não encontrado."; exit 2; }
if [[ -z "$python_bin" ]]; then
    if [[ -x "$repo_root/.venv/bin/python" ]]; then
        python_bin="$repo_root/.venv/bin/python"
    else
        python_bin="$(command -v python3 || true)"
    fi
fi
[[ -n "$python_bin" && -x "$python_bin" ]] || { echo "ERROR: interpretador Python não encontrado."; exit 2; }
"$python_bin" -m pytest --version >/dev/null 2>&1 || {
    echo "ERROR: pytest não encontrado em $python_bin. Instale com: $python_bin -m pip install pytest."
    exit 2
}

run_step "Rust ${toolchain} — K.BA formatting" rustup run "$toolchain" cargo fmt --manifest-path kba/Cargo.toml --all -- --check
run_step "Rust ${toolchain} — K.BA Clippy" rustup run "$toolchain" cargo clippy --manifest-path kba/Cargo.toml --all-targets --all-features -- -D warnings
run_step "Rust ${toolchain} — K.BA tests" rustup run "$toolchain" cargo test --manifest-path kba/Cargo.toml --all-targets

if rustup toolchain list | grep -q '^stable-'; then
    run_step "Rust stable — K.BA formatting" rustup run stable cargo fmt --manifest-path kba/Cargo.toml --all -- --check
    run_step "Rust stable — K.BA Clippy" rustup run stable cargo clippy --manifest-path kba/Cargo.toml --all-targets --all-features -- -D warnings
    run_step "Rust stable — K.BA tests" rustup run stable cargo test --manifest-path kba/Cargo.toml --all-targets
else
    echo "SKIP: Rust stable não instalado; CI GitHub continua verificando stable separadamente."
fi

run_step "Rust ${toolchain} — BA Core formatting" rustup run "$toolchain" cargo fmt --manifest-path ba_core/Cargo.toml --all -- --check
run_step "Rust ${toolchain} — BA Core Clippy" rustup run "$toolchain" cargo clippy --manifest-path ba_core/Cargo.toml --all-targets --all-features -- -D warnings
run_step "Rust ${toolchain} — BA Core tests" rustup run "$toolchain" cargo test --manifest-path ba_core/Cargo.toml --all-targets

run_step "Rust ${toolchain} — Bridge formatting" rustup run "$toolchain" cargo fmt --manifest-path ba-kba-bridge/Cargo.toml --all -- --check
run_step "Rust ${toolchain} — Bridge Clippy" rustup run "$toolchain" cargo clippy --manifest-path ba-kba-bridge/Cargo.toml --all-targets --all-features -- -D warnings
run_step "Rust ${toolchain} — Bridge tests" rustup run "$toolchain" cargo test --manifest-path ba-kba-bridge/Cargo.toml --all-targets

run_step "Python — K.BA memory and client tests" "$python_bin" -m pytest -q tests/unit/test_kba_memory.py tests/unit/test_kba_runtime_client.py
run_step "Python — Gate C runner safety tests" "$python_bin" -m unittest discover -s tests/unit -p 'test_ba_gate_c_runner.py' -v
run_step "Shell — Gate C runner syntax" bash -n scripts/ba_gate_c_runner.sh
run_step "Shell — validation suite syntax" bash -n scripts/ba_validation_suite.sh
run_step "License — GPL-3.0-only" bash scripts/check-license-policy.sh

if [[ "$mode" == "host" ]]; then
    if [[ "$(uname -s)" != "Linux" ]]; then
        echo "ERROR: a validação de providers físicos exige Linux."
        exit 2
    fi
    run_step "BA Core — Linux host validation (read-only)" env RUSTUP_TOOLCHAIN="$toolchain" bash scripts/ba_temporal_host_validation.sh
fi

if [[ "$gate_c" == "true" ]]; then
    run_step "Gate C — cgroup/systemd preflight" bash scripts/ba_gate_c_runner.sh --preflight
    gate_c_command=(bash scripts/ba_gate_c_runner.sh --run --manager "$gate_c_manager")
    if [[ "$gate_c_manager" == "system" && "$EUID" -ne 0 ]]; then
        command -v sudo >/dev/null 2>&1 || { echo "ERROR: sudo não encontrado para o manager system."; exit 2; }
        gate_c_command=(sudo "${gate_c_command[@]}")
    fi
    run_step "Gate C — bounded mmap proof" "${gate_c_command[@]}"
else
    echo "GATE C: não solicitado; nenhuma alocação física adicional foi executada."
fi

printf '\n========== FINAL REPOSITORY STATE ==========\n'
git status --short
echo "SUMMARY: BA VALIDATION SUITE PASS"
printf 'EXIT CODE: 0\nLOG: %s\n' "$log_file"
