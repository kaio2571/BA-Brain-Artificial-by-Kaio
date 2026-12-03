#!/usr/bin/env python3
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
"""Generate a SHA- and test-count-bound BA status header from the current Git tree."""

from __future__ import annotations

import argparse
import json
import re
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
TEST_ATTRIBUTE = re.compile(r"(?m)^[ \t]*#\[(?:tokio::)?test\][ \t]*$")


def count_test_attributes(crate_root: Path) -> int:
    """Count Rust #[test] and #[tokio::test] attributes, including inline tests."""
    if not crate_root.is_dir():
        raise FileNotFoundError(f"crate directory not found: {crate_root}")

    total = 0
    for source in sorted(crate_root.rglob("*.rs")):
        if source.is_file():
            try:
                content = source.read_text(encoding="utf-8")
            except (OSError, UnicodeError) as error:
                raise RuntimeError(f"cannot read Rust source {source}: {error}") from error
            total += len(TEST_ATTRIBUTE.findall(content))
    return total


def collect_counts(root: Path) -> Dict[str, int]:
    return {
        crate: count_test_attributes(root / crate)
        for crate in BASELINE_TEST_COUNTS
    }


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
        "- Contagem estática de atributos Rust (não é resultado de execução):",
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

    if args.json:
        print(json.dumps(status, ensure_ascii=False, indent=2))
    else:
        print(render_markdown(status), end="")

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
