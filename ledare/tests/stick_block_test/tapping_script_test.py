# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`tapping_script`'s cell as its layout action drew it, on both PDKs: its
children's tap rails of s, each a rail pin from its cell's left edge to its
right, and its script's segments that continue them from each end.

The test holds that

- the parent's own m1 of s, by which its segments continue the rails, is as
  tall as the rails and at their height, the width that a continuation takes
  of its rail, from the parent's left edge to the left child's rail, between
  the two and from the right one's to the right edge, with no gap;
- the parent's s pins are its two outer pieces, each a pin of its own, as a
  child's rail is its child's metal, which no pin of the parent's covers:
  from the cell's left edge into the left rail, and from the right rail to the
  cell's right edge, at the rails' height.

    tapping_script_test <pdk>|<cells> ...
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

    def metal(self) -> list[Rect]:
        """The drawn cell's own m1 of s, its children's not among it, left
        to right."""
        return sorted(
            (s.rect for s in self.cell.shapes if s.layer == "m1" and s.net == "s"),
            key=lambda r: r.x0,
        )


def _drawn() -> Iterator[_Drawn]:
    for argument in sys.argv[1:]:
        pdk, cells_path = argument.split("|")
        library = cell_pb2.Library.FromString(_runfile(cells_path).read_bytes())
        yield _Drawn(pdk, from_library(library))


class TappingScriptTest(unittest.TestCase):
    drawn: list[_Drawn]

    @classmethod
    def setUpClass(cls) -> None:
        cls.drawn = list(_drawn())

    def test_both_processes(self) -> None:
        self.assertEqual(sorted(d.pdk for d in self.drawn), ["gf180mcuD", "sky130A"])

    def test_the_continuations_take_their_rails_width_to_the_edges(self) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                left, right = d.rails()
                self.assertEqual((left.y0, left.y1), (right.y0, right.y1))
                metal = d.metal()
                self.assertTrue(metal)
                for rect in metal:
                    self.assertEqual((rect.y0, rect.y1), (left.y0, left.y1), rect)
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

    def test_each_s_pin_is_an_outer_piece(self) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                left, right = d.rails()
                box = d.cell.bbox
                pins = sorted(
                    (p for p in d.cell.pins if p.net == "s"), key=lambda p: p.rect.x0
                )
                self.assertEqual([p.layer for p in pins], ["m1", "m1"])
                outer_left, outer_right = (p.rect for p in pins)
                # Each from the cell's edge into its rail, at its height.
                self.assertEqual(outer_left.x0, box.x0)
                self.assertTrue(left.x0 <= outer_left.x1 <= left.x1, outer_left)
                self.assertEqual(outer_right.x1, box.x1)
                self.assertTrue(right.x0 <= outer_right.x0 <= right.x1, outer_right)
                for rect in (outer_left, outer_right):
                    self.assertEqual((rect.y0, rect.y1), (left.y0, left.y1), rect)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
