# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What `cut_paired_nested`'s build drew, on each PDK, holds of a pair's axis
across two levels of cuts (stick_format.md, "Its depth"; proposals/
stick_hierarchy.md, "Symmetry across a cut"):

- `load`, as its own chain drew it at level 2, and `both`, at level 1,
  have boxes asymmetric about their axes, their x = 0, as an extra column
  of vss stands on each one's left alone: a placer that stood one by its
  box's middle would stand it elsewhere than by its axis;
- `both`, at level 1, stands each of its two callees mirrored with its axis
  on its own, at x = 0, and the block stands `both` so on its own, by the
  axis that `both`'s part composes of its callees': the scopes of the flat
  cell, `both`, `both/load` and `both/pair`, are each placed at x = 0, the
  two callees mirrored, and the records of their rows centred there, in the
  block's frame as in theirs;
- the block's one fill is mirrored about that axis, over the band that its
  box spans on both sides: every square there has its image, where the
  PDK's fill draws any (sky130A's; gf180mcuD's draws none in a cell so
  small, its marks over the box alone).
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.layout.fill import fill_cells

ARGUMENTS = argparse.Namespace()

# A rectangle in nm: x0, y0, x1, y1.
_Box = tuple[int, int, int, int]


def _file(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _built(pdk: str, suffix: str) -> Path:
    """The file or directory of `cut_paired_nested_<pdk>_stick` that ends
    with `cut_paired_nested_<pdk>_stick<suffix>`."""
    wanted = f"cut_paired_nested_{pdk}_stick{suffix}"
    found = [p for p in ARGUMENTS.stick if p.endswith(wanted)]
    if len(found) != 1:
        raise FileNotFoundError(f"{wanted}: {found}")
    return _file(found[0])


def _mirrored(box: _Box) -> _Box:
    x0, y0, x1, y1 = box
    return (-x1, y0, -x0, y1)


def _top(library: cell_pb2.Library) -> cell_pb2.Cell:
    (top,) = [c for c in library.cells if c.name == library.top]
    return top


class CutPairedNestedTest(unittest.TestCase):
    def _cell(self, pdk: str) -> cell_pb2.Cell:
        return _top(
            cell_pb2.Library.FromString(_file(ARGUMENTS.cells[pdk]).read_bytes())
        )

    def test_load_and_both_are_of_boxes_asymmetric_about_their_axes(self) -> None:
        for pdk in ARGUMENTS.pdks:
            for level, name in ((2, "load"), (1, "both")):
                with self.subTest(pdk=pdk, subcell=name):
                    path = _built(pdk, f"_level_{level}_cells") / name / "cells.binpb"
                    geometry = _top(
                        cell_pb2.Library.FromString(path.read_bytes())
                    ).geometry
                    x0 = min(s.rect.x0 for s in geometry.shapes)
                    x1 = max(s.rect.x1 for s in geometry.shapes)
                    self.assertLess(x0, -x1, (x0, x1))

    def test_each_level_stands_on_the_axis_of_the_one_above(self) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                geometry = self._cell(pdk).geometry
                self.assertEqual(
                    sorted(
                        (s.path, s.x, s.rotation, s.mirror) for s in geometry.subcells
                    ),
                    [
                        ("both", 0, 0, False),
                        ("both/load", 0, 180, True),
                        ("both/pair", 0, 180, True),
                    ],
                )
                rows = [r for s in geometry.subcells for r in s.transistor_rows]
                self.assertTrue(rows)
                for row in rows:
                    self.assertTrue(row.symmetric)
                    self.assertEqual(row.active.x0, -row.active.x1)

    def test_the_fill_is_mirrored_about_the_axis(self) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                library = gdstk.read_gds(str(_file(ARGUMENTS.gds[pdk])), unit=1e-9)
                (fill,) = [
                    c
                    for c in library.cells
                    if isinstance(c, gdstk.Cell) and c.name.endswith(fill_cells.SUFFIX)
                ]
                box = self._cell(pdk).geometry
                x0 = min(s.rect.x0 for s in box.shapes)
                x1 = max(s.rect.x1 for s in box.shapes)
                half = min(-x0, x1)
                squares: set[tuple[int, int, _Box]] = set()
                for polygon in fill.polygons:
                    (a, b) = polygon.bounding_box()
                    rect = (round(a[0]), round(a[1]), round(b[0]), round(b[1]))
                    # The marks over the box, which keep a chip's fill off
                    # it, as wide as the box: no square of the fill's.
                    if rect[0] <= x0 and x1 <= rect[2]:
                        continue
                    squares.add((polygon.layer, polygon.datatype, rect))
                banded = [s for s in squares if -half <= s[2][0] and s[2][2] <= half]
                # gf180mcuD's fill draws no square in a cell so small, its
                # marks alone, so nothing there is held to its image;
                # sky130A's draws some within the band, which must be there
                # for the images to be checked at all.
                if pdk == "sky130A":
                    self.assertTrue(
                        banded, f"no fill within the band: {sorted(squares)}"
                    )
                else:
                    self.assertEqual(bool(banded), bool(squares), sorted(squares))
                for layer, datatype, rect in banded:
                    self.assertIn((layer, datatype, _mirrored(rect)), squares)


def _pairs(values: list[str]) -> dict[str, str]:
    return dict(value.split("|", 1) for value in values)


def _main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--cells", action="append", default=[], help="<pdk>|<cells.binpb>"
    )
    parser.add_argument("--gds", action="append", default=[], help="<pdk>|<filled GDS>")
    parser.add_argument(
        "--stick",
        nargs="+",
        default=[],
        help="the files of cut_paired_nested_<pdk>_stick",
    )
    global ARGUMENTS
    ARGUMENTS, rest = parser.parse_known_args()
    ARGUMENTS.cells = _pairs(ARGUMENTS.cells)
    ARGUMENTS.gds = _pairs(ARGUMENTS.gds)
    ARGUMENTS.pdks = sorted(ARGUMENTS.cells)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
