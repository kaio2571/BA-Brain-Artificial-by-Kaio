# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

import importlib.util
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "generate_ba_status_header.py"
SPEC = importlib.util.spec_from_file_location("ba_status_header", SCRIPT)
MODULE = importlib.util.module_from_spec(SPEC)
assert SPEC is not None and SPEC.loader is not None
SPEC.loader.exec_module(MODULE)


class StatusHeaderTests(unittest.TestCase):
    def test_counts_only_test_attributes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "sample.rs").write_text(
                "#[test]\nfn one() {}\n"
                "#[tokio::test]\nasync fn two() {}\n"
                "#[test_case(1)]\nfn not_counted() {}\n"
                "// #[test]\n",
                encoding="utf-8",
            )
            self.assertEqual(MODULE.count_test_attributes(root), 2)

    def test_minimums_are_monotonic(self):
        self.assertTrue(MODULE.minimums_satisfied({
            "ba_core": 324,
            "kba": 89,
            "ba-kba-bridge": 32,
        }))
        self.assertFalse(MODULE.minimums_satisfied({
            "ba_core": 323,
            "kba": 89,
            "ba-kba-bridge": 32,
        }))

    def test_header_marks_counts_as_static_not_executed(self):
        header = MODULE.render_markdown({
            "branch": "main",
            "head_sha": "0123456789abcdef",
            "worktree_clean": True,
            "static_test_attributes": {
                "ba_core": 324,
                "kba": 89,
                "ba-kba-bridge": 32,
            },
            "minimum_test_attributes": {
                "ba_core": 324,
                "kba": 89,
                "ba-kba-bridge": 32,
            },
            "minimums_satisfied": True,
        })
        self.assertIn("contagem estática", header)
        self.assertIn("0123456789abcdef", header)
        self.assertIn("não é resultado de execução", header)


if __name__ == "__main__":
    unittest.main()
