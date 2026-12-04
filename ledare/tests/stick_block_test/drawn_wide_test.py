# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The fill of the variant `drawn_wide`, as the build draws and fills it: a
block has its fill and its marks on every layer that the PDK fills, as no
block leaves a layer open to what places it (a parent routes over a block on
m1 to m5, and the block's fill gives way under its metal in the parent's
layout alone). The variant is wide enough that gf180mcuD's fill draws
squares on m4 and m5, which it keeps 6 um from the cell's edges, so that
the test holds the squares and not only the marks.

    drawn_wide_test <drawn_wide gds>
"""

from __future__ import annotations

import sys
import unittest
from collections import Counter
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.layout import gds as gds_lib
from ledare.layout.fill.fill_cells import SUFFIX
from ledare.pdk import testing as pdk_testing


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


_GDS = _runfile(sys.argv[1])
_FILL = pdk_testing.load("gf180mcuD").descriptor.verification.fill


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


class FillTest(unittest.TestCase):
    def test_the_fill_has_squares_on_m4_and_m5_and_every_mark(self) -> None:
        on = _on(_holder(_GDS))
        for metal in ("m4", "m5"):
            with self.subTest(squares=metal):
                (layer,) = [f for f in _FILL.layers if f.layer == metal]
                self.assertGreater(on[(layer.gds.layer, layer.gds.datatype)], 0)
        # Stripped marks are taken off a placed block's cell alone, and this
        # is a top cell: every mark stands over it.
        for mark in _FILL.marks:
            with self.subTest(mark=mark.name):
                self.assertGreater(on[(mark.gds.layer, mark.gds.datatype)], 0)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
