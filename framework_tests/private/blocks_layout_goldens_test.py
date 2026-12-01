# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds every layout block and variant in //blocks' block packages to declaring `layout_golden`."""

from __future__ import annotations

import sys
from pathlib import Path

from python.runfiles import runfiles


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print("usage: blocks_layout_goldens_test <missing-rlocation>", file=sys.stderr)
        return 2
    files = runfiles.Create()
    assert files is not None
    resolved = files.Rlocation(argv[0])
    if resolved is None:
        print(f"runfile not found: {argv[0]}", file=sys.stderr)
        return 1
    missing = [
        line.strip()
        for line in Path(resolved).read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    if missing:
        print(
            "Every layout block and variant in //blocks' block packages must set "
            "`layout_golden` so Ledare pins framework drawing behavior; missing for:\n  "
            + "\n  ".join(missing),
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
