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
    def test_ignores_line_and_nested_block_comments_and_string_literals(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "sample.rs").write_text(
                "#[test]\nfn one() {}\n"
                "#[tokio::test]\nasync fn two() {}\n"
                "#[test_case(1)]\nfn not_counted() {}\n"
                "// #[test]\n"
                "/* #[test] */\n"
                "/* outer /* #[tokio::test] */ still comment */\n"
                'const TEXT: &str = "#[test]";\n'
                'const RAW: &str = r###"\n#[tokio::test]\n"###;\n'
                'const BYTE: &[u8] = br#"#[test]"#;\n'
                "const CHAR: char = '#';\n",
                encoding="utf-8",
            )
            self.assertEqual(MODULE.count_test_attributes(root), 2)

    def test_raw_strings_and_escaped_char_literals_are_lexed(self):
        source = r"""const RAW: &str = r"raw closes at this quote \";
const QUOTE: char = '\'';
const HEX: char = '\x2F';
fn borrow(value: &'static str) {}
#[test]
"""
        code = MODULE.strip_rust_comments_and_strings(source)
        self.assertIn("const RAW: &str =", code)
        self.assertNotIn("raw closes at this quote", code)
        self.assertIn("const QUOTE: char =", code)
        self.assertNotIn("const QUOTE: char = '\\'';", code)
        self.assertIn("const HEX: char =", code)
        self.assertNotIn("const HEX: char = '\\x2F';", code)
        self.assertIn("&'static str", code)
        self.assertIn("#[test]", code)

    def test_minimums_are_monotonic(self):
        self.assertTrue(MODULE.minimums_satisfied({
            "ba_core": 324, "kba": 89, "ba-kba-bridge": 32,
        }))
        self.assertFalse(MODULE.minimums_satisfied({
            "ba_core": 323, "kba": 89, "ba-kba-bridge": 32,
        }))

    def test_header_marks_count_as_lexical_not_executed(self):
        header = MODULE.render_markdown({
            "branch": "main",
            "head_sha": "0123456789abcdef",
            "worktree_clean": True,
            "static_test_attributes": {
                "ba_core": 324, "kba": 89, "ba-kba-bridge": 32,
            },
            "minimum_test_attributes": {
                "ba_core": 324, "kba": 89, "ba-kba-bridge": 32,
            },
            "minimums_satisfied": True,
        })
        self.assertIn("Contagem lexical", header)
        self.assertIn("0123456789abcdef", header)
        self.assertIn("não é resultado de execução", header)


if __name__ == "__main__":
    unittest.main()
