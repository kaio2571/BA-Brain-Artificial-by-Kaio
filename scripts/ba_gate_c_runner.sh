#!/usr/bin/env bash
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
set -Eeuo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
repo_root="$(cd -- "$script_dir/.." && pwd -P)"
probe="$repo_root/scripts/ba_gate_c_memory_probe.py"

action=""
manager="user"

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

while (($#)); do
    case "$1" in
        --preflight)
            [[ -z "$action" ]] || { echo "Escolha apenas uma ação." >&2; exit 2; }
            action="preflight"
            shift
            ;;
        --run)
            [[ -z "$action" ]] || { echo "Escolha apenas uma ação." >&2; exit 2; }
            action="run"
            shift
            ;;
        --manager)
            (($# >= 2)) || { echo "--manager exige user ou system." >&2; exit 2; }
            manager="$2"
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

[[ -n "$action" ]] || { usage >&2; exit 2; }
[[ "$manager" == "user" || "$manager" == "system" ]] || {
    echo "Manager inválido: use user ou system." >&2
    exit 2
}
[[ -f "$probe" ]] || { echo "Probe não encontrado: $probe" >&2; exit 2; }
command -v python3 >/dev/null 2>&1 || { echo "python3 não encontrado." >&2; exit 2; }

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
log_file="$download_dir/ba-gate-c-$timestamp.log"
unit="ba-gate-c-$timestamp.scope"

set +e
if [[ "$action" == "preflight" ]]; then
    python3 "$probe" --preflight >"$log_file" 2>&1
    rc=$?
else
    command -v systemd-run >/dev/null 2>&1
    rc=$?
    if ((rc == 0)); then
        if [[ "$manager" == "system" && "$EUID" -ne 0 ]]; then
            printf '%s\n' "ERROR: --manager system requer execução explícita com sudo." >"$log_file"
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
            "${systemd_args[@]}" -- python3 "$probe" --probe >"$log_file" 2>&1
            rc=$?
        fi
    else
        printf '%s\n' "ERROR: systemd-run não encontrado." >"$log_file"
        rc=127
    fi
fi
set -e

summary="$(grep '^SUMMARY:' "$log_file" | tail -n 1 || true)"
if [[ -n "$summary" ]]; then
    printf '%s\n' "$summary"
else
    echo "Nenhum resumo foi produzido; últimas linhas do log:"
    tail -n 12 "$log_file"
fi
printf 'EXIT CODE: %s\nLOG: %s\n' "$rc" "$log_file"
exit "$rc"
