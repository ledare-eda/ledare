"""The order completion on what no object holds: an order names objects, so
the completion relates none with a shape drawn before the routing that no
object holds, and the proof lacks it; and a segment or an object named as
those shapes' owner is refused; and an object holds only the shapes of
the layers it stands for, none where it stands for no layer. The completion's rule, its terms and the
joins that it reads are held by the crate `open_orders`' tests, and the rule
reversed by requests_test's `PathsTest`."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.routing import segment_cases
from ledare.layout.routing.graph import (
    Graph,
    Pin,
    Segment,
)
from ledare.layout.routing.lowered import apply_lowering
from ledare.layout.routing.lowering import Object, Unproven
from ledare.layout.routing.lowering.failures import Unseparated
from ledare.layout.routing.lowering.results import Lack
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, ground, inout


class UnheldTest(unittest.TestCase):
    def test_no_order_keeps_apart_a_shape_that_no_object_holds(self) -> None:
        # w rises on m1 from pin a to pin c, a grid step under m1's space
        # beside a piece of another net's m1, drawn before the routing,
        # which no object holds. An order names objects, so the completion
        # relates none with that piece (offered one, the lowering couldn't
        # read its differences: KeyError: 'existing geometry'), and the
        # proof, which nothing else lets keep the two apart, lacks them.
        pdk = pdks.load("gf180mcuD")
        nets = Netlist()
        resistor = pdk.resistor_class("poly_high").resistor(l=units.um(6))
        nets.add("R0", resistor, a="n", b="m", body="vss")
        block = nets.build("unheld", [inout("n"), inout("m"), ground("vss")])
        layout = Layout(block, pdk)
        tech = layout.tech
        width, near = tech.width("m1"), tech.width("m1") + tech.space("m1") - tech.grid
        layout.cell.add(
            "m1", Rect(near, 0, near + 1000, 3000), "m", cell_pb2.Shape.BLOCK
        )
        graph = Graph(
            (Pin("a", "a"), Pin("c", "c")), (Segment("w", "m1", "a", "c", "up"),)
        )
        pins = {
            "a": Shape("m1", Rect(0, 0, width, width), "n"),
            "c": Shape("m1", Rect(0, 3000 - width, width, 3000), "n"),
        }
        with self.assertRaises(Unproven) as raised:
            apply_lowering(layout, graph, pins, {})
        self.assertEqual(
            raised.exception.lacks, (Lack("w", "m1", "existing geometry", "m1"),)
        )
        # No named object holds m's piece, so no completed order can prove
        # w apart from it at the layout's drawn space for two nets' m1.
        self.assertEqual(
            raised.exception.lacking,
            Unseparated(
                "w",
                "m1",
                "n",
                "existing geometry",
                "m1",
                "m",
                by="spacing",
                gap=tech.drawn_space("m1"),
                statement="Ledare's relaxed space, which least_spaces(...) "
                "would let stand at the least",
            ),
        )

    def test_an_item_or_an_object_named_as_the_unheld_shapes_is_refused(
        self,
    ) -> None:
        # The owners of shapes and lacks are names, one namespace with
        # "existing geometry", the owner of the shapes that no object holds:
        # the dogleg without its order completes the spine left of R1, but
        # named so, the spine would be taken for such shapes, which no order
        # can name. The lowering refuses it, as an object keyed so.
        unheld = "existing geometry"
        pdk = pdks.load("gf180mcuD")
        graph = replace(segment_cases.program("dogleg"), orders=())
        renamed = replace(
            graph,
            segments=tuple(
                replace(s, name=unheld) if s.name == "link.spine" else s
                for s in graph.segments
            ),
        )
        f = segment_cases.prepare(pdk, "dogleg")
        with self.assertRaisesRegex(
            LayoutError, f"^segment '{unheld}': the name is the lowering's own"
        ):
            apply_lowering(f.layout, renamed, f.pins, f.objects)
        f = segment_cases.prepare(pdk, "dogleg")
        objects = {**f.objects, unheld: f.objects["R1"]}
        with self.assertRaisesRegex(
            LayoutError, f"^object '{unheld}': the name is the lowering's own"
        ):
            apply_lowering(f.layout, graph, f.pins, objects)


class HolderLayersTest(unittest.TestCase):
    def test_an_object_of_no_layer_holds_none_of_the_shapes_in_it(self) -> None:
        # The dogleg without its order completes its spine left of R1, the
        # holder of R1's shapes. An object at R1's box that stands for no
        # layer, a row of cells' bound where every cell leaves every layer
        # open, comes first by its name among the two, but holds none of
        # them: it faces nothing, so an order against it would keep the
        # spine from none of them, and the proof would lack them still. The
        # spine is completed left of R1, where the lowering draws it so
        # without the object.
        pdk = pdks.load("gf180mcuD")
        graph = replace(segment_cases.program("dogleg"), orders=())
        f = segment_cases.prepare(pdk, "dogleg")
        alone = apply_lowering(f.layout, graph, f.pins, f.objects)
        f = segment_cases.prepare(pdk, "dogleg")
        objects = {"A.open": Object(f.objects["R1"].rect, no_layers=True), **f.objects}
        drawn = apply_lowering(f.layout, graph, f.pins, objects)
        self.assertEqual(drawn.routed.shapes, alone.routed.shapes)

    def test_an_object_holds_none_of_the_shapes_of_other_layers(self) -> None:
        # So too an object at R1's box of m4 alone, a cell's m4 plate where
        # R1's shapes and the dogleg's lie on the layers below: it comes
        # first by its name, but faces none of them, so an order against it
        # would keep the spine from none of them. R1 holds them, and the
        # spine is completed left of R1 as without the object.
        pdk = pdks.load("gf180mcuD")
        graph = replace(segment_cases.program("dogleg"), orders=())
        f = segment_cases.prepare(pdk, "dogleg")
        self.assertNotIn("m4", {s.layer for s in f.layout.cell.shapes})
        alone = apply_lowering(f.layout, graph, f.pins, f.objects)
        f = segment_cases.prepare(pdk, "dogleg")
        objects = {"A.m4": Object(f.objects["R1"].rect, layers=("m4",)), **f.objects}
        drawn = apply_lowering(f.layout, graph, f.pins, objects)
        self.assertEqual(drawn.routed.shapes, alone.routed.shapes)


if __name__ == "__main__":
    unittest.main()
