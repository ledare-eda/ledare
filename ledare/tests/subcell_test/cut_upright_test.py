# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`cut_upright`'s cell as its layout action drew it, on both PDKs: its
subcell's tap rail of s, exported to both of the subcell's edges and stood
upright by a quarter turn, and the block's own column that continues it, as
tapping_upright_test holds of a turned child block's
(ledare/tests/stick_block_test).

The test holds that

- the subcell, flattened into the cell, stands turned a quarter;
- the block's own m1 of s, which its column on m1 continues the rail by,
  is one width across, on the subcell's m1 of s that runs at that width
  from the subcell's bottom edge to its top, its tap rail stood upright;
  the two together run from the block's bottom edge to its top;
- the block's s pins are that metal, one at each of its edges.

    cut_upright_test <pdk>|<cells> ...
"""

from __future__ import annotations

import sys
import unittest
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, SubcellScope, from_library
from ledare.layout.geometry import Rect


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _covers(spans: list[tuple[int, int]], low: int, high: int) -> bool:
    """Whether `spans` cover `low` to `high` with no gap."""
    reached = low
    for y0, y1 in sorted(spans):
        if y0 > reached:
            break
        reached = max(reached, y1)
    return reached >= high


@dataclass(frozen=True)
class _Drawn:
    """A PDK's cell as drawn, its subcell flattened into it."""

    pdk: str
    cell: Cell

    def scope(self) -> SubcellScope:
        """The turned subcell's scope."""
        (found,) = [s for s in self.cell.subcells if s.path == "railed"]
        return found

    def metal(self, net: str, scope: str) -> list[Rect]:
        """The m1 of `net` that the drawing of `scope` drew, "" for the
        block's own."""
        return [
            s.rect
            for s in self.cell.shapes
            if s.layer == "m1" and s.net == net and s.scope == scope
        ]


def _drawn() -> Iterator[_Drawn]:
    for argument in sys.argv[1:]:
        pdk, cells_path = argument.split("|")
        library = cell_pb2.Library.FromString(_runfile(cells_path).read_bytes())
        yield _Drawn(pdk, from_library(library))


class CutUprightTest(unittest.TestCase):
    drawn: list[_Drawn]

    @classmethod
    def setUpClass(cls) -> None:
        cls.drawn = list(_drawn())

    def test_both_processes(self) -> None:
        self.assertEqual(sorted(d.pdk for d in self.drawn), ["gf180mcuD", "sky130A"])

    def test_the_subcell_stands_turned_a_quarter(self) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                self.assertEqual(d.scope().transform.rotation, 90)
                self.assertEqual(d.cell.instances, [])

    def test_the_block_continues_the_rail_at_its_width_to_its_edges(self) -> None:
        # The block's own m1 of s, the column, is one width across, on the
        # subcell's rail: the subcell's m1 of s at that width, its tap rail
        # stood upright, runs from the subcell's bottom edge to its top, and
        # with the block's runs from the block's bottom edge to its top.
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                own = d.metal("s", "")
                self.assertTrue(own)
                (across,) = {(r.x0, r.x1) for r in own}
                rail = [r for r in d.metal("s", "railed") if (r.x0, r.x1) == across]
                scope = d.scope()
                box = scope.transform.rect(scope.box)
                self.assertTrue(
                    _covers([(r.y0, r.y1) for r in rail], box.y0, box.y1), rail
                )
                self.assertLess(across[1] - across[0], box.y1 - box.y0)
                cell = d.cell.bbox
                spans = [(r.y0, r.y1) for r in own + rail]
                self.assertTrue(_covers(spans, cell.y0, cell.y1), spans)
                self.assertEqual(min(y0 for y0, _ in spans), cell.y0)

    def test_the_blocks_s_pins_are_its_metal_at_its_edges(self) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                pins = [p for p in d.cell.pins if p.net == "s"]
                self.assertEqual(len(pins), 2)
                box = d.cell.bbox
                ends = {p.rect.y0 for p in pins} | {p.rect.y1 for p in pins}
                self.assertIn(box.y0, ends)
                self.assertIn(box.y1, ends)
                (across,) = {(r.x0, r.x1) for r in d.metal("s", "")}
                for pin in pins:
                    self.assertEqual(pin.layer, "m1")
                    self.assertEqual((pin.rect.x0, pin.rect.x1), across)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
