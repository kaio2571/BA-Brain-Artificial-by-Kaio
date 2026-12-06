#!/usr/bin/env bash
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
set -uo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
repo_root="$(cd -- "$script_dir/.." && pwd -P)"
probe="$repo_root/scripts/ba_gate_c_memory_probe.py"

report_error() {
    local stage="$1"
    local message="$2"
    printf 'ERROR [BA-GATE-C/%s]: %s\n' "$stage" "$message" >&2
}

usage() {
    cat <<'USAGE'
Uso:
  bash scripts/ba_gate_c_runner.sh --preflight
  bash scripts/ba_gate_c_runner.sh --run [--manager user|system]

--preflight       Verifica Linux, cgroup v2, systemd-run e leitura dos contadores.
--run             Cria um escopo systemd temporário e executa a prova mmap limitada.
--manager user    Usa o systemd do usuário (padrão; sem elevação automática).
--manager system  Usa o system manager; execute explicitamente com sudo.

O teste usa MemoryHigh=3G, MemoryMax=4G, MemorySwapMax=0 e mmap de 16 MiB.
Não escreve diretamente em cgroupfs e não altera limites globais.
USAGE
}

main() {
    umask 077
    local action=""
    local manager="user"
    local arg rc summary last_error
    local python_bin="${BA_PYTHON:-}"
    local download_home="$HOME"
    local sudo_home
    local download_dir timestamp log_file unit log_name log_id
    local -a systemd_args=()

    while (($#)); do
        case "$1" in
            --preflight|--run)
                if [[ -n "$action" ]]; then
                    report_error "arguments" "Escolha apenas uma ação: --preflight ou --run."
                    usage >&2
                    return 2
                fi
                [[ "$1" == "--preflight" ]] && action="preflight" || action="run"
                shift
                ;;
            --manager)
                if (($# < 2)); then
                    report_error "arguments" "--manager exige user ou system."
                    usage >&2
                    return 2
                fi
                manager="$2"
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

    if [[ -z "$action" ]]; then
        report_error "arguments" "Informe --preflight ou --run."
        usage >&2
        return 2
    fi
    if [[ "$manager" != "user" && "$manager" != "system" ]]; then
        report_error "arguments" "Manager inválido: use user ou system."
        return 2
    fi
    if [[ "$action" == "preflight" && "$manager" != "user" ]]; then
        report_error "arguments" "--manager só se aplica a --run."
        return 2
    fi
    if [[ ! -f "$probe" ]]; then
        report_error "preflight" "Probe não encontrado: $probe"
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

    if [[ -n "${SUDO_USER:-}" ]] && command -v getent >/dev/null 2>&1; then
        sudo_home="$(getent passwd "$SUDO_USER" | cut -d: -f6 || true)"
        if [[ -n "$sudo_home" && -d "$sudo_home" ]]; then
            download_home="$sudo_home"
        fi
    fi
    download_dir="$download_home/Downloads"
    if [[ -n "${SUDO_USER:-}" && "$EUID" -eq 0 ]]; then
        if [[ ! -d "$download_dir" ]]; then
            if ! mkdir -p "$download_dir" || ! chown "$SUDO_USER" "$download_dir"; then
                report_error "logging" "Não foi possível preparar Downloads para o usuário $SUDO_USER."
                return 2
            fi
        fi
    elif ! mkdir -p "$download_dir"; then
        report_error "logging" "Não foi possível preparar a pasta de logs: $download_dir"
        return 2
    fi
    timestamp="$(date +%Y%m%d-%H%M%S)"
    log_file="$(mktemp "$download_dir/ba-gate-c-$timestamp.XXXXXX.log")" || {
        report_error "logging" "Não foi possível criar um log privado e exclusivo em Downloads."
        return 2
    }
    if [[ -n "${SUDO_USER:-}" && "$EUID" -eq 0 ]] && ! chown "$SUDO_USER" "$log_file"; then
        rm -f -- "$log_file"
        report_error "logging" "Não foi possível atribuir o log ao usuário $SUDO_USER."
        return 2
    fi
    log_name="${log_file##*/}"
    log_id="${log_name#ba-gate-c-$timestamp.}"
    log_id="${log_id%.log}"
    unit="ba-gate-c-$timestamp-$log_id.scope"

    printf 'BA GATE C RUNNER\n'
    printf 'action: %s\nmanager: %s\nlog: %s\n' "$action" "$manager" "$log_file"

    if [[ "$action" == "preflight" ]]; then
        if "$python_bin" "$probe" --preflight >"$log_file" 2>&1; then
            rc=0
        else
            rc=$?
        fi
    else
        if ! command -v systemd-run >/dev/null 2>&1; then
            printf '%s\n' "ERROR [BA-GATE-C/preflight]: systemd-run não encontrado." >"$log_file"
            rc=127
        elif [[ "$manager" == "system" && "$EUID" -ne 0 ]]; then
            printf '%s\n' "ERROR [BA-GATE-C/permissions]: --manager system requer execução explícita com sudo." >"$log_file"
            rc=2
        else
            systemd_args=(systemd-run --scope --unit="$unit"
                --property=MemoryHigh=3G
                --property=MemoryMax=4G
                --property=MemorySwapMax=0)
            if [[ "$manager" == "user" ]]; then
                systemd_args=(systemd-run --user --scope --unit="$unit"
                    --property=MemoryHigh=3G
                    --property=MemoryMax=4G
                    --property=MemorySwapMax=0)
            fi
            if "${systemd_args[@]}" -- "$python_bin" "$probe" --probe >"$log_file" 2>&1; then
                rc=0
            else
                rc=$?
            fi
        fi
    fi

    summary="$(grep '^SUMMARY:' "$log_file" | tail -n 1 || true)"
    last_error="$(grep '^ERROR ' "$log_file" | tail -n 1 || true)"
    if [[ -n "$last_error" ]]; then
        printf '%s\n' "$last_error" >&2
    fi
    if [[ -n "$summary" ]]; then
        printf '%s\n' "$summary"
    else
        report_error "execution" "Nenhum resumo foi produzido; consulte as últimas linhas do log."
        tail -n 12 "$log_file" >&2 || true
    fi

    if ((rc != 0)); then
        report_error "execution" "Etapa '$action' falhou (status=$rc). Log: $log_file"
    fi
    printf 'RESULT: %s\nLOG: %s\n' "$([[ $rc -eq 0 ]] && printf PASS || printf FAIL)" "$log_file"
    return "$rc"
}

main "$@"
