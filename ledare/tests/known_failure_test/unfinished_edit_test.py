# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the unfinished block's edit (unfinished_edit.py) added to its drawn
GDS, against what it added to its cells, on each process: the shapes that
the edited cells hold beyond those that the drawing wrote are the
rectangles that the edited GDS holds beyond the drawing's, each on its
layer's GDS layer and datatype, as the PDK's descriptor names them. On
gf180mcuD they are the stub of m1 and the n-well; on sky130A, where its
parameters set neither, none. The golden test holds the cells and the
golden's Drawing to each other, and reads no GDS.

    unfinished_edit_test <rlocation> ...

Each process's files are among the arguments by their names: the PDK's
descriptor, `<pdk>.binpb`, and the fixture's `unfinished_<pdk>_` files, the
cells and the drawn GDS that the drawing wrote, `unedited_cells.binpb` and
`unedited_drawn.gds`, and those that the edit wrote, `cells.binpb` and
`drawn.gds`.
"""

from __future__ import annotations

import sys
import unittest
from collections import Counter
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.pdk import pdk_pb2

# What the edit adds on each process, by layer, as its parameters there ask.
_ADDED = {"gf180mcuD": ["m1", "nwell"], "sky130A": []}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _top(path: Path) -> tuple[str, cell_pb2.Geometry]:
    library = cell_pb2.Library.FromString(path.read_bytes())
    (top,) = [c for c in library.cells if c.name == library.top]
    return library.top, top.geometry


def _shapes(
    geometry: cell_pb2.Geometry,
) -> Counter[tuple[str, str, int, int, int, int]]:
    return Counter(
        (s.layer, s.net, s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1)
        for s in geometry.shapes
    )


def _polygons(
    path: Path, top: str
) -> Counter[tuple[int, int, tuple[tuple[int, int], ...]]]:
    """The top cell's polygons, each by its GDS layer, its datatype and its
    points in nm, in their order."""
    library = gdstk.read_gds(str(path))
    (cell,) = [c for c in library.cells if isinstance(c, gdstk.Cell) and c.name == top]
    scale = library.unit / 1e-9
    return Counter(
        (
            polygon.layer,
            polygon.datatype,
            tuple((round(x * scale), round(y * scale)) for x, y in polygon.points),
        )
        for polygon in cell.polygons
    )


def _rectangle(points: tuple[tuple[int, int], ...]) -> tuple[int, int, int, int] | None:
    """The rectangle that `points` outline, or None where they outline
    another polygon: four corners, on two x's and two y's, each edge around
    the boundary, the last corner's to the first's too, along x or along y
    alone, so that a polygon that crosses itself on the same corners, a bow
    tie, is none."""
    xs = sorted({x for x, _ in points})
    ys = sorted({y for _, y in points})
    if len(points) != 4 or len(xs) != 2 or len(ys) != 2:
        return None
    for (x0, y0), (x1, y1) in zip(points, points[1:] + points[:1]):
        if (x0 == x1) == (y0 == y1):
            return None
    return xs[0], ys[0], xs[1], ys[1]


def _file(pdk: str, name: str) -> str:
    """The argument whose path ends in `name`, of the fixture's files on
    `pdk`, or the PDK's descriptor."""
    end = f"/{pdk}.binpb" if name == "descriptor" else f"/unfinished_{pdk}_{name}"
    (found,) = [argument for argument in sys.argv[1:] if argument.endswith(end)]
    return found


class UnfinishedEditTest(unittest.TestCase):
    def test_a_rectangle_is_four_edges_along_x_or_y(self) -> None:
        self.assertEqual(_rectangle(((0, 0), (10, 0), (10, 5), (0, 5))), (0, 0, 10, 5))
        # A bow tie on the same corners crosses itself.
        self.assertIsNone(_rectangle(((0, 0), (10, 5), (10, 0), (0, 5))))
        self.assertIsNone(_rectangle(((0, 0), (10, 0), (0, 5), (10, 5))))

    def test_the_gds_gains_what_the_cells_gain(self) -> None:
        for pdk in sorted(_ADDED):
            descriptor = _file(pdk, "descriptor")
            unedited_cells = _file(pdk, "unedited_cells.binpb")
            unedited_gds = _file(pdk, "unedited_drawn.gds")
            cells = _file(pdk, "cells.binpb")
            gds = _file(pdk, "drawn.gds")
            with self.subTest(pdk=pdk):
                layers = {
                    layer.name: (layer.gds.layer, layer.gds.datatype)
                    for layer in pdk_pb2.Pdk.FromString(
                        _runfile(descriptor).read_bytes()
                    ).layout.layers
                }
                top, before = _top(_runfile(unedited_cells))
                edited_top, after = _top(_runfile(cells))
                self.assertEqual(edited_top, top)
                added = _shapes(after) - _shapes(before)
                self.assertEqual(_shapes(before) - _shapes(after), Counter())
                self.assertEqual(
                    sorted(layer for layer, *_ in added.elements()), _ADDED[pdk]
                )
                drawn = _polygons(_runfile(unedited_gds), top)
                written = _polygons(_runfile(gds), top)
                self.assertEqual(drawn - written, Counter())
                gained = sorted(
                    (layer, datatype, _rectangle(points))
                    for layer, datatype, points in (written - drawn).elements()
                )
                self.assertEqual(
                    gained,
                    sorted(
                        (*layers[layer], (x0, y0, x1, y1))
                        for layer, _, x0, y0, x1, y1 in added.elements()
                    ),
                )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
