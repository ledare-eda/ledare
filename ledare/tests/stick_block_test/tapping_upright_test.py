# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`tapping_upright`'s cell as its layout action drew it, on both PDKs: its
child's tap rail of s, exported to both of the child's edges and stood
upright by a quarter turn, and its own column that continues it.

The test holds that

- the child's s pin is one rectangle on m1, from its turned cell's bottom
  edge to its top, narrower than it is tall: the child's rail standing
  upright, as a parent's rows read it;
- the parent's own m1 of s, which its column on m1 continues the rail by,
  is as wide as the rail and on it, from the parent's bottom edge to the
  rail and from the rail to the top edge, so that the parent's supply is
  as wide as its child's;
- the parent's s pins are that metal, one at each of its edges.

    tapping_upright_test <pdk>|<cells> ...
"""

from __future__ import annotations

import sys
import unittest
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.geometry import Rect


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@dataclass(frozen=True)
class _Drawn:
    """A PDK's cell as drawn."""

    pdk: str
    cell: Cell

    def rail(self) -> Rect:
        """The child's s pin where the cell places it."""
        (instance,) = self.cell.instances
        (pin,) = instance.pins("s")
        return pin.rect

    def metal(self, net: str) -> list[Rect]:
        """The drawn cell's own m1 of `net`, its child's not among it,
        bottom to top."""
        return sorted(
            (s.rect for s in self.cell.shapes if s.layer == "m1" and s.net == net),
            key=lambda r: r.y0,
        )


def _drawn() -> Iterator[_Drawn]:
    for argument in sys.argv[1:]:
        pdk, cells_path = argument.split("|")
        library = cell_pb2.Library.FromString(_runfile(cells_path).read_bytes())
        yield _Drawn(pdk, from_library(library))


class TappingUprightTest(unittest.TestCase):
    drawn: list[_Drawn]

    @classmethod
    def setUpClass(cls) -> None:
        cls.drawn = list(_drawn())

    def test_both_processes(self) -> None:
        self.assertEqual(sorted(d.pdk for d in self.drawn), ["gf180mcuD", "sky130A"])

    def test_the_childs_tap_rail_stands_upright_one_pin_from_edge_to_edge(
        self,
    ) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                (instance,) = d.cell.instances
                (pin,) = instance.pins("s")
                self.assertEqual(pin.layer, "m1")
                box = instance.bbox
                self.assertEqual((pin.rect.y0, pin.rect.y1), (box.y0, box.y1))
                self.assertLess(pin.rect.x1 - pin.rect.x0, pin.rect.y1 - pin.rect.y0)

    def test_the_parent_continues_the_rail_at_its_width_to_its_edges(self) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                rail = d.rail()
                metal = d.metal("s")
                self.assertTrue(metal)
                for rect in metal:
                    self.assertEqual((rect.x0, rect.x1), (rail.x0, rail.x1), rect)
                # From the cell's bottom edge to its top, through the rail,
                # with no gap.
                box = d.cell.bbox
                spans = sorted([(r.y0, r.y1) for r in metal] + [(rail.y0, rail.y1)])
                self.assertEqual(spans[0][0], box.y0)
                self.assertEqual(max(y1 for _, y1 in spans), box.y1)
                reached = spans[0][1]
                for y0, y1 in spans[1:]:
                    self.assertLessEqual(y0, reached, spans)
                    reached = max(reached, y1)

    def test_the_parents_s_pins_are_its_metal_at_its_edges(self) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                pins = [p for p in d.cell.pins if p.net == "s"]
                self.assertEqual(len(pins), 2)
                box = d.cell.bbox
                ends = {p.rect.y0 for p in pins} | {p.rect.y1 for p in pins}
                self.assertIn(box.y0, ends)
                self.assertIn(box.y1, ends)
                rail = d.rail()
                for pin in pins:
                    self.assertEqual(pin.layer, "m1")
                    self.assertEqual((pin.rect.x0, pin.rect.x1), (rail.x0, rail.x1))


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
