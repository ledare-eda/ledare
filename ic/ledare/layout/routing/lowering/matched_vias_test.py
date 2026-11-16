"""Tests the lowering's first vias above a matched device's metal, through
a layout: a matched via's filled cuts keep its one cut where their metal
would stand in a shield's gap. Which vias are held and how, the regions,
the metal that the filled cuts stand in, its joins and its spaces are held
by the crate `cuts`' tests (cuts_tests.rs, cuts_contact_tests.rs)."""

from __future__ import annotations

import unittest

from ic.ledare import units
from ic.ledare.layout import techniques
from ic.ledare.layout.cell import Pin as CellPin
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, row, shield, single_cuts, tap
from ic.ledare.layout.routing.graph import (
    Boundary,
    Graph,
    NativeAccess,
    Pin,
    Segment,
    Via,
)
from ic.ledare.layout.routing.lowered import apply_lowering, objects_of
from ic.ledare.layout.routing.orders import bottom_to_top
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import moderate_match
from ic.ledare.schematic.schematic import Netlist, ground, inout

GF180_PDK = pdks.load("gf180mcuD")


class ShieldsTest(unittest.TestCase):
    def test_matched_metal_keeps_out_of_a_shield_s_gap(self) -> None:
        # A matched pair's strap of a, landed on by v, whose m2 track rises
        # beneath vss's m3, which shields b's m3 column beside it, 0.30 um
        # off. v keeps one cut by its statement, so its cuts are filled
        # after the solve, along the strap: their m2, the figure each side,
        # stands 0.11 um past the track, into the gap between the shield
        # and b's column, which the shield's check refuses. v keeps its one
        # cut instead, and the check finds nothing, as before the routing.
        # An order keeps v above a's gate head, whose corner its pad would
        # otherwise stand 0.13 um from, which the proof lacks.
        core = GF180_PDK.device_class("core")
        pair = core.nmos(w=units.um(4), l=units.um(1))
        netlist = Netlist()
        netlist.add("M1", pair, d="a", g="a", s="vss", b="vss")
        netlist.add("M2", pair, d="b", g="b", s="vss", b="vss")
        netlist.add_intents(*moderate_match(("M1", "M2")))
        block = netlist.build("kept", [inout("a"), inout("b"), ground("vss")])
        layout = Layout(block, GF180_PDK)
        native = layout.place_rows(
            row("M1 M2", sd="up", name="pair"), tap("vss", name="vss"), gaps=[1000]
        )
        strap = native.pins["pair.a.sd.2"].rect
        # The track's centre, on the strap's.
        x = (strap.x0 + strap.x1) // 2
        # From above v's pad to past the strap's top.
        low, high = strap.y0 + 755, strap.y1 + 105
        shields = [
            Shape("m3", Rect(x - 1000, low, x + 150, high), "vss"),
            Shape("m3", Rect(x + 1030, low, x + 2020, high), "vss"),
        ]
        signal = Shape("m3", Rect(x + 450, low, x + 730, high), "b")
        for shape in (*shields, signal):
            layout.add(shape.layer, shape.rect, shape.net)
        statement = shield("b", by="vss")
        layout.state(statement, single_cuts("a", at="v", why="a test's"))
        landed = [CellPin("vss", s.layer, s.rect) for s in shields]

        def unshielded() -> list[str]:
            shapes = layout.snapshot().shapes
            return techniques.unshielded_columns(
                layout.tech, shapes, landed, [statement]
            )

        self.assertEqual(unshielded(), [])
        graph = Graph(
            (
                Pin("h", source="pair.a.sd.2"),
                Via("v", bottom="m1", top="m2"),
                Boundary("e", layer="m2", side="top"),
            ),
            (
                Segment("esc", "m1", "h", "v", "up"),
                Segment("s", "m2", "v", "e", "up"),
            ),
            (bottom_to_top(["native.pair.a.gate.0", "v"]),),
            accesses=(NativeAccess("acc", "h", "v", "up"),),
        )
        drawn = apply_lowering(layout, graph, native.pins, objects_of(native))
        self.assertEqual(unshielded(), [])
        cuts = [s for _, s in drawn.shapes if s.layer == "via1"]
        self.assertEqual(len(cuts), 1)


if __name__ == "__main__":
    unittest.main()
