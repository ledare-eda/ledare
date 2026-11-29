# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Regenerates `ledare/layout/routing/testdata/pins_cases.txtpb` end to end:
runs `:pins_cases_choices` to collect the reported `Choices` of the
lowerings that the `StatedBackTest` cases state back, the five Stick
baselines' and routing/lowering's requests_test.py's seven, from the Rust
cases, runs `routing/pins.py::pinning` on
each, formats the textproto with the repo's pinned clang-format, and writes
the file in place (or to `--output`).

Usage:
    bazel run //ledare/layout/draw/lowering_cases:update_pins_cases
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import statements_messages
from ledare.layout.routing import pins, pins_cases_pb2
from ledare.layout.routing.lowering import messages

_HEADER = """# proto-file: ledare/layout/routing/pins_cases.proto
# proto-message: ledare.routing.PinsCases
#
# Choices reported by the base lowering and the pins that routing/pins.py's
# `pinning` makes of them for the StatedBackTest cases: Stick's four (five
# fixtures), routing/lowering's requests_test.py's six (seven) and its
# sides_test.py's two.
# Regenerate end to end with:
#   bazel run //ledare/layout/draw/lowering_cases:update_pins_cases

"""

_CLANG_FORMAT_STYLE = "{BasedOnStyle: Google, Language: TextProto, ColumnLimit: 80}"
_DEFAULT_OUTPUT = "ledare/layout/routing/testdata/pins_cases.txtpb"


def _runfile(var: str) -> str:
    files = runfiles.Create()
    assert files is not None
    rlocation = os.environ[var]
    located = files.Rlocation(rlocation)
    assert located is not None, f"{rlocation} not in runfiles"
    return located


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output",
        default=_DEFAULT_OUTPUT,
        help="output path relative to workspace root (default: %(default)s)",
    )
    args = parser.parse_args(argv)

    files = runfiles.Create()
    assert files is not None
    dumper = _runfile("PINS_CASES_CHOICES")
    clang_format = _runfile("CLANG_FORMAT")

    dumped = subprocess.run(
        [dumper],
        capture_output=True,
        env={**os.environ, **files.EnvVars()},
        check=True,
    )
    cases = pins_cases_pb2.PinsCases()
    cases.ParseFromString(dumped.stdout)

    for case in cases.cases:
        choices = messages._choices_of(case.choices, "choices")
        got = pins.pinning(choices, why=case.why)
        case.rooms.statements.extend(
            statements_messages.message_of(s) for s in got.rooms
        )
        case.orders.statements.extend(
            statements_messages.message_of(s) for s in got.orders
        )
        case.sides.statements.extend(
            statements_messages.message_of(s) for s in got.sides
        )
        for frame, nms in got.gaps.items():
            case.gaps.add(frame=frame, nm=list(nms))
        case.frame_gaps.extend(got.frame_gaps)

    raw = (_HEADER + text_format.MessageToString(cases)).encode("utf-8")
    formatted = subprocess.run(
        [
            clang_format,
            "--assume-filename=message.textproto",
            f"--style={_CLANG_FORMAT_STYLE}",
        ],
        input=raw,
        capture_output=True,
        check=True,
    ).stdout

    root = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", "."))
    target = Path(args.output)
    if not target.is_absolute():
        target = root / target
    target.write_bytes(formatted)
    print(f"wrote {target} ({len(cases.cases)} cases)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
