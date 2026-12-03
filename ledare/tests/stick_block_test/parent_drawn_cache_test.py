# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The parent drawn from its diagram in the test's process, as a sweep draws
it (ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), its child's cells
drawn first (ledare.layout.child_cells.drawn): a cell drawn is drawn once
for each set of the children's cells, and every call is checked, a cell
drawn or not, so that a warm cache neither gives the cell drawn with other
children's cells nor draws a parent without them (commit 28684ea7c).

    parent_drawn_cache_test <rlocation of parent_drawn_drawn_golden's arguments>
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import parameters
from ledare.layout import cell_pb2, child_cells, references
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.errors import LayoutError
from ledare.pdk import testing as pdk_testing

_ARGUMENTS: list[str] = []


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class CacheTest(unittest.TestCase):
    def test_a_cell_is_drawn_once_for_each_set_of_childrens_cells(self) -> None:
        lines = _runfile(_ARGUMENTS[0]).read_text().splitlines()
        (reference,) = [a.removeprefix("--layout=") for a in lines if "--layout=" in a]
        (rlocation,) = [
            a.removeprefix("--parameters-file=gf180mcuD=")
            for a in lines
            if a.startswith("--parameters-file=gf180mcuD=")
        ]
        declared = child_cells.child_layouts(
            [
                a.removeprefix("--child-layout=")
                for a in lines
                if "--child-layout=" in a
            ],
            references.resolver(_runfile),
        )
        parent = references.resolve(reference, _runfile)
        pdk = pdk_testing.load("gf180mcuD")
        given = parameters.read_binary(
            _runfile(rlocation), parent.schematic.parameters_type, rlocation
        )
        block = parent.schematic(given, pdk)
        cells = child_cells.drawn(block, pdk, declared)
        drawn = parent(given, pdk, cells)
        self.assertIs(parent(given, pdk, cells), drawn)
        # Other cells beside the child's: drawn again, not the first.
        other = ChildCell.of_library(
            cell_pb2.Library(pdk=pdk.name, top="other"), "a test"
        )
        more = ChildCells([*cells, other])
        self.assertIsNot(parent(given, pdk, more), drawn)
        # Without the child's cells, after the cell is drawn: refused.
        for children in (None, ChildCells([other])):
            with (
                self.subTest(children="none" if children is None else "other"),
                self.assertRaisesRegex(LayoutError, "pass `children`"),
            ):
                parent(given, pdk, children)


if __name__ == "__main__":
    _ARGUMENTS.extend(sys.argv[1:])
    unittest.main(argv=sys.argv[:1])
