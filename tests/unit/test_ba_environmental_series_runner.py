# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

import os
import re
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
RUNNER = ROOT / "scripts" / "ba_environmental_series_zyphon.sh"
CANONICAL_HTTPS = "https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio.git"
CANONICAL_SSH = "git@github.com:kaio2571/BA-Brain-Artificial-by-Kaio.git"


class EnvironmentalSeriesRunnerTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)
        self.repository = self.root / "repository"
        self.home = self.root / "home"
        self.bin_directory = self.root / "bin"
        self.repository.mkdir()
        self.home.mkdir()
        self.bin_directory.mkdir()

        self.real_git = shutil.which("git")
        if not self.real_git:
            self.fail("git is required for runner contract tests")

        subprocess.run(
            [self.real_git, "init", "--quiet", str(self.repository)],
            check=True,
            capture_output=True,
            text=True,
        )
        self._install_git_fetch_blocker()

    def tearDown(self):
        self.temporary.cleanup()

    def _install_git_fetch_blocker(self):
        wrapper = self.bin_directory / "git"
        wrapper.write_text(
            "#!/usr/bin/env bash\n"
            'if [[ "${1:-}" == "-C" && "${5:-}" == "fetch" ]]; then\n'
            '    printf "FETCH_URL=%s\n" "${7:-missing}" >&2\n'
            '    if [[ -n "${BA_TEST_FETCH_SHA:-}" ]]; then\n'
            '        "$BA_TEST_REAL_GIT" -C "$2" update-ref refs/remotes/origin/main "$BA_TEST_FETCH_SHA" || exit $?\n'
            '        echo "TEST_FETCH_STUBBED" >&2\n'
            '        exit 0\n'
            '    fi\n'
            '    echo "TEST_FETCH_BLOCKED" >&2\n'
            "    exit 99\n"
            "fi\n"
            'if [[ "${1:-}" == "-c" && "${3:-}" == "fetch" ]]; then\n'
            '    printf "FETCH_URL=%s\\n" "${5:-missing}" >&2\n'
            '    echo "TEST_FETCH_BLOCKED" >&2\n'
            "    exit 99\n"
            "fi\n"
            'if [[ "${1:-}" == "-C" && "${3:-}" == "fetch" ]]; then\n'
            '    echo "TEST_UNSAFE_GIT_HOOKS_ENABLED" >&2\n'
            "    exit 98\n"
            "fi\n"
            'if [[ "${1:-}" == "fetch" ]]; then\n'
            '    echo "TEST_UNSAFE_GIT_HOOKS_ENABLED" >&2\n'
            "    exit 98\n"
            "fi\n"
            'exec "$BA_TEST_REAL_GIT" "$@"\n',
            encoding="utf-8",
        )
        wrapper.chmod(0o755)

    def add_origin(self, url):
        subprocess.run(
            [self.real_git, "-C", str(self.repository), "remote", "add", "origin", url],
            check=True,
            capture_output=True,
            text=True,
        )

    def run_runner(self, arguments=(), extra_environment=None):
        environment = os.environ.copy()
        environment["HOME"] = str(self.home)
        environment["BA_TEST_REAL_GIT"] = self.real_git
        if extra_environment:
            environment.update(extra_environment)
        environment["PATH"] = (
            str(self.bin_directory) + os.pathsep + environment.get("PATH", "")
        )
        return subprocess.run(
            ["bash", str(RUNNER), *arguments],
            cwd=self.repository,
            env=environment,
            capture_output=True,
            text=True,
            check=False,
        )

    def assert_private_error_log(self, result, expected_message):
        output = result.stdout + result.stderr
        match = re.search(r"^LOG=(.+)$", output, re.MULTILINE)
        self.assertIsNotNone(match, output)
        log_path = Path(match.group(1).strip())
        self.assertTrue(log_path.is_file(), output)
        self.assertEqual(stat.S_IMODE(log_path.stat().st_mode), 0o600)
        self.assertIn(expected_message, log_path.read_text(encoding="utf-8"))

    def test_accepts_canonical_https_remote_before_fetch(self):
        self.add_origin(CANONICAL_HTTPS)
        result = self.run_runner(("2", "250", "3000", "64"))
        self.assertEqual(result.returncode, 99, result.stdout + result.stderr)
        self.assertIn("origin_identity=verified", result.stdout)
        self.assertIn("FETCH_URL=" + CANONICAL_HTTPS, result.stdout)
        self.assertIn("TEST_FETCH_BLOCKED", result.stdout)
        self.assertNotIn("TEST_UNSAFE_GIT_HOOKS_ENABLED", result.stdout)
        self.assertIn("ERROR [BA-ENV-SERIES/fetch]", result.stdout)
        self.assertIn("RESULT_CODE=99", result.stdout)
        self.assertNotIn("RESULT_CODE=0", result.stdout)
        self.assertNotIn("RESULT: PASS", result.stdout)

    def test_accepts_canonical_ssh_remote_before_fetch(self):
        self.add_origin(CANONICAL_SSH)
        result = self.run_runner(("2", "250", "3000", "64"))
        self.assertEqual(result.returncode, 99, result.stdout + result.stderr)
        self.assertIn("origin_identity=verified", result.stdout)
        self.assertIn("FETCH_URL=" + CANONICAL_SSH, result.stdout)
        self.assertIn("TEST_FETCH_BLOCKED", result.stdout)

    def test_cargo_failure_aborts_runner_and_never_reports_pass(self):
        self.add_origin(CANONICAL_HTTPS)
        required_files = (
            "ba-kba-bridge/examples/environmental_series_capture_probe.rs",
            "scripts/ba_environmental_series_zyphon.sh",
        )
        for relative in required_files:
            path = self.repository / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("// test fixture\n", encoding="utf-8")
        subprocess.run(
            [self.real_git, "-C", str(self.repository), "add", *required_files],
            check=True,
            capture_output=True,
            text=True,
        )
        subprocess.run(
            [
                self.real_git,
                "-C",
                str(self.repository),
                "-c",
                "user.name=BA Test",
                "-c",
                "user.email=ba-test@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "test fixture",
            ],
            check=True,
            capture_output=True,
            text=True,
        )
        fetch_sha = subprocess.check_output(
            [self.real_git, "-C", str(self.repository), "rev-parse", "HEAD"],
            text=True,
        ).strip()
        hook_marker = self.root / "post-checkout-hook-ran"
        post_checkout = self.repository / ".git" / "hooks" / "post-checkout"
        post_checkout.write_text(
            "#!/usr/bin/env bash\n"
            'printf "hook-ran" > "$BA_TEST_HOOK_MARKER"\n',
            encoding="utf-8",
        )
        post_checkout.chmod(0o755)
        cargo_stub = self.bin_directory / "cargo"
        cargo_stub.write_text(
            "#!/usr/bin/env bash\n"
            'echo "TEST_CARGO_FAIL" >&2\n'
            "exit 42\n",
            encoding="utf-8",
        )
        cargo_stub.chmod(0o755)

        result = self.run_runner(
            ("2", "250", "3000", "64"),
            extra_environment={
                "BA_TEST_FETCH_SHA": fetch_sha,
                "BA_TEST_HOOK_MARKER": str(hook_marker),
            },
        )
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode, 42, output)
        self.assertIn("TEST_FETCH_STUBBED", output)
        self.assertIn("TEST_CARGO_FAIL", output)
        self.assertIn("ERROR [BA-ENV-SERIES/kba-tests]", output)
        self.assertIn("RESULT_CODE=42", output)
        self.assertNotIn("RESULT_CODE=0", output)
        self.assertNotIn("RESULT: PASS", output)
        self.assertFalse(
            hook_marker.exists(),
            "git worktree add executed the local post-checkout hook",
        )

    def test_environmental_runner_disables_local_git_hooks_for_remote_operations(self):
        source = RUNNER.read_text(encoding="utf-8")
        self.assertIn(
            'git -C "$ROOT" -c core.hooksPath=/dev/null fetch --no-tags "$REMOTE_URL"',
            source,
        )
        self.assertIn(
            'git -C "$ROOT" -c core.hooksPath=/dev/null worktree add --detach',
            source,
        )
        self.assertIn(
            'git -C "$ROOT" -c core.hooksPath=/dev/null worktree remove',
            source,
        )

    def test_continuity_runner_disables_local_git_hooks_for_remote_operations(self):
        source = (
            ROOT / "scripts" / "ba_continuity_35_validation.sh"
        ).read_text(encoding="utf-8")
        self.assertIn(
            'git -c core.hooksPath=/dev/null fetch --no-tags "$REMOTE_URL"',
            source,
        )
        self.assertIn(
            'git -c core.hooksPath=/dev/null worktree add --detach',
            source,
        )
        self.assertIn(
            'git -C "$ROOT" -c core.hooksPath=/dev/null worktree remove',
            source,
        )

    def test_rejects_lookalike_remote_without_disclosing_url_or_fetching(self):
        self.add_origin(
            "https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio.attacker.git"
        )
        result = self.run_runner(("2", "250", "3000", "64"))
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode, 2, output)
        self.assertIn("ERROR [BA-ENV-SERIES/remote]", output)
        self.assertNotIn("attacker", output)
        self.assertNotIn("TEST_FETCH_BLOCKED", output)

    def test_continuity_runner_fetches_from_the_exact_verified_https_url(self):
        self.add_origin(CANONICAL_HTTPS)
        environment = os.environ.copy()
        environment["HOME"] = str(self.home)
        environment["BA_TEST_REAL_GIT"] = self.real_git
        environment["PATH"] = (
            str(self.bin_directory) + os.pathsep + environment.get("PATH", "")
        )
        runner = ROOT / "scripts" / "ba_continuity_35_validation.sh"
        result = subprocess.run(
            ["bash", str(runner)],
            cwd=self.repository,
            env=environment,
            capture_output=True,
            text=True,
            check=False,
        )
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode, 2, output)
        log_match = re.search(r"^LOG: (.+)$", output, re.MULTILINE)
        self.assertIsNotNone(log_match, output)
        log_path = Path(log_match.group(1).strip())
        self.assertTrue(log_path.is_file(), output)
        log = log_path.read_text(encoding="utf-8")
        self.assertIn("remote_identity=verified", log)
        self.assertIn("FETCH_URL=" + CANONICAL_HTTPS, log)
        self.assertIn("TEST_FETCH_BLOCKED", log)
        self.assertNotIn("TEST_UNSAFE_GIT_HOOKS_ENABLED", log)

    def test_continuity_runner_rejects_substring_spoof_without_leaking_remote(self):
        self.add_origin(
            "https://github.com/attacker/kaio2571/BA-Brain-Artificial-by-Kaio.git"
        )
        environment = os.environ.copy()
        environment["HOME"] = str(self.home)
        environment["BA_TEST_REAL_GIT"] = self.real_git
        environment["PATH"] = (
            str(self.bin_directory) + os.pathsep + environment.get("PATH", "")
        )
        runner = ROOT / "scripts" / "ba_continuity_35_validation.sh"
        result = subprocess.run(
            ["bash", str(runner)],
            cwd=self.repository,
            env=environment,
            capture_output=True,
            text=True,
            check=False,
        )
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode, 2, output)
        self.assertIn("ERROR [BA-CONTINUITY/remote]", output)
        self.assertNotIn("attacker", output)
        self.assertNotIn("TEST_FETCH_BLOCKED", output)
        log_match = re.search(r"^LOG: (.+)$", output, re.MULTILINE)
        self.assertIsNotNone(log_match, output)
        log_path = Path(log_match.group(1).strip())
        self.assertTrue(log_path.is_file(), output)
        self.assertEqual(stat.S_IMODE(log_path.stat().st_mode), 0o600)
        self.assertIn(
            "ERROR [BA-CONTINUITY/remote]",
            log_path.read_text(encoding="utf-8"),
        )

    def test_invalid_parameters_are_rejected_before_remote_fetch(self):
        self.add_origin(CANONICAL_HTTPS)
        cases = (
            (("1", "250", "3000", "64"), "sample-count"),
            (("129", "250", "3000", "64"), "sample-count"),
            (("2", "0", "3000", "64"), "interval-ms"),
            (("2", "60001", "3000", "64"), "interval-ms"),
            (("2", "250", "0", "64"), "freshness-ms"),
            (("2", "250", "300001", "64"), "freshness-ms"),
            (("2", "250", "3000", "1"), "max-samples-per-stream"),
            (("128", "60000", "3000", "64"), "janela total"),
        )
        for arguments, expected in cases:
            with self.subTest(arguments=arguments):
                result = self.run_runner(arguments)
                output = result.stdout + result.stderr
                self.assertEqual(result.returncode, 2, output)
                self.assertIn(expected, output)
                self.assertNotIn("TEST_FETCH_BLOCKED", output)
                self.assert_private_error_log(result, "ERROR [BA-ENV-SERIES/arguments]")

    def test_too_many_arguments_fail_with_actionable_error(self):
        result = self.run_runner(("2", "250", "3000", "64", "unexpected"))
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode, 2, output)
        self.assertIn("ERROR [BA-ENV-SERIES/arguments]", output)
        self.assertNotIn("TEST_FETCH_BLOCKED", output)
        self.assert_private_error_log(result, "ERROR [BA-ENV-SERIES/arguments]")


if __name__ == "__main__":
    unittest.main()
