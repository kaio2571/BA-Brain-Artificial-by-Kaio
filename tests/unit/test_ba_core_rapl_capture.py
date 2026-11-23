# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import pytest

from scripts.ba_core_rapl_capture import (
    WORKLOADS,
    Workload,
    benchmark_command,
    build_parser,
    counter_delta,
    incremental_energy_j,
    parse_benchmark_output,
    rotated_workloads,
)


def test_counter_delta_handles_normal_and_wrapped_readings() -> None:
    assert counter_delta(120, 130, 256) == 10
    assert counter_delta(250, 5, 256) == 11


@pytest.mark.parametrize(
    ("start", "end", "maximum"),
    [
        (-1, 10, 256),
        (10, -1, 256),
        (0, 0, 0),
        (256, 1, 256),
        (1, 256, 256),
    ],
)
def test_counter_delta_rejects_invalid_values(
    start: int, end: int, maximum: int
) -> None:
    with pytest.raises(ValueError):
        counter_delta(start, end, maximum)


def test_incremental_energy_uses_paired_idle_power_and_active_duration() -> None:
    result = incremental_energy_j(
        idle_energy_uj=1_000_000,
        idle_elapsed_ns=1_000_000_000,
        active_energy_uj=3_000_000,
        active_elapsed_ns=2_000_000_000,
    )
    assert result == pytest.approx(1.0)


@pytest.mark.parametrize(
    ("idle_energy", "idle_ns", "active_energy", "active_ns"),
    [
        (-1, 1_000_000_000, 1, 1_000_000_000),
        (1, 0, 1, 1_000_000_000),
        (1, 1_000_000_000, 1, -1),
    ],
)
def test_incremental_energy_rejects_invalid_measurements(
    idle_energy: int, idle_ns: int, active_energy: int, active_ns: int
) -> None:
    with pytest.raises(ValueError):
        incremental_energy_j(idle_energy, idle_ns, active_energy, active_ns)


def test_benchmark_output_requires_exact_revision_and_workload_identity() -> None:
    revision = "0123456789abcdef0123456789abcdef01234567"
    workload = Workload(
        "signal_ecology.step", None, "sparse_line", 4095
    )
    output = (
        "record_schema_version,mechanism,allostasis_profile,topology,regions,edges,"
        "iterations,stateful_iterations,resets_fixture_each_iteration,elapsed_ns,"
        "mean_ns_per_step,source_revision\n"
        f"2,signal_ecology.step,n/a,sparse_line,4096,4095,4000,true,false,"
        f"100000000,25000.000,{revision}\n"
    )

    record = parse_benchmark_output(output, workload, revision)

    assert record["source_revision"] == revision
    assert record["regions"] == "4096"
    assert record["edges"] == "4095"


def test_benchmark_output_rejects_revision_mismatch() -> None:
    expected_revision = "0123456789abcdef0123456789abcdef01234567"
    other_revision = "abcdef0123456789abcdef0123456789abcdef01"
    workload = Workload(
        "signal_ecology.step", None, "sparse_line", 4095
    )
    output = (
        "record_schema_version,mechanism,allostasis_profile,topology,regions,edges,"
        "iterations,stateful_iterations,resets_fixture_each_iteration,elapsed_ns,"
        "mean_ns_per_step,source_revision\n"
        f"2,signal_ecology.step,n/a,sparse_line,4096,4095,4000,true,false,"
        f"100000000,25000.000,{other_revision}\n"
    )

    with pytest.raises(ValueError, match="source_revision"):
        parse_benchmark_output(output, workload, expected_revision)


def test_benchmark_output_rejects_workload_shape_mismatch() -> None:
    revision = "0123456789abcdef0123456789abcdef01234567"
    workload = Workload(
        "signal_ecology.step", None, "sparse_line", 4094
    )
    output = (
        "record_schema_version,mechanism,allostasis_profile,topology,regions,edges,"
        "iterations,stateful_iterations,resets_fixture_each_iteration,elapsed_ns,"
        "mean_ns_per_step,source_revision\n"
        f"2,signal_ecology.step,n/a,sparse_line,4096,4095,4000,true,false,"
        f"100000000,25000.000,{revision}\n"
    )

    with pytest.raises(ValueError, match="edges"):
        parse_benchmark_output(output, workload, revision)


def test_rotated_workload_order_is_deterministic_and_covers_all_cases() -> None:
    first = rotated_workloads(0)
    second = rotated_workloads(1)

    assert first == WORKLOADS
    assert second == WORKLOADS[1:] + WORKLOADS[:1]
    assert len({workload.label for workload in first}) == len(WORKLOADS)
    assert rotated_workloads(len(WORKLOADS)) == first


def test_benchmark_command_preserves_workload_contract(tmp_path) -> None:
    workload = Workload(
        "allostasis.step", "adaptive-cycle", "independent_regions", 0
    )

    command = benchmark_command(tmp_path / "energy_benchmark", workload)

    assert command == [
        str(tmp_path / "energy_benchmark"),
        "--mechanism",
        "allostasis.step",
        "--regions",
        "4096",
        "--iterations",
        "4000",
        "--allostasis-profile",
        "adaptive-cycle",
    ]


def test_preflight_flag_is_non_destructive_and_keeps_default_sample_contract() -> None:
    args = build_parser().parse_args(["--preflight"])

    assert args.preflight is True
    assert args.pairs == 5
    assert args.idle_seconds == 5.0
    assert args.output is None
