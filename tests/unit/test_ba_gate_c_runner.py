# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

import tempfile
import unittest
from pathlib import Path

from scripts.ba_gate_c_memory_probe import (
    DEFAULT_HIGH_BYTES,
    DEFAULT_MAX_BYTES,
    DEFAULT_SWAP_BYTES,
    GateCProbeError,
    parse_limit,
    parse_memory_events,
    parse_unified_cgroup,
    resolve_cgroup_dir,
    validate_scope_contract,
)


class GateCProbeContractTests(unittest.TestCase):
    def test_parse_unified_cgroup_v2_path(self):
        self.assertEqual(
            parse_unified_cgroup("0::/user.slice/user-1000.slice/ba-gate-c-test.scope\n"),
            "/user.slice/user-1000.slice/ba-gate-c-test.scope",
        )

    def test_rejects_missing_or_unsafe_unified_cgroup_path(self):
        with self.assertRaises(GateCProbeError):
            parse_unified_cgroup("7:cpu:/user.slice\n")
        with self.assertRaises(GateCProbeError):
            parse_unified_cgroup("0::/../../etc\n")

    def test_parse_limits_preserves_unbounded_state(self):
        self.assertIsNone(parse_limit("max\n"))
        self.assertEqual(parse_limit("4294967296\n"), 4 * 1024**3)
        with self.assertRaises(GateCProbeError):
            parse_limit("-1")

    def test_parse_memory_events(self):
        self.assertEqual(
            parse_memory_events("low 0\nhigh 1\nmax 0\noom 0\noom_kill 0\n"),
            {"low": 0, "high": 1, "max": 0, "oom": 0, "oom_kill": 0},
        )
        with self.assertRaises(GateCProbeError):
            parse_memory_events("oom not-a-number")
        with self.assertRaises(GateCProbeError):
            parse_memory_events("oom 0\noom 1")

    def test_resolve_cgroup_rejects_escape(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "safe").mkdir()
            resolved = resolve_cgroup_dir(root, "/safe")
            self.assertEqual(resolved, (root / "safe").resolve())
            with self.assertRaises(GateCProbeError):
                resolve_cgroup_dir(root, "/../outside")

    def test_valid_scope_limits_are_exact(self):
        metrics = {
            "memory_current": 128 * 1024**2,
            "memory_high": DEFAULT_HIGH_BYTES,
            "memory_max": DEFAULT_MAX_BYTES,
            "memory_swap_max": DEFAULT_SWAP_BYTES,
        }
        validate_scope_contract("/user.slice/ba-gate-c-test.scope", metrics)

    def test_rejects_scope_that_is_not_the_gate_c_unit(self):
        metrics = {
            "memory_current": 128 * 1024**2,
            "memory_high": DEFAULT_HIGH_BYTES,
            "memory_max": DEFAULT_MAX_BYTES,
            "memory_swap_max": DEFAULT_SWAP_BYTES,
        }
        with self.assertRaises(GateCProbeError):
            validate_scope_contract("/user.slice/other.scope", metrics)

    def test_rejects_unapplied_or_mismatched_limits(self):
        metrics = {
            "memory_current": 128 * 1024**2,
            "memory_high": DEFAULT_HIGH_BYTES,
            "memory_max": 8 * 1024**3,
            "memory_swap_max": DEFAULT_SWAP_BYTES,
        }
        with self.assertRaises(GateCProbeError):
            validate_scope_contract("/user.slice/ba-gate-c-test.scope", metrics)


if __name__ == "__main__":
    unittest.main()
