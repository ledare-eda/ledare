"""Routes keep edges on the descriptor's layers out from under MIM plates.

`finish`'s and the lowering's checks are held on a capacitor placed as a row
of its own, its declaration given as data (`_placed`, the drawing step's
`Layout.place_declarations`), each case's shapes at offsets from the placed
top plate's lower left corner, as they stood from the origin where
`Layout`'s own `capacitor`, since deleted, drew it, and each plate checked
whatever the turn that the row gives it."""

from __future__ import annotations

import unittest
from pathlib import Path
from unittest import mock

from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.routing import graph_texts
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.lowered import apply_lowering
from ledare.layout.routing.lowering import Object, Unproven
from ledare.layout.spacing import plate_problems
from ledare.layout.stick.cases import case_drawing
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, inout


def _graph(name: str) -> Graph:
    """The graph of testdata/<name>.txtpb: an m1 segment from a to b, right."""
    return graph_texts.read(Path(__file__).parent / "testdata" / f"{name}.txtpb")


def _block(process: pdks.Pdk, multiplier: int = 1) -> Netlist:
    """A 10 um MIM capacitor C from top to bottom, `multiplier` of it, and
    a resistor R from wire to bottom, which no case draws."""
    netlist = Netlist()
    netlist.add(
        "C",
        process.capacitor_class("mim").capacitor(
            w=10000, l=10000, multiplier=multiplier
        ),
        a="top",
        b="bottom",
    )
    netlist.add(
        "R",
        process.resistor_class("poly_high").resistor(l=1000),
        a="wire",
        b="bottom",
        body="bottom",
    )
    return netlist


def _placed(
    pdk: str = "sky130A", multiplier: int = 1, turned: int = 0
) -> tuple[Layout, int, int]:
    """The capacitor, `multiplier` of it, placed as a row of its own, its
    bottom plate reaching past its top plates on the right, turned
    `turned`, its terminals pinned; and its first top plate's lower left
    corner, from which each case's shapes stand as they stood from the
    origin where `Layout`'s own `capacitor`, since deleted, drew it."""
    process = pdks.load(pdk)
    block = _block(process, multiplier).build(
        "capacitor_edges", [inout(n) for n in ("top", "bottom", "wire")]
    )
    layout = Layout(block, process)
    row = case_drawing.capacitors("cap", "C", contacts="right")
    if turned:
        row.capacitors.turned.add(instance="C", degrees=turned)
    native = layout.place_declarations(case_drawing.declarations(row))
    for name, pin in native.pins.items():
        if name.startswith("cap.C."):
            layout.cell.pin(pin.net, pin.layer, pin.rect)
    plate = next(
        s.rect
        for s in layout._drawn_shapes()
        if s.layer == next(c.plate for c in layout.tech.rules.capacitors)
    )
    return layout, plate.x0, plate.y0


def _with_child() -> Layout:
    """A capacitor, placed as a row of its own, beside a child's m1 pin,
    abutting the top plate's left edge from its lower left corner up."""
    pdk = pdks.load("sky130A")
    child_nets = Netlist()
    child_nets.add(
        "R",
        pdk.resistor_class("poly_high").resistor(l=1000),
        a="wire",
        b="bottom",
        body="bottom",
    )
    child = child_nets.build("edge_pin", [inout("wire"), inout("bottom")])
    nets = Netlist()
    nets.add(
        "C",
        pdk.capacitor_class("mim").capacitor(w=10000, l=10000),
        a="top",
        b="bottom",
    )
    nets.add("X", child, wire="wire", bottom="bottom")
    ports = ("top", "bottom", "wire")
    layout = Layout(nets.build("edge_parent", [inout(n) for n in ports]), pdk)
    layout.place_declarations(
        case_drawing.declarations(case_drawing.capacitors("cap", "C", contacts="right"))
    )
    plate = next(s.rect for s in layout._drawn_shapes() if s.layer == "capm")
    cell = Cell(child.name)
    pin = Rect(-140, 0, 0, 12000)
    cell.add("m1", pin, "wire")
    cell.pin("wire", "m1", pin)
    cell.freeze()
    layout.cell.place("X", cell).move(plate.x0, plate.y0)
    return layout


class CapacitorEdgesTest(unittest.TestCase):
    def test_finish_catches_explicit_crossings_on_every_listed_layer(self) -> None:
        for layer in ("nwell", "diff", "tap", "poly", "li", "m1", "m2"):
            for rect in (Rect(-1000, 4000, 11000, 5000), Rect(4000, 4000, 5000, 5000)):
                with self.subTest(layer=layer, rect=rect):
                    layout, x, y = _placed()
                    layout.cell.add(
                        layer, rect.moved(x, y), "top", cell_pb2.Shape.BLOCK
                    )
                    with self.assertRaisesRegex(
                        LayoutError, f"{layer} .*edge under a MIM top plate"
                    ):
                        layout.finish()

    def test_outside_abutting_and_enclosing_are_allowed_but_inside_is_not(self) -> None:
        layout, x, y = _placed()
        plate = next(s.rect for s in layout._drawn_shapes() if s.layer == "capm")
        space = layout.tech.space("m1")
        inside = Shape("m1", Rect(0, 1000, 1000, 2000).moved(x, y), "top")
        outside = Shape("m1", Rect(-1000, 1000, 0, 2000).moved(x, y), "top")
        near = Shape("m1", outside.rect.moved(-layout.tech.grid, 0), "top")
        enclosing = Shape("m1", plate.grown(space), "top")
        equal = Shape("m1", plate, "top")
        shapes = [Shape("capm", plate, "top"), outside, near, enclosing, equal]
        self.assertEqual(plate_problems(layout.tech, shapes), [])
        self.assertTrue(plate_problems(layout.tech, [shapes[0], inside]))

    def test_lowering_accepts_disjoint_and_refuses_inside_and_crossing(self) -> None:
        for net in ("wire", "top", "bottom"):
            for y in (-1000, -70, 5000, 0):
                with self.subTest(net=net, y=y):
                    layout, x0, y0 = _placed()
                    xs = (2000, 8000) if y == 5000 else (-3000, 14000)
                    pins = {
                        name: Shape("m1", Rect.centered(x0 + x, y0 + y, 140, 140), net)
                        for name, x in zip(("a", "b"), xs, strict=True)
                    }
                    for shape in pins.values():
                        layout.cell.add(
                            shape.layer, shape.rect, shape.net, cell_pb2.Shape.BLOCK
                        )
                    graph = _graph("plate_across")
                    if y >= 0:
                        before = list(layout.cell.shapes)
                        with self.assertRaisesRegex(Unproven, "MIM top plate"):
                            apply_lowering(layout, graph, pins)
                        self.assertEqual(layout.cell.shapes, before)
                    else:
                        apply_lowering(layout, graph, pins)
                        self.assertEqual(
                            plate_problems(layout.tech, layout._drawn_shapes()), []
                        )

    def test_an_order_can_abut_a_projected_bound_without_a_margin(self) -> None:
        layout, x0, y0 = _placed()
        pins = {
            name: Shape("m1", Rect.centered(x0 + x, y0 - 70, 140, 140), "wire")
            for name, x in (("a", -3000), ("b", 14000))
        }
        for shape in pins.values():
            layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.BLOCK)
        # Ordered below the plate's bound on m1.
        plate = Rect(0, 0, 10000, 10000).moved(x0, y0)
        apply_lowering(
            layout,
            _graph("plate_abutting"),
            pins,
            {"plate": Object(plate, ("m1",), {"m1": 0})},
        )
        self.assertEqual(plate_problems(layout.tech, layout._drawn_shapes()), [])

    def test_lowering_proves_enclosure_of_the_whole_plate(self) -> None:
        layout, x0, y0 = _placed()
        cover = Rect(-10000, -5000, 20000, 15000).moved(x0, y0)
        layout.cell.add("m1", cover, "wire", cell_pb2.Shape.BLOCK)
        pins = {
            name: Shape("m1", Rect.centered(x0 + x, y0 + 5000, 12000, 12000), "wire")
            for name, x in (("a", 0), ("b", 10000))
        }
        # 12 um wide.
        apply_lowering(layout, _graph("plate_enclosing"), pins)
        self.assertEqual(plate_problems(layout.tech, layout._drawn_shapes()), [])

    def test_finish_checks_placed_child_shapes_under_a_parent_plate(self) -> None:
        layout = _with_child()
        layout.cell.instances[0].move(5000, 0)
        with self.assertRaisesRegex(LayoutError, "m1 .*edge under a MIM top plate"):
            layout.finish()

    def test_each_plate_of_a_turned_capacitor_is_checked(self) -> None:
        """Each top plate of a capacitor of two, its row turning it 0, 90,
        180 or 270, is a plate that an edge under it breaks: a wire within
        each, and none where one covers both."""
        for turned in (0, 90, 180, 270):
            with self.subTest(turned=turned):
                layout, _, _ = _placed(multiplier=2, turned=turned)
                shapes = layout._drawn_shapes()
                plates = [s for s in shapes if s.layer == "capm"]
                self.assertEqual(len(plates), 2)
                wires = [Shape("m1", s.rect.grown(-1000), "top") for s in plates]
                self.assertEqual(len(plate_problems(layout.tech, [*shapes, *wires])), 2)
                cover = Shape("m1", Rect.bounding(s.rect for s in plates), "top")
                self.assertEqual(plate_problems(layout.tech, [*shapes, cover]), [])

    def test_finish_skips_projection_work_without_restricted_layers(self) -> None:
        # The lowering's projection work, its proof's, is the crate
        # `proofs`', in the lowering's program.
        layout, _, _ = _placed("gf180mcuD")
        with mock.patch(
            "ledare.layout.layout._plate_problems",
            side_effect=AssertionError("unused"),
        ):
            with self.assertRaises(LayoutError):
                layout.finish()  # The fixture's resistor is not drawn.


if __name__ == "__main__":
    unittest.main()
