# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A lowering that widens the gap between two rows of cells, on `placing`'s
own outputs as its actions wrote them, on both PDKs.

`placing`'s diagram lays a track of its own on m2 between its two rows of
cells, which the rows' step stacks as near as the rules between their
shapes allow. On gf180mcuD the track keeps from the cells' own metal on m2
more than the gap leaves it: the lowering's solve widens the gap between
them for the track, and the drawing step places the rows again where it
widened them (layout.py, `_widened`). On sky130A the cells' own metal on m2
leaves the track room in the gap, as the rows no longer hold the routing off
their fill there (proposals/done/fill_under_parents.md, step 2), and the rows
stand as placed. The test reads the rows as `place_rows` placed them, before
the lowering, and the cell that the layout action drew, and holds that

- the gap between the rows is wider in the drawn cell than as placed on
  gf180mcuD, the upper row moved up, away from the lower, and on sky130A
  each row stands where it was placed;
- each cell moved with its row, by its row's move, and none across: each
  of its pins, where the drawn cell places it, is its contact as placed,
  moved so;
- the routes land on the pins where the cells moved: on each d and g pin,
  which its tracks land on from m4, a via3 cut, and every via3 cut of the
  parent's over a cell stands within a pin of its net, with m3's enclosure
  of it, the lowering's cut fill kept within the pin as its solve held the
  pad; and m2 of s on each cell's rail pin, which its wires continue.

    placing_widened_test <pdk>|<rows>|<cells> ...
"""

from __future__ import annotations

import sys
import unittest
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, Instance, from_library
from ledare.layout.geometry import Rect
from ledare.layout.rows import placed_pb2
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing

# The rows of cells, from top to bottom, and the instances in each.
_ROWS = {"upper": ("X1", "X2"), "lower": ("X3", "X4")}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@dataclass(frozen=True)
class _Drawn:
    """A PDK's rows as `place_rows` placed them and the cell as drawn."""

    pdk: str
    rows: dict[str, placed_pb2.Row]
    cell: Cell

    def instances(self, row: str) -> list[Instance]:
        names = _ROWS[row]
        return [i for i in self.cell.instances if i.name in names]

    def box(self, row: str) -> Rect:
        """The box of `row`'s cells where the drawn cell places them."""
        boxes = [i.bbox for i in self.instances(row)]
        return Rect(
            min(b.x0 for b in boxes),
            min(b.y0 for b in boxes),
            max(b.x1 for b in boxes),
            max(b.y1 for b in boxes),
        )

    def moved(self, row: str) -> int:
        """How far up the drawing placed `row` from where it was placed."""
        return self.box(row).y0 - self.rows[row].envelope.y0

    def metal(self, layer: str, net: str) -> list[Rect]:
        """The drawn cell's own shapes of `net` on `layer`, its children's
        not among them."""
        return [s.rect for s in self.cell.shapes if s.layer == layer and s.net == net]


def _drawn() -> Iterator[_Drawn]:
    for argument in sys.argv[1:]:
        pdk, rows_path, cells_path = argument.split("|")
        rows = placed_pb2.Rows.FromString(_runfile(rows_path).read_bytes())
        library = cell_pb2.Library.FromString(_runfile(cells_path).read_bytes())
        yield _Drawn(
            pdk,
            {r.name: r for r in rows.rows if r.name in _ROWS},
            from_library(library),
        )


class WidenedTest(unittest.TestCase):
    drawn: list[_Drawn]

    @classmethod
    def setUpClass(cls) -> None:
        cls.drawn = list(_drawn())

    def test_both_processes(self) -> None:
        self.assertEqual(sorted(d.pdk for d in self.drawn), ["gf180mcuD", "sky130A"])

    def test_the_lowering_widened_the_gap_between_the_rows(self) -> None:
        for d in self.drawn:
            with self.subTest(pdk=d.pdk):
                self.assertEqual(set(d.rows), set(_ROWS))
                placed = d.rows["upper"].envelope.y0 - d.rows["lower"].envelope.y1
                drawn = d.box("upper").y0 - d.box("lower").y1
                if d.pdk == "gf180mcuD":
                    self.assertGreater(drawn, placed)
                    self.assertGreater(d.moved("upper"), d.moved("lower"))
                else:
                    self.assertEqual(drawn, placed)
                    self.assertEqual((d.moved("upper"), d.moved("lower")), (0, 0))

    def test_each_cell_moved_with_its_row(self) -> None:
        """Each contact of a row, as placed, moved up by the row's move, is
        the pin of its instance and port where the drawn cell places the
        instance: whatever its orientation, a cell moved with its row
        alone, and nothing of it across."""
        for d in self.drawn:
            for row, names in _ROWS.items():
                by = d.moved(row)
                instances = {i.name: i for i in d.instances(row)}
                self.assertEqual(set(instances), set(names))
                found: dict[tuple[str, str], set[Rect]] = {}
                for contact in d.rows[row].contacts:
                    # `<row>.<instance>.<port>`, `.<k>` after it where a
                    # port has several pins.
                    _, name, port, *_ = contact.name.split(".")
                    found.setdefault((name, port), set()).add(
                        Rect.of(contact.shape.rect).moved(0, by)
                    )
                for (name, port), rects in found.items():
                    with self.subTest(pdk=d.pdk, instance=name, port=port):
                        self.assertEqual(
                            rects, {p.rect for p in instances[name].pins(port)}
                        )
                self.assertEqual({name for name, _ in found}, set(names), (d.pdk, row))

    def test_the_routes_land_on_the_pins_where_the_cells_moved(self) -> None:
        for d in self.drawn:
            for instance in d.cell.instances:
                for port, layer in (("d", "via3"), ("g", "via3"), ("s", "m2")):
                    for pin in instance.pins(port):
                        with self.subTest(pdk=d.pdk, instance=instance.name, port=port):
                            self.assertTrue(
                                any(pin.rect.overlaps(r) for r in d.metal(layer, port)),
                                pin,
                            )

    def test_the_cuts_on_a_cell_stand_within_its_pins(self) -> None:
        """Every via3 cut of the parent's over a cell stands within one of
        that cell's pins of its net, m3's enclosure of it too, on its
        sides one way and its ends the other."""
        for d in self.drawn:
            enclosure = Tech(pdk_testing.load(d.pdk)).enclosure("m3", "via3")
            for instance in d.cell.instances:
                for net in ("d", "g"):
                    pins = [p.rect for p in instance.pins(net)]
                    for cut in d.metal("via3", net):
                        if not cut.overlaps(instance.bbox):
                            continue
                        with self.subTest(pdk=d.pdk, instance=instance.name, cut=cut):
                            self.assertTrue(
                                any(
                                    pin.contains(cut.grown(x, y))
                                    for pin in pins
                                    for x, y in (
                                        (enclosure.sides, enclosure.ends),
                                        (enclosure.ends, enclosure.sides),
                                    )
                                ),
                                (cut, pins),
                            )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
