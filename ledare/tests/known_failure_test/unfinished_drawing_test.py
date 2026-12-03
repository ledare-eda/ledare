# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The unfinished block's layout drawn in a tool's process from the
reference that its arguments give a tool that draws it
(`:unfinished_drawer_arguments`, as a golden test of a block's sizes is
given its layout): its own program edits what its diagram drew
(`layout_edit`), which only its layout action runs, so a drawing in the
process refuses, naming the targets that hold its layout
(decisions/blocks.md, "One of Ledare's fixtures, under //ledare/tests, may
edit what its stick diagram drew, ...").

Usage: unfinished_drawing_test.py <the rlocation of unfinished_drawer_arguments>
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import references
from ledare.layout.errors import LayoutError
from ledare.pdk import testing as pdk_testing
from ledare.tests.known_failure_test.unfinished_pb2 import UnfinishedParameters

ARGUMENTS = ""

_BLOCK = "//ledare/tests/known_failure_test:unfinished"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class UnfinishedDrawingTest(unittest.TestCase):
    def test_a_drawing_in_the_process_refuses(self) -> None:
        lines = _runfile(ARGUMENTS).read_text().splitlines()
        (reference,) = [
            line.removeprefix("--layout=")
            for line in lines
            if line.startswith("--layout=")
        ]
        layout = references.resolve(reference, _runfile)
        pdk = pdk_testing.load("gf180mcuD")
        for draw in (layout, layout.draw):
            with self.assertRaises(LayoutError) as refused:
                draw(UnfinishedParameters(), pdk)
            self.assertIn(f"{_BLOCK}_gf180mcuD_layout", str(refused.exception))


if __name__ == "__main__":
    ARGUMENTS = sys.argv.pop(1)
    unittest.main()
