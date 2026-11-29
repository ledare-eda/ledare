# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Files of arguments: how the tests and binaries that Ledare's rules make
read the arguments that those rules write for them.

A rule writes them one a line (`_arguments_file` in ledare/ledare.bzl),
and the target's `args` name the file as `@<rlocation>`, its path in the
runfiles. `parse` reads it so, with argparse, which splits it with
`str.splitlines()`; the rule refuses an argument that that would split, or
that starts with `@`, which argparse would read as another file's path.
"""

from __future__ import annotations

import argparse
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def parse(parser: argparse.ArgumentParser, argv: Sequence[str]) -> argparse.Namespace:
    """`argv` parsed by `parser`, with each `@<rlocation>` in it read as a
    file of arguments, one a line, named by its path in the runfiles. A bare
    `@`, which names no file, is an error, as `parser.error` reports it."""
    if "@" in argv:
        parser.error("@ names no file of arguments: give its path, @<rlocation>")
    parser.fromfile_prefix_chars = "@"
    return parser.parse_args(
        [f"@{_runfile(arg[1:])}" if arg.startswith("@") else arg for arg in argv]
    )


def expanded(argv: Sequence[str]) -> list[str]:
    """`argv` with each `@<rlocation>` in it replaced by the arguments in
    that file, one a line, as `parse` reads them, for a main that reads its
    arguments itself."""
    result: list[str] = []
    for arg in argv:
        if arg == "@":
            raise ValueError(
                "@ names no file of arguments: give its path, @<rlocation>"
            )
        if arg.startswith("@"):
            result += _runfile(arg[1:]).read_text().splitlines()
        else:
            result.append(arg)
    return result
