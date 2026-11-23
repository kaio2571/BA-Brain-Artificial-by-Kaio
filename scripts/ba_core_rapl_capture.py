#!/usr/bin/env python3
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
"""Read-only paired Intel RAPL collector for the BA Core energy benchmark.

The collector stores raw counter brackets. It never writes sysfs, changes CPU/GPU
configuration, runs the benchmark as root, or converts package energy into
per-device energy attribution.
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import math
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import time
from collections.abc import Sequence
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

REPOSITORY_ROOT = Path(__file__).resolve().parents[1]
RAPL_ROOT = Path("/sys/class/powercap")
REGIONS = 4096
ITERATIONS = 4000
RECORD_SCHEMA_VERSION = 1
BENCHMARK_SCHEMA_VERSION = "2"
DEFAULT_IDLE_SECONDS = 5.0


@dataclass(frozen=True)
class Workload:
    mechanism: str
    profile: str | None
    topology: str
    edges: int

    @property
    def label(self) -> str:
        return f"{self.mechanism}/{self.profile}" if self.profile else self.mechanism


WORKLOADS = (
    Workload("world.transport_signals", None, "sparse_line", REGIONS - 1),
    Workload("signal_ecology.step", None, "sparse_line", REGIONS - 1),
    Workload("homeostasis.step", None, "independent_regions", 0),
    Workload("allostasis.step", "subthreshold", "independent_regions", 0),
    Workload("allostasis.step", "adaptive-cycle", "independent_regions", 0),
)

CSV_FIELDS = (
    "record_schema_version",
    "source_revision",
    "mechanism",
    "allostasis_profile",
    "topology",
    "regions",
    "edges",
    "iterations",
    "stateful_iterations",
    "resets_fixture_each_iteration",
    "pair_index",
    "idle_elapsed_ns",
    "idle_package_start_uj",
    "idle_package_end_uj",
    "idle_package_delta_uj",
    "idle_nested_core_start_uj",
    "idle_nested_core_end_uj",
    "idle_nested_core_delta_uj",
    "active_elapsed_ns",
    "active_package_start_uj",
    "active_package_end_uj",
    "active_package_delta_uj",
    "active_nested_core_start_uj",
    "active_nested_core_end_uj",
    "active_nested_core_delta_uj",
    "package_max_energy_range_uj",
    "nested_core_max_energy_range_uj",
    "benchmark_elapsed_ns",
    "benchmark_mean_ns_per_step",
    "incremental_package_energy_j",
    "incremental_nested_core_energy_j",
    "nested_core_delta_leq_package",
    "profile_eligible",
)


@dataclass(frozen=True)
class RaplDomain:
    name: str
    directory: Path
    energy_path: Path
    max_range_uj: int


@dataclass(frozen=True)
class CounterReading:
    package_uj: int
    nested_core_uj: int


@dataclass(frozen=True)
class Bracket:
    elapsed_ns: int
    start: CounterReading
    end: CounterReading
    benchmark_stdout: str | None = None


def git_output(*args: str) -> str:
    result = subprocess.run(
        ["git", "-C", str(REPOSITORY_ROOT), *args],
        check=True,
        capture_output=True,
        text=True,
    )
    return result.stdout.strip()


def require_clean_source_tree() -> str:
    status = git_output("status", "--porcelain=v1", "--untracked-files=all")
    if status:
        raise RuntimeError(
            "A árvore Git precisa estar limpa antes da coleta. "
            "Salve ou descarte as alterações e execute novamente."
        )
    revision = git_output("rev-parse", "--verify", "HEAD")
    if not re.fullmatch(r"[0-9a-fA-F]{40}", revision):
        raise RuntimeError(f"SHA Git inválido: {revision!r}")
    return revision.lower()


def sudo_read(path: Path) -> str:
    result = subprocess.run(
        ["sudo", "-n", "cat", str(path)],
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        detail = result.stderr.strip() or f"exit code {result.returncode}"
        raise RuntimeError(f"Não foi possível ler {path}: {detail}")
    return result.stdout.strip()


def discover_rapl_domains() -> tuple[RaplDomain, RaplDomain]:
    if not RAPL_ROOT.is_dir():
        raise RuntimeError(f"Diretório RAPL ausente: {RAPL_ROOT}")

    entries = sorted(path for path in RAPL_ROOT.glob("intel-rapl:*") if path.is_dir())
    named: list[tuple[Path, str]] = []
    for entry in entries:
        name_file = entry / "name"
        if name_file.is_file():
            try:
                named.append((entry, sudo_read(name_file)))
            except RuntimeError:
                continue

    packages = [(path, name) for path, name in named if name.startswith("package-")]
    if len(packages) != 1:
        raise RuntimeError(
            "Esperado exatamente um domínio Intel RAPL package; "
            f"encontrados {len(packages)}: {[name for _, name in packages]}"
        )

    package_path, package_name = packages[0]
    nested_cores = [
        (path, name)
        for path, name in named
        if name == "core" and path.resolve().parent == package_path.resolve()
    ]
    if len(nested_cores) != 1:
        raise RuntimeError(
            "Esperado exatamente um domínio RAPL 'core' aninhado no package; "
            f"encontrados {len(nested_cores)}"
        )

    core_path, core_name = nested_cores[0]

    def make_domain(path: Path, name: str) -> RaplDomain:
        energy_path = path / "energy_uj"
        max_path = path / "max_energy_range_uj"
        max_range = int(sudo_read(max_path))
        if max_range <= 0:
            raise RuntimeError(f"Faixa máxima RAPL inválida em {max_path}")
        if not energy_path.is_file():
            raise RuntimeError(f"Contador RAPL ausente: {energy_path}")
        return RaplDomain(name, path, energy_path, max_range)

    package_domain = make_domain(package_path, package_name)
    core_domain = make_domain(core_path, core_name)
    if package_domain.max_range_uj != core_domain.max_range_uj:
        raise RuntimeError(
            "Os contadores package/core usam faixas máximas diferentes; "
            "a representação atual do perfil BA exige uma faixa comum."
        )
    return package_domain, core_domain


def read_counters(package: RaplDomain, core: RaplDomain) -> CounterReading:
    result = subprocess.run(
        [
            "sudo",
            "-n",
            "cat",
            str(package.energy_path),
            str(core.energy_path),
        ],
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        detail = result.stderr.strip() or f"exit code {result.returncode}"
        raise RuntimeError(f"Não foi possível ler os contadores RAPL: {detail}")
    readings = result.stdout.splitlines()
    if len(readings) != 2:
        raise RuntimeError("Leitura RAPL retornou quantidade inesperada de valores")
    return CounterReading(
        package_uj=int(readings[0]),
        nested_core_uj=int(readings[1]),
    )


def counter_delta(start: int, end: int, max_range_uj: int) -> int:
    """Return a single wrap-corrected counter delta."""
    if max_range_uj <= 0 or start < 0 or end < 0:
        raise ValueError("Counter values and maximum range must be non-negative")
    if start >= max_range_uj or end >= max_range_uj:
        raise ValueError("Counter reading is outside its declared range")
    return (end - start) % max_range_uj


def incremental_energy_j(
    idle_energy_uj: int,
    idle_elapsed_ns: int,
    active_energy_uj: int,
    active_elapsed_ns: int,
) -> float:
    """Subtract the paired idle average power over this active bracket duration."""
    if min(idle_energy_uj, active_energy_uj) < 0:
        raise ValueError("Energy deltas must be non-negative")
    if idle_elapsed_ns <= 0 or active_elapsed_ns <= 0:
        raise ValueError("Bracket durations must be positive")
    idle_power_w = (idle_energy_uj / 1_000_000.0) / (idle_elapsed_ns / 1_000_000_000.0)
    active_energy_j = active_energy_uj / 1_000_000.0
    active_seconds = active_elapsed_ns / 1_000_000_000.0
    return active_energy_j - idle_power_w * active_seconds


def parse_benchmark_output(
    output: str,
    workload: Workload,
    source_revision: str,
    *,
    regions: int = REGIONS,
    iterations: int = ITERATIONS,
) -> dict[str, str]:
    rows = list(csv.reader(io.StringIO(output)))
    if len(rows) != 2:
        raise ValueError(f"Esperado cabeçalho e uma linha CSV; recebidas {len(rows)} linhas")
    header, values = rows
    record = dict(zip(header, values, strict=True))
    expected = {
        "record_schema_version": BENCHMARK_SCHEMA_VERSION,
        "mechanism": workload.mechanism,
        "allostasis_profile": workload.profile or "n/a",
        "topology": workload.topology,
        "regions": str(regions),
        "edges": str(workload.edges),
        "iterations": str(iterations),
        "stateful_iterations": "true",
        "resets_fixture_each_iteration": "false",
        "source_revision": source_revision,
    }
    for field, value in expected.items():
        if record.get(field) != value:
            raise ValueError(
                f"Identidade do benchmark divergente em {field}: "
                f"esperado {value!r}, recebido {record.get(field)!r}"
            )
    if (
        len(record) != len(header)
        or "elapsed_ns" not in record
        or "mean_ns_per_step" not in record
    ):
        raise ValueError("Registro CSV do benchmark incompleto")
    try:
        elapsed_ns = int(record["elapsed_ns"])
        mean_ns_per_step = float(record["mean_ns_per_step"])
    except (KeyError, ValueError) as error:
        raise ValueError("Tempos do benchmark precisam ser numéricos") from error
    if (
        elapsed_ns <= 0
        or not math.isfinite(mean_ns_per_step)
        or mean_ns_per_step <= 0.0
    ):
        raise ValueError("Tempos do benchmark precisam ser finitos e positivos")
    return record


def rotated_workloads(round_index: int) -> tuple[Workload, ...]:
    offset = round_index % len(WORKLOADS)
    return WORKLOADS[offset:] + WORKLOADS[:offset]


def measure_bracket(
    package: RaplDomain,
    core: RaplDomain,
    *,
    idle_seconds: float | None = None,
    benchmark_command: Sequence[str] | None = None,
) -> Bracket:
    start_ns = time.monotonic_ns()
    start = read_counters(package, core)
    stdout: str | None = None

    if benchmark_command is None:
        assert idle_seconds is not None
        time.sleep(idle_seconds)
    else:
        result = subprocess.run(
            list(benchmark_command),
            cwd=REPOSITORY_ROOT,
            check=False,
            capture_output=True,
            text=True,
        )
        if result.returncode != 0:
            raise RuntimeError(
                "energy_benchmark falhou: "
                + (result.stderr.strip() or f"exit code {result.returncode}")
            )
        stdout = result.stdout

    end = read_counters(package, core)
    elapsed_ns = time.monotonic_ns() - start_ns
    if elapsed_ns <= 0:
        raise RuntimeError("Relógio monotônico retornou duração inválida")
    return Bracket(elapsed_ns, start, end, stdout)


def bracket_deltas(
    bracket: Bracket,
    package: RaplDomain,
    core: RaplDomain,
) -> tuple[int, int]:
    return (
        counter_delta(
            bracket.start.package_uj,
            bracket.end.package_uj,
            package.max_range_uj,
        ),
        counter_delta(
            bracket.start.nested_core_uj,
            bracket.end.nested_core_uj,
            core.max_range_uj,
        ),
    )


def benchmark_command(
    binary: Path,
    workload: Workload,
    *,
    regions: int = REGIONS,
    iterations: int = ITERATIONS,
) -> list[str]:
    command = [
        str(binary),
        "--mechanism",
        workload.mechanism,
        "--regions",
        str(regions),
        "--iterations",
        str(iterations),
    ]
    if workload.profile is not None:
        command.extend(["--allostasis-profile", workload.profile])
    return command


def read_optional(path: Path) -> str | None:
    try:
        return path.read_text(encoding="utf-8").strip()
    except OSError:
        return None


def parse_meminfo() -> dict[str, int]:
    values: dict[str, int] = {}
    try:
        lines = Path("/proc/meminfo").read_text(encoding="ascii").splitlines()
    except OSError:
        return values
    for line in lines:
        match = re.match(r"^(MemTotal|MemAvailable):\s+(\d+)\s+kB$", line)
        if match:
            values[match.group(1)] = int(match.group(2)) * 1024
    return values


def command_output(*command: str) -> str | None:
    result = subprocess.run(
        list(command), check=False, capture_output=True, text=True
    )
    return result.stdout.strip() if result.returncode == 0 else None


def os_pretty_name() -> str:
    try:
        for line in Path("/etc/os-release").read_text(encoding="utf-8").splitlines():
            if line.startswith("PRETTY_NAME="):
                return line.split("=", 1)[1].strip().strip('"')
    except OSError:
        pass
    return platform.system()


def host_snapshot(package: RaplDomain, core: RaplDomain) -> dict[str, Any]:
    cpu_model = "unknown"
    try:
        for line in Path("/proc/cpuinfo").read_text(encoding="utf-8").splitlines():
            if line.lower().startswith("model name"):
                cpu_model = line.split(":", 1)[1].strip()
                break
    except OSError:
        pass

    cpu_root = Path("/sys/devices/system/cpu")
    physical_ids: set[tuple[str, str]] = set()
    try:
        for core_id in cpu_root.glob("cpu[0-9]*/topology/core_id"):
            physical_id = read_optional(core_id.parent / "physical_package_id") or "0"
            local_core_id = read_optional(core_id) or "unknown"
            physical_ids.add((physical_id, local_core_id))
    except OSError:
        pass

    governor = read_optional(Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"))
    epp = read_optional(
        Path("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference")
    )
    scaling_driver = read_optional(
        Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_driver")
    )
    driver_mode = read_optional(Path("/sys/devices/system/cpu/intel_pstate/status"))
    rustc_version = command_output("rustc", "--version")
    cargo_version = command_output("cargo", "--version")
    rustc_verbose = command_output("rustc", "-vV") or ""
    target_triple = next(
        (
            line.split(":", 1)[1].strip()
            for line in rustc_verbose.splitlines()
            if line.startswith("host:")
        ),
        None,
    )
    memory = parse_meminfo()
    sensors_output = None
    sensors_bin = shutil.which("sensors")
    if sensors_bin:
        sensor_result = subprocess.run(
            [sensors_bin], check=False, capture_output=True, text=True
        )
        if sensor_result.returncode == 0:
            sensors_output = sensor_result.stdout.strip()

    return {
        "cpu_model": cpu_model,
        "physical_cores_observed": len(physical_ids) or None,
        "logical_threads": os.cpu_count(),
        "memory_bytes": memory,
        "detected_ram_bytes": memory.get("MemTotal"),
        "ram_layout_captured": False,
        "os": os_pretty_name(),
        "kernel": platform.release(),
        "architecture": platform.machine(),
        "rustc_version": rustc_version,
        "cargo_version": cargo_version,
        "target_triple": target_triple,
        "cpu_scaling_driver": scaling_driver,
        "cpu_driver_mode": driver_mode,
        "python_version": platform.python_version(),
        "cpu_governor": governor,
        "energy_performance_preference": epp,
        "load_average": list(os.getloadavg()) if hasattr(os, "getloadavg") else None,
        "rapl_domains": {
            "package": {
                "name": package.name,
                "directory": str(package.directory),
                "energy_path": str(package.energy_path),
                "max_energy_range_uj": package.max_range_uj,
            },
            "nested_core": {
                "name": core.name,
                "directory": str(core.directory),
                "energy_path": str(core.energy_path),
                "max_energy_range_uj": core.max_range_uj,
                "nested_inside_package": True,
            },
        },
        "sensors_snapshot_before_collection": sensors_output,
    }


def atomic_write_json(path: Path, payload: dict[str, Any]) -> None:
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_text(
        json.dumps(payload, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    temporary.replace(path)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Coleta pareada e somente de leitura de energia RAPL para BA Core."
    )
    parser.add_argument(
        "--pairs",
        type=int,
        default=5,
        help="Pares idle/active por workload (mínimo 3).",
    )
    parser.add_argument(
        "--idle-seconds",
        type=float,
        default=DEFAULT_IDLE_SECONDS,
        help="Duração alvo de cada bracket idle; o tempo efetivo é sempre medido.",
    )
    parser.add_argument(
        "--output",
        type=Path,
        help="CSV de saída. Padrão: /tmp/ba-core-rapl-v1-<SHA>.csv",
    )
    parser.add_argument(
        "--preflight",
        action="store_true",
        help="Verifica Git, build, SHA e domínios RAPL sem coletar pares.",
    )
    return parser


def run_collection(args: argparse.Namespace) -> Path | None:
    if not sys.platform.startswith("linux"):
        raise RuntimeError("O coletor requer Linux.")
    if args.pairs < 3:
        raise ValueError("--pairs precisa ser >= 3 para uma série inicial válida.")
    if not math.isfinite(args.idle_seconds) or args.idle_seconds <= 0:
        raise ValueError("--idle-seconds precisa ser finito e positivo.")

    revision = require_clean_source_tree()
    subprocess.run(["sudo", "-v"], check=True)
    package, core = discover_rapl_domains()

    build_command = [
        "cargo",
        "build",
        "--release",
        "--manifest-path",
        "ba_core/Cargo.toml",
        "--example",
        "energy_benchmark",
    ]
    subprocess.run(build_command, cwd=REPOSITORY_ROOT, check=True)
    binary = REPOSITORY_ROOT / "ba_core/target/release/examples/energy_benchmark"
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise RuntimeError(f"Binário release não encontrado ou não executável: {binary}")

    smoke_workload = Workload(
        "signal_ecology.step", None, "sparse_line", 63
    )
    smoke_result = subprocess.run(
        benchmark_command(binary, smoke_workload, regions=64, iterations=10),
        cwd=REPOSITORY_ROOT,
        check=False,
        capture_output=True,
        text=True,
    )
    if smoke_result.returncode != 0:
        raise RuntimeError(
            "Smoke test do benchmark falhou: " + smoke_result.stderr.strip()
        )
    parse_benchmark_output(
        smoke_result.stdout, smoke_workload, revision, regions=64, iterations=10
    )

    if args.preflight:
        report = {
            "status": "preflight_passed",
            "source_revision": revision,
            "package_domain": {
                "name": package.name,
                "energy_path": str(package.energy_path),
                "max_energy_range_uj": package.max_range_uj,
            },
            "nested_core_domain": {
                "name": core.name,
                "energy_path": str(core.energy_path),
                "max_energy_range_uj": core.max_range_uj,
                "nested_inside_package": True,
            },
            "host": host_snapshot(package, core),
        }
        print(json.dumps(report, indent=2, sort_keys=True))
        print("PRE-FLIGHT APROVADO: nenhum bracket de energia foi coletado.")
        return None

    output = args.output or Path("/tmp") / f"ba-core-rapl-v1-{revision}.csv"
    output = output.expanduser().resolve()
    metadata_path = output.with_suffix(".meta.json")
    if output.exists() or metadata_path.exists():
        raise FileExistsError(
            f"Saída já existe ({output} ou {metadata_path}); escolha outro --output."
        )
    output.parent.mkdir(parents=True, exist_ok=True)

    metadata: dict[str, Any] = {
        "record_schema_version": RECORD_SCHEMA_VERSION,
        "status": "in_progress",
        "source_revision": revision,
        "recorded_at_utc": datetime.now(UTC).isoformat(),
        "benchmark_schema_version": BENCHMARK_SCHEMA_VERSION,
        "benchmark_binary": str(binary),
        "benchmark_profile": "release",
        "regions": REGIONS,
        "iterations": ITERATIONS,
        "stateful_iterations": True,
        "resets_fixture_each_iteration": False,
        "pairs_per_workload": args.pairs,
        "idle_target_seconds": args.idle_seconds,
        "baseline_method": "paired_idle_average_power_subtraction",
        "energy_scope": "whole_host_cpu_package",
        "nested_core_scope": "nested_subset_of_package_not_additive",
        "host": host_snapshot(package, core),
        "csv_path": str(output),
        "summary": {},
    }
    atomic_write_json(metadata_path, metadata)

    summaries: dict[str, list[dict[str, float]]] = {workload.label: [] for workload in WORKLOADS}
    total = 0

    with output.open("x", newline="", encoding="utf-8") as file_handle:
        writer = csv.DictWriter(file_handle, fieldnames=CSV_FIELDS)
        writer.writeheader()
        file_handle.flush()

        for round_index in range(args.pairs):
            for workload in rotated_workloads(round_index):
                pair_index = round_index + 1
                print(
                    f"[{total + 1}/{args.pairs * len(WORKLOADS)}] "
                    f"{workload.label} pair={pair_index}: idle",
                    flush=True,
                )
                idle = measure_bracket(
                    package, core, idle_seconds=args.idle_seconds
                )
                print(f"  {workload.label} pair={pair_index}: active", flush=True)
                active = measure_bracket(
                    package,
                    core,
                    benchmark_command=benchmark_command(binary, workload),
                )
                assert active.benchmark_stdout is not None
                benchmark_record = parse_benchmark_output(
                    active.benchmark_stdout, workload, revision
                )

                idle_package_delta, idle_core_delta = bracket_deltas(
                    idle, package, core
                )
                active_package_delta, active_core_delta = bracket_deltas(
                    active, package, core
                )
                package_incremental = incremental_energy_j(
                    idle_package_delta,
                    idle.elapsed_ns,
                    active_package_delta,
                    active.elapsed_ns,
                )
                core_incremental = incremental_energy_j(
                    idle_core_delta,
                    idle.elapsed_ns,
                    active_core_delta,
                    active.elapsed_ns,
                )
                core_contained = (
                    idle_core_delta <= idle_package_delta
                    and active_core_delta <= active_package_delta
                )
                eligible = (
                    package_incremental > 0.0
                    and core_incremental > 0.0
                    and core_contained
                )

                row = {
                    "record_schema_version": RECORD_SCHEMA_VERSION,
                    "source_revision": revision,
                    "mechanism": workload.mechanism,
                    "allostasis_profile": workload.profile or "n/a",
                    "topology": workload.topology,
                    "regions": REGIONS,
                    "edges": workload.edges,
                    "iterations": ITERATIONS,
                    "stateful_iterations": True,
                    "resets_fixture_each_iteration": False,
                    "pair_index": pair_index,
                    "idle_elapsed_ns": idle.elapsed_ns,
                    "idle_package_start_uj": idle.start.package_uj,
                    "idle_package_end_uj": idle.end.package_uj,
                    "idle_package_delta_uj": idle_package_delta,
                    "idle_nested_core_start_uj": idle.start.nested_core_uj,
                    "idle_nested_core_end_uj": idle.end.nested_core_uj,
                    "idle_nested_core_delta_uj": idle_core_delta,
                    "active_elapsed_ns": active.elapsed_ns,
                    "active_package_start_uj": active.start.package_uj,
                    "active_package_end_uj": active.end.package_uj,
                    "active_package_delta_uj": active_package_delta,
                    "active_nested_core_start_uj": active.start.nested_core_uj,
                    "active_nested_core_end_uj": active.end.nested_core_uj,
                    "active_nested_core_delta_uj": active_core_delta,
                    "package_max_energy_range_uj": package.max_range_uj,
                    "nested_core_max_energy_range_uj": core.max_range_uj,
                    "benchmark_elapsed_ns": benchmark_record["elapsed_ns"],
                    "benchmark_mean_ns_per_step": benchmark_record["mean_ns_per_step"],
                    "incremental_package_energy_j": f"{package_incremental:.9f}",
                    "incremental_nested_core_energy_j": f"{core_incremental:.9f}",
                    "nested_core_delta_leq_package": core_contained,
                    "profile_eligible": eligible,
                }
                writer.writerow(row)
                file_handle.flush()
                summaries[workload.label].append(
                    {
                        "incremental_package_energy_j": package_incremental,
                        "incremental_nested_core_energy_j": core_incremental,
                        "active_bracket_seconds": active.elapsed_ns / 1_000_000_000.0,
                        "profile_eligible": float(eligible),
                    }
                )
                total += 1
                print(
                    f"  package incremental={package_incremental:.6f} J; "
                    f"nested-core incremental={core_incremental:.6f} J; "
                    f"profile_eligible={eligible}",
                    flush=True,
                )

    final_summary: dict[str, Any] = {}
    for label, samples in summaries.items():
        package_values = [item["incremental_package_energy_j"] for item in samples]
        core_values = [item["incremental_nested_core_energy_j"] for item in samples]
        package_mean = statistics.mean(package_values)
        package_sd = statistics.stdev(package_values)
        core_mean = statistics.mean(core_values)
        core_sd = statistics.stdev(core_values)
        package_cv = package_sd / package_mean * 100.0 if package_mean > 0 else None
        core_cv = core_sd / core_mean * 100.0 if core_mean > 0 else None
        final_summary[label] = {
            "sample_count": len(samples),
            "package": {
                "mean_incremental_energy_j": package_mean,
                "sample_standard_deviation_j": package_sd,
                "coefficient_of_variation_percent": package_cv,
                "minimum_incremental_energy_j": min(package_values),
                "maximum_incremental_energy_j": max(package_values),
            },
            "nested_core_separate": {
                "mean_incremental_energy_j": core_mean,
                "sample_standard_deviation_j": core_sd,
                "coefficient_of_variation_percent": core_cv,
                "minimum_incremental_energy_j": min(core_values),
                "maximum_incremental_energy_j": max(core_values),
            },
            "all_pairs_positive_and_nested_domain_valid": all(
                item["profile_eligible"] == 1.0 for item in samples
            ),
        }

    metadata["status"] = "completed"
    metadata["completed_at_utc"] = datetime.now(UTC).isoformat()
    metadata["total_pairs"] = total
    metadata["summary"] = final_summary
    metadata["host"]["sensors_snapshot_after_collection"] = (
        host_snapshot(package, core)["sensors_snapshot_before_collection"]
    )
    atomic_write_json(metadata_path, metadata)

    print(f"\nCSV bruto: {output}")
    print(f"Metadados e resumos: {metadata_path}")
    print(
        "Os valores package representam energia do pacote CPU inteiro, "
        "não energia atribuída à BA."
    )
    print("O domínio nested-core é subconjunto do package e não deve ser somado.")
    return output


def main() -> int:
    parser = build_parser()
    args = parser.parse_args()
    try:
        run_collection(args)
    except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
        print(f"ERRO: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
