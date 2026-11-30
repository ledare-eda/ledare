# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The unfinished block's sweep, as `bazel run
//ledare/tests/known_failure_test:unfinished_sweep` runs it, from the file
of arguments that its target writes, and its layout drawn in a tool's
process from the reference that its sweep is given: its own program edits
what its diagram drew (`layout_edit`), which only its layout action runs,
so a sweep that checks a layout refuses at once, and so does a drawing in
the process, each naming the targets that hold its layout
(decisions/blocks.md, "One of Ledare's fixtures, under //ledare/tests, may
edit what its stick diagram drew, ...")."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import references
from ledare.layout.errors import LayoutError
from ledare.pdk import pdk as pdk_lib
from ledare.runfiles import own_path
from ledare.sweep import sweep, sweep_pb2
from ledare.tests.known_failure_test.unfinished_pb2 import UnfinishedParameters

# The sweep's arguments, in the runfiles of `:unfinished_sweep`, which BUILD
# gives the test (`<name>_sweep_arguments`, ledare/ledare.bzl).
_ARGUMENTS = own_path("ledare/tests/known_failure_test/unfinished_sweep_arguments.args")

_BLOCK = "//ledare/tests/known_failure_test:unfinished"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _plan(directory: Path, schematic_only: bool) -> Path:
    plan = sweep_pb2.Sweep(pdk="gf180mcuD", schematic_only=schematic_only)
    plan.variants.add(name="base")
    path = directory / "sweep.txtpb"
    path.write_text(text_format.MessageToString(plan))
    return path


class UnfinishedSweepTest(unittest.TestCase):
    def test_a_sweep_that_checks_a_layout_refuses(self) -> None:
        directory = Path(tempfile.mkdtemp())
        with self.assertRaises(sweep.SweepError) as refused:
            sweep.main(
                [
                    f"@{_ARGUMENTS}",
                    str(_plan(directory, schematic_only=False)),
                    f"--out={directory / 'out'}",
                    "--jobs=1",
                    "--workers=1",
                ]
            )
        self.assertIn(f"{_BLOCK}_gf180mcuD_layout", str(refused.exception))
        self.assertIn("`layout_edit`", str(refused.exception))
        # It refused before it checked any variant.
        self.assertFalse((directory / "out" / "report.txtpb").exists())

    def test_a_drawing_in_the_process_refuses(self) -> None:
        lines = _runfile(_ARGUMENTS).read_text().splitlines()
        (reference,) = [
            line.removeprefix("--layout=")
            for line in lines
            if line.startswith("--layout=")
        ]
        layout = references.resolve(reference, _runfile)
        pdk = pdk_lib.load("gf180mcuD")
        for draw in (layout, layout.draw):
            with self.assertRaises(LayoutError) as refused:
                draw(UnfinishedParameters(), pdk)
            self.assertIn(f"{_BLOCK}_gf180mcuD_layout", str(refused.exception))


if __name__ == "__main__":
    unittest.main()
