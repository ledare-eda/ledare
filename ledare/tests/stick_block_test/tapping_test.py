# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`tapping`'s cell as its layout action drew it, on both PDKs: its
children's tap rails of s, each exported to both of its cell's edges, and
its own wire that continues them.

The test holds that

- each child's s pin is one rectangle on m1, from its cell's left edge to
  its right, where `drawn_tapped`'s diagram exports its tap rail to both
  edges (`rail(..., to = ["left", "right"], pin = True)`), the child's
  rail as a parent's rows read it;
- the parent's own m1 of s, which its wire on m1 continues the rails by, is
  as tall as the rails and at their height, from the parent's left edge to
  the left child's rail, between the two and from the right one's to the
  right edge, so that the parent's supply is as wide as its children's;
- the parent's s pin is that metal, its pieces at its edges among it.

    tapping_test <pdk>|<cells> ...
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

    def rails(self) -> list[Rect]:
        """Each child's s pin where the cell places it, left to right: one
        each."""
        found: list[Rect] = []
        for instance in sorted(self.cell.instances, key=lambda i: i.bbox.x0):
            (pin,) = instance.pins("s")
            found.append(pin.rect)
        return found

    def metal(self, net: str) -> list[Rect]:
        """The drawn cell's own m1 of `net`, its children's not among it,
        left to right."""
        return sorted(
            (s.rect for s in self.cell.shapes if s.layer == "m1" and s.net == net),
            key=lambda r: r.x0,
        )


def _drawn() -> Iterator[_Drawn]:
    for argument in sys.argv[1:]:
        pdk, cells_path = argument.split("|")
        library = cell_pb2.Library.FromString(_runfile(cells_path).read_bytes())
        yield _Drawn(pdk, from_library(library))


class TappingTest(unittest.TestCase):
    drawn: list[_Drawn]

    @classmethod
    def setUpClass(cls) -> None:
        cls.drawn = list(_drawn())

    def test_both_processes(self) -> None:
        self.assertEqual(sorted(d.pdk for d in self.drawn), ["gf180mcuD", "sky130A"])

    def test_each_childs_tap_rail_is_one_pin_from_edge_to_edge(self) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                self.assertEqual(len(d.cell.instances), 2)
                for instance in d.cell.instances:
                    (pin,) = instance.pins("s")
                    self.assertEqual(pin.layer, "m1")
                    box = instance.bbox
                    self.assertEqual((pin.rect.x0, pin.rect.x1), (box.x0, box.x1))

    def test_the_parent_continues_the_rails_at_their_width_to_its_edges(
        self,
    ) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                left, right = d.rails()
                self.assertEqual((left.y0, left.y1), (right.y0, right.y1))
                metal = d.metal("s")
                self.assertTrue(metal)
                for rect in metal:
                    self.assertEqual((rect.y0, rect.y1), (left.y0, left.y1), rect)
                # From the cell's left edge to the left rail, between the
                # two and from the right one to the right edge, with no gap.
                box = d.cell.bbox
                spans = sorted(
                    [(r.x0, r.x1) for r in metal]
                    + [(left.x0, left.x1), (right.x0, right.x1)]
                )
                self.assertEqual(spans[0][0], box.x0)
                self.assertEqual(max(x1 for _, x1 in spans), box.x1)
                reached = spans[0][1]
                for x0, x1 in spans[1:]:
                    self.assertLessEqual(x0, reached, spans)
                    reached = max(reached, x1)

    def test_the_parents_s_pins_are_its_metal_at_its_edges(self) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                pins = [p for p in d.cell.pins if p.net == "s"]
                self.assertTrue(pins)
                box = d.cell.bbox
                ends = {p.rect.x0 for p in pins} | {p.rect.x1 for p in pins}
                self.assertIn(box.x0, ends)
                self.assertIn(box.x1, ends)
                (rail, _) = d.rails()
                for pin in pins:
                    self.assertEqual(pin.layer, "m1")
                    self.assertEqual((pin.rect.y0, pin.rect.y1), (rail.y0, rail.y1))


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
