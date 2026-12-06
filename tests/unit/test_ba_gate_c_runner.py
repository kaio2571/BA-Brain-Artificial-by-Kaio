# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

import os
import re
import stat
import subprocess
import sys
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


ROOT = Path(__file__).resolve().parents[2]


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

    def test_shell_entrypoints_do_not_call_exit_directly(self):
        for relative_path in (
            "scripts/ba_gate_c_runner.sh",
            "scripts/ba_validation_suite.sh",
        ):
            source = (ROOT / relative_path).read_text(encoding="utf-8")
            self.assertNotRegex(source, r"(?m)^\s*exit(?:\s|$)", relative_path)

    def test_gate_c_preflight_creates_private_unique_logs(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            home = root / "home"
            home.mkdir()
            fake_python = root / "fake-python"
            fake_python.write_text(
                "#!/usr/bin/env bash\n"
                'printf "SUMMARY: GATE C TEST %s\n" "${BA_TEST_RUN_ID}"\n',
                encoding="utf-8",
            )
            fake_python.chmod(0o755)

            environment = os.environ.copy()
            environment["HOME"] = str(home)
            environment["BA_PYTHON"] = str(fake_python)
            environment.pop("SUDO_USER", None)

            log_paths = []
            for run_id in ("first", "second"):
                environment["BA_TEST_RUN_ID"] = run_id
                result = subprocess.run(
                    ["bash", "scripts/ba_gate_c_runner.sh", "--preflight"],
                    cwd=ROOT,
                    env=environment,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertIn("RESULT: PASS", result.stdout)
                match = re.search(r"^LOG: (.+)$", result.stdout, re.MULTILINE)
                self.assertIsNotNone(match, result.stdout)
                log_path = Path(match.group(1).strip())
                self.assertTrue(log_path.is_file())
                self.assertEqual(stat.S_IMODE(log_path.stat().st_mode), 0o600)
                self.assertIn(
                    f"SUMMARY: GATE C TEST {run_id}",
                    log_path.read_text(encoding="utf-8"),
                )
                log_paths.append(log_path)

            self.assertNotEqual(
                log_paths[0],
                log_paths[1],
                "consecutive Gate C runs overwrote or reused the same log",
            )

    def test_validation_suite_failure_logs_are_private_and_unique(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            home = root / "home"
            bin_directory = root / "bin"
            home.mkdir()
            bin_directory.mkdir()

            fake_python = bin_directory / "python"
            fake_python.write_text(
                "#!/usr/bin/env bash\\n"
                "exit 0\\n",
                encoding="utf-8",
            )
            fake_python.chmod(0o755)

            fake_rustup = bin_directory / "rustup"
            fake_rustup.write_text(
                "#!/usr/bin/env bash\\n"
                'printf "TEST_RUSTUP_FAIL %s\\n" "${BA_TEST_RUN_ID}" >&2\\n'
                "exit 23\\n",
                encoding="utf-8",
            )
            fake_rustup.chmod(0o755)

            environment = os.environ.copy()
            environment["HOME"] = str(home)
            environment["BA_PYTHON"] = str(fake_python)
            environment["PATH"] = (
                str(bin_directory) + os.pathsep + environment.get("PATH", "")
            )
            environment.pop("SUDO_USER", None)

            log_paths = []
            for run_id in ("first", "second"):
                environment["BA_TEST_RUN_ID"] = run_id
                result = subprocess.run(
                    ["bash", "scripts/ba_validation_suite.sh", "--software-only"],
                    cwd=ROOT,
                    env=environment,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                output = result.stdout + result.stderr
                self.assertEqual(result.returncode, 23, output)
                match = re.search(r"(?m)^log: (.+)$", output)
                self.assertIsNotNone(match, output)
                log_path = Path(match.group(1).strip())
                self.assertTrue(log_path.is_file(), output)
                self.assertEqual(stat.S_IMODE(log_path.stat().st_mode), 0o600)
                self.assertIn(
                    f"TEST_RUSTUP_FAIL {run_id}",
                    log_path.read_text(encoding="utf-8"),
                )
                log_paths.append(log_path)

            self.assertNotEqual(
                log_paths[0],
                log_paths[1],
                "consecutive validation suite runs reused the same log",
            )

    def test_validation_entrypoints_declare_private_unique_logging(self):
        gate_runner = (ROOT / "scripts" / "ba_gate_c_runner.sh").read_text(
            encoding="utf-8"
        )
        suite_runner = (ROOT / "scripts" / "ba_validation_suite.sh").read_text(
            encoding="utf-8"
        )
        for name, source in (
            ("Gate C", gate_runner),
            ("validation suite", suite_runner),
        ):
            with self.subTest(runner=name):
                self.assertRegex(source, r"(?m)^\s*umask 077\s*$")
                self.assertIn("mktemp", source)
                self.assertNotIn("touch \"$log_file\"", source)
        self.assertIn('unit="ba-gate-c-$timestamp-$log_id.scope"', gate_runner)
        self.assertIn(
            'log_file="$(mktemp "$download_dir/ba-validation-suite-$timestamp.XXXXXX.log")"',
            suite_runner,
        )

    def test_python_cli_does_not_call_sys_exit_or_system_exit(self):
        source = (ROOT / "scripts/ba_gate_c_memory_probe.py").read_text(encoding="utf-8")
        self.assertNotIn("SystemExit", source)
        self.assertNotRegex(source, r"\bsys\.exit\s*\(")

    def test_shell_argument_errors_are_printed_and_return_failure_status(self):
        cases = (
            ["bash", "scripts/ba_gate_c_runner.sh", "--not-a-mode"],
            ["bash", "scripts/ba_validation_suite.sh", "--not-a-mode"],
        )
        for command in cases:
            with self.subTest(command=command[1]):
                result = subprocess.run(
                    command, cwd=ROOT, capture_output=True, text=True, check=False
                )
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("ERROR [", result.stderr)
                self.assertNotIn("Traceback", result.stderr)

    def test_python_cli_argument_error_is_printed_without_traceback(self):
        result = subprocess.run(
            [sys.executable, "scripts/ba_gate_c_memory_probe.py", "--not-a-mode"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("ERROR [BA-GATE-C/arguments]", result.stderr)
        self.assertIn("SUMMARY: GATE C FAIL", result.stderr)
        self.assertNotIn("Traceback", result.stderr)

    def test_python_cli_help_does_not_terminate_with_error(self):
        result = subprocess.run(
            [sys.executable, "scripts/ba_gate_c_memory_probe.py", "--help"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0)
        self.assertIn("usage:", result.stdout)
        self.assertNotIn("ERROR [", result.stderr)


if __name__ == "__main__":
    unittest.main()
