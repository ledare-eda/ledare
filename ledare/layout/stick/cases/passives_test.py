"""What the passives' cases on Stick draw (resistors_*.stk,
capacitors_*.stk), as the pictures' terminals_test.py and
capacitor_terminals_test.py hold their pictures (stick_blocks.md, 7e5):
landings and runs within a resistor's terminals, each drawn once, a
mirrored pair's vdd on the axis where the rows are placed again wider, and
a capacitor's bottom plate kept its space from other nets' metal of its
layer by the row's own space. The lowering's own checks of the capacitor's
space moved to `ledare/layout/draw/lowering_cases/stick_passives_tests.rs`.

Usage: passives_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import sys
import unittest

from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.case_drawing import drawn
from tools.python import sharded_unittest

_PDKS = ("gf180mcuD", "sky130A")


def _apart(a: Rect, b: Rect) -> int:
    """How far apart two rectangles are, along the axis that parts them
    more; negative where they overlap."""
    return max(a.x0 - b.x1, b.x0 - a.x1, a.y0 - b.y1, b.y0 - a.y1)


def _plate(layout: Layout) -> Shape:
    """The capacitor's bottom plate among the layout's shapes: on its
    layer, under the top plate."""
    (rules,) = layout.tech.rules.capacitors
    (top,) = [s.rect for s in layout.cell.shapes if s.layer == rules.plate]
    (plate,) = [
        s
        for s in layout.cell.shapes
        if s.layer == rules.bottom and s.rect.contains(top)
    ]
    return plate


class ResistorsTest(unittest.TestCase):
    def test_landings_and_runs_stand_within_their_terminals(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = drawn("resistors", "chain", pdk)
                at = drawing.points()
                (placed,) = drawing.rows.rows
                for pin, source in (
                    ("chain.R0.a", ("R0", "a")),
                    ("chain.R0.b", ("R0", "b")),
                    ("chain.R1.a", ("R1", "a")),
                ):
                    terminal = placed.terminal(*source)
                    assert terminal is not None
                    x, y = at[pin]
                    rect = terminal.shape.rect
                    self.assertTrue(
                        rect.x0 < x < rect.x1 and rect.y0 < y < rect.y1,
                        (pin, rect, x, y),
                    )
                # The landing's m1 pad within R0.a's metal.
                terminal = placed.terminal("R0", "a")
                assert terminal is not None
                pads = [
                    shape
                    for name, shape in drawing.lowered.shapes
                    if name == "vin_pin@strap.vin.chain-vin_pin" and shape.layer == "m1"
                ]
                self.assertTrue(pads)
                for pad in pads:
                    self.assertTrue(
                        terminal.shape.rect.contains(pad.rect), (pad, terminal)
                    )
                self.assertEqual(
                    drawing.layout.drawn, {"R0": 1, "R1": 1, "R2": 1, "R3": 1}
                )

    def test_the_loads_vdd_stands_on_the_axis(self) -> None:
        # vdd's column over the loads' vdd contacts, paired with itself,
        # on the axis; the routing widened the gap below the loads, which
        # moved with the rows placed again: its landing stands at R1.a's
        # height there.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = drawn("resistors", "pair", pdk)
                x, y = drawing.points()["vdd_pin@strap.vdd.loads-vdd_pin"]
                self.assertEqual(x, 0)
                first, rows = drawing.first, drawing.rows
                gap = rows.rows[0].envelope.y0 - rows.rows[1].envelope.y1
                placed = first.rows[0].envelope.y0 - first.rows[1].envelope.y1
                self.assertGreater(gap, placed)
                terminal = rows.rows[0].terminal("R1", "a")
                assert terminal is not None
                self.assertTrue(terminal.shape.rect.y0 < y < terminal.shape.rect.y1)


class CapacitorsTest(unittest.TestCase):
    def test_the_bottom_plate_keeps_its_space(self) -> None:
        # Other nets' shapes on the bottom plate's layer stand the capacitor
        # rules' space from it: the row's own space, which the orders
        # against its bound keep, holds them there.
        for pdk in _PDKS:
            for name in ("over", "among"):
                with self.subTest(pdk=pdk, case=name):
                    layout = drawn("capacitors", name, pdk).layout
                    (rules,) = layout.tech.rules.capacitors
                    plate = _plate(layout)
                    others = [
                        s.rect
                        for s in layout.cell.shapes
                        if s.layer == rules.bottom and s.net != plate.net
                    ]
                    self.assertTrue(others)
                    nearest = min(_apart(r, plate.rect) for r in others)
                    self.assertGreaterEqual(nearest, rules.space_nm)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
