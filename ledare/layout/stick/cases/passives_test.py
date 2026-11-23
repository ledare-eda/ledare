"""What the passives' cases on Stick draw (resistors_*.stk,
capacitors_*.stk), as the pictures' terminals_test.py and
capacitor_terminals_test.py hold their pictures (stick_blocks.md, 7e5):
landings and runs within a resistor's terminals, each drawn once, a
mirrored pair's vdd on the axis where the rows are placed again wider; a
capacitor's bottom plate kept its space from other nets' metal of its
layer by the row's own space, which the proof needs, a via down from its
top terminal refused on the plate, and an object's own space on a metal
that it stands for.

Usage: passives_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import sys
import unittest
from dataclasses import replace

from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing.graph import Graph, Pin, Segment, Via
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.layout.routing.lowering import Object
from ledare.layout.routing.lowering.results import Unproven
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.case_drawing import drawn, prepared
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


def _spaceless(native: NativeRows) -> dict[str, Object]:
    """The rows' objects with no space of their own (`lowered.objects_of`,
    its spaces dropped)."""
    return {name: replace(o, spaces={}) for name, o in objects_of(native).items()}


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

    def test_without_its_space_the_proof_refuses_unrelated_metal(self) -> None:
        # Without the row's own space, SKY130's unrelated m3 column is too
        # close; gf180mcuD's nearest, a via's m4 pad on the plate's own net
        # 0.355 um from the plate, which the deck's MIMTM.1 holds 1.2 um from
        # the plate as it grows it, whatever the net (one MIMTM.1 violation
        # where the lowering drew it).
        expected = {
            "sky130A": r"\(m3, x\) and row\.cc \(m3, out\) lack a proven "
            "separation of 1.2 um from a MIM capacitor's bottom plate on "
            "another net",
            "gf180mcuD": r"\(m4, out\) and row\.cc \(m4, out\) lack a proven "
            "separation of 1.2 um from a MIM capacitor's bottom plate as the "
            "decks grow it 1.06 um from its top plate, whatever the net",
        }
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, native, graph = prepared("capacitors", "over", pdk)
                with self.assertRaisesRegex(Unproven, expected[pdk]):
                    apply_lowering(layout, graph, native.pins, _spaceless(native))

    def test_the_plate_s_space_widens_a_gap(self) -> None:
        # On sky130A, CC.a's m4 run turning down at a via between the rows,
        # and an m3 column from it to RZ.b, put the via's m3 pad under the
        # plate: the lowering widens the gap between the rows, 1.2 um as
        # placed, until the pad stands the plate's space below it.
        layout, native, _ = prepared("capacitors", "over", "sky130A")
        graph = Graph(
            nodes=(
                Pin("a", "cc.CC.a"),
                Via("turn", "m3", "m4"),
                Pin("b", "rz.RZ.b"),
                Via("lower", "m1", "m3", at="b"),
            ),
            segments=(
                Segment("down4", "m4", "a", "turn", "down"),
                Segment("down3", "m3", "turn", "lower", "down"),
            ),
            orders=(
                SpatialOrder("top_to_bottom", ("row.cc", "turn"), "below_cc"),
                SpatialOrder("top_to_bottom", ("turn", "row.rz"), "above_rz"),
            ),
        )
        drawn = apply_lowering(layout, graph, native.pins, objects_of(native))
        final = drawn.native or native
        placed = native.rows[0].envelope.y0 - native.rows[1].envelope.y1
        gap = final.rows[0].envelope.y0 - final.rows[1].envelope.y1
        self.assertEqual((placed, gap), (1200, 1385))
        plate = _plate(layout)
        others = [
            s.rect for s in layout.cell.shapes if s.layer == "m3" and s is not plate
        ]
        self.assertEqual(min(_apart(r, plate.rect) for r in others), 1200)

    def test_a_via_down_from_terminal_b_is_refused_on_the_plate(self) -> None:
        # The plate's space is for other nets, but its own net's metal that
        # the routing doesn't join to it keeps the layer's: a via at CC.b,
        # whose terminal is the m4 over the plate's cuts, joins the
        # terminal, not the plate below it, which no pin of the routing is
        # on, and its pad and cut lack a separation from them.
        layout, native, _ = prepared("capacitors", "over", "sky130A")
        graph = Graph(
            nodes=(Pin("b", "cc.CC.b"), Via("down", "m3", "m4", at="b")),
            segments=(),
        )
        with self.assertRaisesRegex(
            Unproven,
            r"down \(via3, out\) and native\.cc\.CC\.b \(via3, out\) lack a "
            "proven separation, as shapes of one net that the routing doesn't "
            "join on via3",
        ) as raised:
            apply_lowering(layout, graph, native.pins, objects_of(native))
        self.assertIn(
            ("down", "m3", "row.cc", "m3"),
            {
                (lack.first, lack.first_layer, lack.second, lack.second_layer)
                for lack in raised.exception.lacks
            },
        )

    def test_an_objects_own_space_is_on_a_metal_that_it_stands_for(self) -> None:
        layout, native, graph = prepared("capacitors", "over", "sky130A")
        for spaces, message in (
            (
                {"m5": 1200},
                "row.cc: a space of its own is on a layer that it stands for, "
                "in nonnegative nm.*not 1200 on m5",
            ),
            ({"capm": 1200}, "not 1200 on capm"),
            ({"m3": -1}, "not -1 on m3"),
        ):
            with self.subTest(spaces=spaces):
                objects = _spaceless(native)
                objects["row.cc"] = replace(objects["row.cc"], spaces=spaces)
                with self.assertRaisesRegex(LayoutError, message):
                    apply_lowering(layout, graph, native.pins, objects)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
