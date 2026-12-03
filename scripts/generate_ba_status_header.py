#!/usr/bin/env python3
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
"""Generate a SHA- and lexically counted BA status header from the current Git tree."""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path
from typing import Dict

ROOT = Path(__file__).resolve().parents[1]
BASELINE_TEST_COUNTS = {
    "ba_core": 324,
    "kba": 89,
    "ba-kba-bridge": 32,
}


def _mask_range(chars: list[str], start: int, end: int) -> None:
    for position in range(start, min(end, len(chars))):
        if chars[position] not in "\r\n":
            chars[position] = " "


def _quoted_end(source: str, quote_at: int, quote: str = '"', raw_hashes: int = 0) -> int:
    if raw_hashes or (quote_at > 0 and source[quote_at - 1] == "r"):
        terminator = quote + ("#" * raw_hashes)
        found = source.find(terminator, quote_at + 1)
        return len(source) if found < 0 else found + len(terminator)

    index = quote_at + 1
    while index < len(source):
        if source[index] == "\\":
            index += 2
        elif source[index] == quote:
            return index + 1
        else:
            index += 1
    return len(source)


def strip_rust_comments_and_strings(source: str) -> str:
    """Mask Rust comments and literals; nested block comments are supported."""
    chars = list(source)
    index = 0
    length = len(source)

    while index < length:
        if source.startswith("//", index):
            end = source.find("\n", index)
            end = length if end < 0 else end
            _mask_range(chars, index, end)
            index = end
            continue

        if source.startswith("/*", index):
            start = index
            index += 2
            depth = 1
            while index < length and depth:
                if source.startswith("/*", index):
                    depth += 1
                    index += 2
                elif source.startswith("*/", index):
                    depth -= 1
                    index += 2
                else:
                    index += 1
            _mask_range(chars, start, index)
            continue

        # Raw strings: r"...", r#"..."#, br###"..."###.
        raw_prefix = index
        if source.startswith("br", index):
            raw_prefix = index + 1
        if source.startswith("r", raw_prefix):
            quote_at = raw_prefix + 1
            while quote_at < length and source[quote_at] == "#":
                quote_at += 1
            if quote_at < length and source[quote_at] == '"':
                hashes = quote_at - (raw_prefix + 1)
                end = _quoted_end(source, quote_at, raw_hashes=hashes)
                _mask_range(chars, index, end)
                index = end
                continue

        # Ordinary and byte strings.
        quote_at = index + 1 if source.startswith("b", index) else index
        if quote_at < length and source[quote_at] == '"':
            end = _quoted_end(source, quote_at)
            _mask_range(chars, index, end)
            index = end
            continue

        # Character literal; leave Rust lifetimes (for example 'a) as code.
        if source[index] == "'":
            # A char literal is one Unicode scalar or one Rust escape; a
            # lifetime such as 'static is deliberately left as code.
            cursor = index + 1
            if cursor < length and source[cursor] == "\\":
                if cursor + 1 < length and source[cursor + 1] == "u" and cursor + 2 < length and source[cursor + 2] == "{":
                    close_brace = source.find("}", cursor + 3)
                    cursor = length if close_brace < 0 else close_brace + 1
                elif cursor + 1 < length and source[cursor + 1] == "x":
                    cursor += 4
                else:
                    cursor += 2
            else:
                cursor += 1
            if cursor < length and source[cursor] == "'":
                end = cursor + 1
                _mask_range(chars, index, end)
                index = end
                continue


        index += 1

    return "".join(chars)


def count_test_attributes(crate_root: Path) -> int:
    """Count standalone Rust test attributes outside comments and string literals."""
    if not crate_root.is_dir():
        raise FileNotFoundError(f"crate directory not found: {crate_root}")

    total = 0
    for source in sorted(crate_root.rglob("*.rs")):
        if source.is_file():
            try:
                content = source.read_text(encoding="utf-8")
            except (OSError, UnicodeError) as error:
                raise RuntimeError(f"cannot read Rust source {source}: {error}") from error
            visible_code = strip_rust_comments_and_strings(content)
            total += sum(
                line.strip() in {"#[test]", "#[tokio::test]"}
                for line in visible_code.splitlines()
            )
    return total


def collect_counts(root: Path) -> Dict[str, int]:
    return {crate: count_test_attributes(root / crate) for crate in BASELINE_TEST_COUNTS}


def minimums_satisfied(counts: Dict[str, int]) -> bool:
    return all(counts.get(crate, -1) >= minimum for crate, minimum in BASELINE_TEST_COUNTS.items())


def git_value(root: Path, *args: str) -> str:
    try:
        return subprocess.check_output(
            ["git", "-C", str(root), *args],
            text=True,
            stderr=subprocess.PIPE,
        ).strip()
    except (OSError, subprocess.CalledProcessError) as error:
        raise RuntimeError(f"git {' '.join(args)} failed: {error}") from error


def collect_status(root: Path) -> dict:
    counts = collect_counts(root)
    return {
        "repository": str(root),
        "branch": git_value(root, "branch", "--show-current") or "(detached)",
        "head_sha": git_value(root, "rev-parse", "HEAD"),
        "worktree_clean": not bool(git_value(root, "status", "--porcelain")),
        "static_test_attributes": counts,
        "minimum_test_attributes": BASELINE_TEST_COUNTS,
        "minimums_satisfied": minimums_satisfied(counts),
    }


def render_markdown(status: dict) -> str:
    state = "limpo" if status["worktree_clean"] else "com alterações locais"
    lines = [
        "<!-- Gerado por scripts/generate_ba_status_header.py; não editar manualmente. -->",
        "### Cabeçalho dinâmico de estado da BA",
        "",
        f"- Branch: `{status['branch']}`",
        f"- HEAD: `{status['head_sha']}`",
        f"- Worktree: {state}",
        "- Contagem lexical de atributos Rust em código (não é resultado de execução):",
    ]
    for crate, count in status["static_test_attributes"].items():
        lines.append(
            f"  - `{crate}`: {count} (mínimo preservado: {status['minimum_test_attributes'][crate]})"
        )
    lines.extend([
        f"- Baselines de contagem preservadas: {'SIM' if status['minimums_satisfied'] else 'NÃO'}",
        "",
        "A execução dos testes deve ser comprovada separadamente por logs de CI associados ao mesmo SHA.",
        "",
    ])
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check-minimums",
        action="store_true",
        help="fail if any crate has fewer static test attributes than the preserved baseline",
    )
    parser.add_argument("--json", action="store_true", help="emit machine-readable status")
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=ROOT,
        help="repository root (defaults to the parent of this script)",
    )
    args = parser.parse_args()

    try:
        status = collect_status(args.repo_root.resolve())
    except (FileNotFoundError, RuntimeError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 2

    print(
        json.dumps(status, ensure_ascii=False, indent=2)
        if args.json
        else render_markdown(status),
        end="\n" if args.json else "",
    )

    if args.check_minimums and not status["minimums_satisfied"]:
        for crate, minimum in BASELINE_TEST_COUNTS.items():
            actual = status["static_test_attributes"][crate]
            if actual < minimum:
                print(
                    f"ERROR: {crate} has {actual} test attributes; baseline minimum is {minimum}",
                    file=sys.stderr,
                )
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
