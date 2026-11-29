# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks lines of the table that a table's launcher renders.

    rendered --launcher=<rlocation> [--path=<path>] [--line=<line> ...]
             [--part=<part> ...]

Runs the launcher (`ledare_table` in ledare/tables/tables.bzl) into a
directory of its own, as `//ledare/tables:render` does, and fails unless
it writes one table, at `--path` in the directory where that is given, each
`--line` is a line of it and each `--part` is in a line of it, printing the
table and what it lacks. It is the program
of `rendered_table_test`, by which Ledare's fixtures hold what their cases
render, rather than whole tables in the source tree.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles


def missing(table: str, lines: Sequence[str], parts: Sequence[str]) -> list[str]:
    """What of `lines`, whole lines, and `parts`, parts of a line each,
    `table` lacks, each as its argument gives it."""
    found = table.splitlines()
    return [f"--line={line}" for line in lines if line not in found] + [
        f"--part={part}" for part in parts if not any(part in line for line in found)
    ]


def render(launcher: Path, environment: dict[str, str]) -> tuple[str, str]:
    """The path in its directory of the table that `launcher` writes, run
    with `environment`, and its text. Raises ValueError unless it writes one
    file."""
    with tempfile.TemporaryDirectory() as directory:
        subprocess.run(
            [str(launcher), directory], env={**os.environ, **environment}, check=True
        )
        written = [path for path in Path(directory).rglob("*") if path.is_file()]
        if len(written) != 1:
            raise ValueError(
                f"{launcher.name} wrote {len(written)} files, not one table"
            )
        return str(written[0].relative_to(directory)), written[0].read_text()


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--launcher", required=True)
    parser.add_argument("--path")
    parser.add_argument("--line", action="append", default=[])
    parser.add_argument("--part", action="append", default=[])
    args = parser.parse_args(argv)
    if not args.line and not args.part:
        parser.error("give a --line or a --part to check")
    files = runfiles.Create()
    if files is None:
        print("no runfiles", file=sys.stderr)
        return 1
    located = files.Rlocation(args.launcher)
    if located is None:
        print(f"{args.launcher} isn't in the runfiles", file=sys.stderr)
        return 1
    try:
        path, table = render(Path(located), files.EnvVars())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 1
    if args.path is not None and path != args.path:
        print(f"{args.launcher} wrote {path}, not {args.path}", file=sys.stderr)
        return 1
    lacking = missing(table, args.line, args.part)
    if not lacking:
        return 0
    print(table)
    print("The table lacks:", *lacking, sep="\n  ")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
