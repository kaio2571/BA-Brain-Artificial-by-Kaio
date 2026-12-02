#!/usr/bin/env python3
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
"""Bounded, evidence-producing cgroup-v2 memory probe for the BA Gate C.

Library functions raise typed exceptions for their callers to handle. Only the
CLI boundary formats an error; the Python runtime preserves a failing process
status for shell runners and CI without an explicit process-termination call.
"""
from __future__ import annotations

import argparse
import gc
import json
import mmap
import os
import platform
import shutil
import sys
import time
import traceback
from pathlib import Path, PurePosixPath
from typing import Any

CGROUP_ROOT = Path("/sys/fs/cgroup")
DEFAULT_HIGH_BYTES = 3 * 1024**3
DEFAULT_MAX_BYTES = 4 * 1024**3
DEFAULT_SWAP_BYTES = 0
DEFAULT_ALLOCATION_BYTES = 16 * 1024**2
OOM_KEYS = ("oom", "oom_kill", "oom_group_kill")


class GateCProbeError(RuntimeError):
    """A required Gate C precondition or physical assertion failed."""


class GateCCommandFailure(RuntimeError):
    """A CLI-boundary failure that has already been classified for the user."""

    def __init__(self, stage: str, message: str) -> None:
        super().__init__(message)
        self.stage = stage


class HelpRequested(Exception):
    """Internal control flow for argparse help without terminating the process."""


class NonExitingArgumentParser(argparse.ArgumentParser):
    """Argument parser that reports errors through the common CLI handler."""

    def exit(self, status: int = 0, message: str | None = None) -> None:
        if message:
            self._print_message(message, sys.stderr if status else sys.stdout)
        if status == 0:
            raise HelpRequested()
        raise GateCCommandFailure("arguments", (message or "Argumentos inválidos.").strip())

    def error(self, message: str) -> None:
        self.print_usage(sys.stderr)
        raise GateCCommandFailure("arguments", message)


def parse_unified_cgroup(contents: str) -> str:
    """Return the absolute cgroup-v2 path from /proc/self/cgroup."""
    for line in contents.splitlines():
        fields = line.split(":", 2)
        if len(fields) != 3 or fields[0] != "0" or fields[1] != "":
            continue
        path = PurePosixPath(fields[2])
        if not path.is_absolute() or ".." in path.parts:
            raise GateCProbeError("Caminho cgroup v2 inválido ou inseguro.")
        return str(path)
    raise GateCProbeError("Processo não está em uma hierarquia cgroup v2 unificada.")


def resolve_cgroup_dir(cgroup_root: Path, cgroup_path: str) -> Path:
    """Resolve a cgroup path and reject traversal or symlink escape."""
    root = cgroup_root.resolve(strict=True)
    relative = PurePosixPath(cgroup_path)
    if not relative.is_absolute() or ".." in relative.parts:
        raise GateCProbeError("Caminho cgroup precisa ser absoluto e sem '..'.")
    target = (root / Path(*relative.parts[1:])).resolve(strict=True)
    if target != root and root not in target.parents:
        raise GateCProbeError("Caminho cgroup escapou da raiz montada.")
    if not target.is_dir():
        raise GateCProbeError("O caminho cgroup resolvido não é um diretório.")
    return target


def parse_limit(value: str) -> int | None:
    """Parse cgroup memory limit syntax; 'max' stays explicitly unbounded."""
    normalized = value.strip()
    if normalized == "max":
        return None
    try:
        parsed = int(normalized, 10)
    except ValueError as exc:
        raise GateCProbeError(f"Limite cgroup inválido: {normalized!r}.") from exc
    if parsed < 0:
        raise GateCProbeError("Limite cgroup não pode ser negativo.")
    return parsed


def parse_memory_events(contents: str) -> dict[str, int]:
    events: dict[str, int] = {}
    for line in contents.splitlines():
        fields = line.split()
        if len(fields) != 2 or not fields[0].isidentifier():
            raise GateCProbeError("Formato inesperado em memory.events.")
        try:
            value = int(fields[1], 10)
        except ValueError as exc:
            raise GateCProbeError("Contador inválido em memory.events.") from exc
        if value < 0:
            raise GateCProbeError("Contador memory.events negativo.")
        if fields[0] in events:
            raise GateCProbeError("Contador duplicado em memory.events.")
        events[fields[0]] = value
    return events


def read_cgroup_metrics(cgroup_dir: Path) -> dict[str, Any]:
    def read(name: str) -> str:
        path = cgroup_dir / name
        try:
            return path.read_text(encoding="ascii").strip()
        except OSError as exc:
            raise GateCProbeError(f"Não foi possível ler {path}: {exc}") from exc

    try:
        current = int(read("memory.current"), 10)
    except ValueError as exc:
        raise GateCProbeError("memory.current não contém um inteiro válido.") from exc
    if current < 0:
        raise GateCProbeError("memory.current não pode ser negativo.")

    local_events = cgroup_dir / "memory.events.local"
    events_path = local_events if local_events.is_file() else cgroup_dir / "memory.events"
    try:
        events = parse_memory_events(events_path.read_text(encoding="ascii"))
    except OSError as exc:
        raise GateCProbeError(f"Não foi possível ler {events_path}: {exc}") from exc

    return {
        "memory_current": current,
        "memory_max": parse_limit(read("memory.max")),
        "memory_high": parse_limit(read("memory.high")),
        "memory_swap_max": parse_limit(read("memory.swap.max")),
        "memory_events": events,
    }


def validate_scope_contract(
    cgroup_path: str,
    metrics: dict[str, Any],
    *,
    expected_high: int = DEFAULT_HIGH_BYTES,
    expected_max: int = DEFAULT_MAX_BYTES,
    expected_swap: int = DEFAULT_SWAP_BYTES,
) -> None:
    unit_name = PurePosixPath(cgroup_path).name
    if not unit_name.startswith("ba-gate-c-") or not unit_name.endswith(".scope"):
        raise GateCProbeError(
            f"Processo não está no escopo isolado esperado: {unit_name!r}."
        )
    expected = {
        "memory_high": expected_high,
        "memory_max": expected_max,
        "memory_swap_max": expected_swap,
    }
    for key, wanted in expected.items():
        actual = metrics.get(key)
        if actual != wanted:
            raise GateCProbeError(
                f"{key} efetivo divergente: esperado={wanted}, observado={actual!r}."
            )
    if metrics["memory_current"] > expected_max:
        raise GateCProbeError("memory.current já excede MemoryMax antes da alocação.")


def discover_current_cgroup() -> tuple[str, Path]:
    try:
        contents = Path("/proc/self/cgroup").read_text(encoding="ascii")
    except OSError as exc:
        raise GateCProbeError(f"Não foi possível ler /proc/self/cgroup: {exc}") from exc
    cgroup_path = parse_unified_cgroup(contents)
    return cgroup_path, resolve_cgroup_dir(CGROUP_ROOT, cgroup_path)


def preflight() -> dict[str, Any]:
    issues: list[str] = []
    systemd_run = shutil.which("systemd-run")
    if sys.platform != "linux":
        issues.append("O Gate C requer Linux.")
    if not (CGROUP_ROOT / "cgroup.controllers").is_file():
        issues.append("cgroup v2 não está montado em /sys/fs/cgroup.")
    if systemd_run is None:
        issues.append("systemd-run não foi encontrado no PATH.")

    report: dict[str, Any] = {
        "gate": "BA-Gate-C",
        "stage": "preflight",
        "kernel": platform.release(),
        "architecture": platform.machine(),
        "python": platform.python_version(),
        "systemd_run": systemd_run,
        "boot_id": None,
        "cgroup_path": None,
        "cgroup_metrics": None,
        "issues": issues,
    }
    try:
        report["boot_id"] = Path("/proc/sys/kernel/random/boot_id").read_text(
            encoding="ascii"
        ).strip()
        cgroup_path, cgroup_dir = discover_current_cgroup()
        report["cgroup_path"] = cgroup_path
        report["cgroup_metrics"] = read_cgroup_metrics(cgroup_dir)
    except (OSError, GateCProbeError) as exc:
        issues.append(str(exc))

    report["ready"] = not issues
    return report


def _wait_for_current(
    cgroup_dir: Path,
    predicate,
    *,
    timeout_seconds: float,
    poll_seconds: float = 0.05,
) -> tuple[bool, int, int]:
    deadline = time.monotonic() + timeout_seconds
    last = -1
    peak = -1
    while True:
        metrics = read_cgroup_metrics(cgroup_dir)
        last = int(metrics["memory_current"])
        peak = max(peak, last)
        if predicate(last):
            return True, last, peak
        if time.monotonic() >= deadline:
            return False, last, peak
        time.sleep(poll_seconds)


def run_probe(allocation_bytes: int = DEFAULT_ALLOCATION_BYTES) -> dict[str, Any]:
    if allocation_bytes < mmap.PAGESIZE or allocation_bytes > 256 * 1024**2:
        raise GateCProbeError("Alocação deve estar entre 1 página e 256 MiB.")
    if allocation_bytes % mmap.PAGESIZE != 0:
        raise GateCProbeError("Alocação deve ser múltipla do tamanho da página.")

    cgroup_path, cgroup_dir = discover_current_cgroup()
    initial_metrics = read_cgroup_metrics(cgroup_dir)
    validate_scope_contract(cgroup_path, initial_metrics)
    baseline = int(initial_metrics["memory_current"])
    events_before = dict(initial_metrics["memory_events"])

    region = None
    charged = False
    charged_current = baseline
    peak_current = baseline
    try:
        region = mmap.mmap(
            -1,
            allocation_bytes,
            flags=mmap.MAP_PRIVATE | mmap.MAP_ANONYMOUS,
            prot=mmap.PROT_READ | mmap.PROT_WRITE,
        )
        page_size = mmap.PAGESIZE
        for offset in range(0, allocation_bytes, page_size):
            region[offset] = 0xA5

        minimum_charge = allocation_bytes - max(page_size * 2, allocation_bytes // 20)
        charged, charged_current, peak_current = _wait_for_current(
            cgroup_dir,
            lambda current: current >= baseline + minimum_charge,
            timeout_seconds=3.0,
        )
    finally:
        if region is not None:
            region.close()
        gc.collect()

    if not charged:
        raise GateCProbeError(
            "memory.current não refletiu a alocação tocada: "
            f"baseline={baseline}, observado={charged_current}, "
            f"mínimo_esperado={baseline + minimum_charge}."
        )

    release_tolerance = max(4 * 1024**2, allocation_bytes // 8)
    recovered, recovered_current, release_peak = _wait_for_current(
        cgroup_dir,
        lambda current: current <= baseline + release_tolerance,
        timeout_seconds=5.0,
    )
    final_metrics = read_cgroup_metrics(cgroup_dir)
    events_after = dict(final_metrics["memory_events"])

    changed_oom = {
        key: {
            "before": events_before.get(key, 0),
            "after": events_after.get(key, 0),
        }
        for key in OOM_KEYS
        if events_after.get(key, 0) > events_before.get(key, 0)
    }
    if not recovered:
        raise GateCProbeError(
            "A memória não retornou ao intervalo de recuperação: "
            f"baseline={baseline}, final={recovered_current}, "
            f"tolerância={release_tolerance}."
        )
    if changed_oom:
        raise GateCProbeError(f"Contadores OOM aumentaram durante o teste: {changed_oom}")

    return {
        "gate": "BA-Gate-C",
        "stage": "bounded-memory-probe",
        "success": True,
        "kernel": platform.release(),
        "architecture": platform.machine(),
        "boot_id": Path("/proc/sys/kernel/random/boot_id").read_text(
            encoding="ascii"
        ).strip(),
        "cgroup_path": cgroup_path,
        "limits_bytes": {
            "memory_high": DEFAULT_HIGH_BYTES,
            "memory_max": DEFAULT_MAX_BYTES,
            "memory_swap_max": DEFAULT_SWAP_BYTES,
        },
        "allocation_bytes": allocation_bytes,
        "page_size": mmap.PAGESIZE,
        "memory_current_baseline": baseline,
        "memory_current_after_touch": charged_current,
        "memory_current_peak_observed": max(peak_current, release_peak),
        "memory_current_after_release": recovered_current,
        "release_tolerance_bytes": release_tolerance,
        "memory_events_before": events_before,
        "memory_events_after": events_after,
        "oom_counters_unchanged": True,
    }


def main() -> None:
    parser = NonExitingArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--preflight", action="store_true")
    mode.add_argument("--probe", action="store_true")
    parser.add_argument("--allocation-bytes", type=int, default=DEFAULT_ALLOCATION_BYTES)

    try:
        args = parser.parse_args()
    except HelpRequested:
        return

    if args.preflight:
        report = preflight()
        print(json.dumps(report, ensure_ascii=False, sort_keys=True))
        if report["ready"]:
            print("SUMMARY: PREFLIGHT PASS — ambiente Linux/cgroup v2 detectado.")
            return
        raise GateCCommandFailure(
            "preflight",
            "; ".join(report["issues"]) or "Ambiente não está pronto para o Gate C.",
        )

    try:
        report = run_probe(args.allocation_bytes)
    except (GateCProbeError, OSError, ValueError, OverflowError) as exc:
        raise GateCCommandFailure("bounded-memory-probe", str(exc)) from None

    print(json.dumps(report, ensure_ascii=False, sort_keys=True))
    print(
        "SUMMARY: GATE C PASS — limites confirmados, mmap cobrado, "
        "memória liberada e contadores OOM inalterados."
    )


def _friendly_exception_hook(
    exc_type: type[BaseException], exc: BaseException, traceback
) -> None:
    if issubclass(exc_type, GateCCommandFailure):
        stage = exc.stage if isinstance(exc, GateCCommandFailure) else "unknown"
        print(f"ERROR [BA-GATE-C/{stage}]: {exc}", file=sys.stderr)
        print("SUMMARY: GATE C FAIL — evidência física não aprovada.", file=sys.stderr)
        return
    if issubclass(exc_type, Exception):
        print(
            f"ERROR [BA-GATE-C/unhandled]: {exc_type.__name__}: {exc}",
            file=sys.stderr,
        )
        print("SUMMARY: GATE C FAIL — erro não tratado no limite do CLI.", file=sys.stderr)
        if os.environ.get("BA_DEBUG_ERRORS") == "1":
            traceback.print_exception(exc_type, exc, traceback)
        return
    sys.__excepthook__(exc_type, exc, traceback)


if __name__ == "__main__":
    sys.excepthook = _friendly_exception_hook
    main()
