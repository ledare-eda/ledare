# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The layers that a stick diagram leaves open, as the build draws and fills
its block: the variant `drawn_open`, whose parameters make its diagram's
`leave_open("m4", "m5", ...)` exist (`when = opened`), and `drawn_wide`, at
the same sizes, whose parameters don't. Both are wide enough that
gf180mcuD's fill draws squares on m4 and m5, which it keeps 6 um from the
cell's edges, so that the test holds the squares and not only the marks.

- The finished cell that the open variant's layout action drew states m4
  and m5 open, with the diagram's reason, and the wide variant's states
  nothing open.
- The wide variant's fill, which the fill action drew from its cell, has
  squares on m4 and on m5 and every mark; the open variant's has none of
  the squares on m4 or m5, nor the marks that keep their fill out over its
  box, but the wide variant's squares on every other layer and every
  other mark.

    drawn_open_test <drawn_open cells> <drawn_open gds> <drawn_wide cells>
        <drawn_wide gds>
"""

from __future__ import annotations

import sys
import unittest
from collections import Counter
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.layout import gds as gds_lib
from ledare.layout.fill.fill_cells import SUFFIX
from ledare.pdk import pdk as pdk_lib

_OPENED = ("m4", "m5")
_WHY = "a parent routes over the transistor"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


_OPEN_CELLS, _OPEN_GDS, _WIDE_CELLS, _WIDE_GDS = (
    _runfile(path) for path in sys.argv[1:5]
)
_FILL = pdk_lib.load("gf180mcuD").descriptor.verification.fill


def _top(path: Path) -> cell_pb2.Cell:
    """The top cell of the cells at `path`, as the layout action wrote
    them."""
    library = cell_pb2.Library.FromString(path.read_bytes())
    (top,) = [c for c in library.cells if c.name == library.top]
    return top


def _holder(path: Path) -> gdstk.Cell:
    """The cell that holds the fill and the marks of the filled GDS at
    `path`'s top cell."""
    library = gdstk.read_gds(str(path), unit=gds_lib.UNIT)
    (top,) = library.top_level()
    assert isinstance(top, gdstk.Cell)
    (holder,) = [c for c in library.cells if c.name == top.name + SUFFIX]
    assert isinstance(holder, gdstk.Cell)
    return holder


def _on(holder: gdstk.Cell) -> Counter[tuple[int, int]]:
    """How many shapes `holder` draws on each GDS layer."""
    return Counter((p.layer, p.datatype) for p in holder.polygons)


class OpenLayersTest(unittest.TestCase):
    def test_the_cell_states_the_diagrams_open_layers(self) -> None:
        stated = [
            (tuple(s.layers), s.why) for s in _top(_OPEN_CELLS).geometry.open_layers
        ]
        self.assertEqual(stated, [(_OPENED, _WHY)])
        self.assertEqual(list(_top(_WIDE_CELLS).geometry.open_layers), [])

    def test_the_fill_leaves_the_open_layers_alone(self) -> None:
        opened, closed = _on(_holder(_OPEN_GDS)), _on(_holder(_WIDE_GDS))
        for layer in _FILL.layers:
            gds = (layer.gds.layer, layer.gds.datatype)
            with self.subTest(squares=layer.layer):
                if layer.layer in _OPENED:
                    # The closed cell's fill holds squares here, so that
                    # their absence in the open one's is the statement's.
                    self.assertGreater(closed[gds], 0)
                    self.assertEqual(opened[gds], 0)
                else:
                    # The layers that it doesn't leave open are filled as
                    # the closed cell's are.
                    self.assertEqual(opened[gds], closed[gds])
        # Stripped marks are taken off a placed block's cell alone, and these
        # are top cells: every mark stands over the closed one.
        for mark in _FILL.marks:
            with self.subTest(mark=mark.name):
                gds = (mark.gds.layer, mark.gds.datatype)
                self.assertGreater(closed[gds], 0)
                self.assertEqual(
                    opened[gds] > 0, not set(mark.keeps) & set(_OPENED), mark.keeps
                )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
