# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes the fixture of variants_action_test: a layout as GDS whose top
places a cell twice, once mirrored, that places a child with a too-narrow
Metal1, on gf180mcuD, so that the deck, run hierarchically, reports the
violation in two variants of the child; and its cells as data, a Library
with the top alone, which is all that DRC's adapter needs of them here."""

from __future__ import annotations

import argparse
import datetime
import math
from pathlib import Path

import gdstk

from ledare.layout import cell_pb2


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--gds", type=Path, required=True)
    parser.add_argument("--cells", type=Path, required=True)
    arguments = parser.parse_args()
    library = gdstk.Library()
    child = library.new_cell("CHILD")
    child.add(gdstk.rectangle((0, 0), (2, 0.5), layer=34, datatype=0))
    child.add(gdstk.rectangle((0, 2), (2, 2.1), layer=34, datatype=0))
    middle = library.new_cell("MID")
    middle.add(gdstk.Reference(child, (1, 0)))
    top = library.new_cell("TOP")
    top.add(gdstk.Reference(middle, (0, 0)))
    top.add(gdstk.Reference(middle, (20, 0), rotation=math.pi, x_reflection=True))
    # A fixed time, as gdstk writes the current one otherwise and the action's
    # output would differ from run to run.
    library.write_gds(str(arguments.gds), timestamp=datetime.datetime(2000, 1, 1))
    cells = cell_pb2.Library(
        cells=[cell_pb2.Cell(name="TOP", geometry=cell_pb2.Geometry())],
        top="TOP",
        pdk="gf180mcuD",
    )
    arguments.cells.write_bytes(cells.SerializeToString(deterministic=True))


if __name__ == "__main__":
    main()
