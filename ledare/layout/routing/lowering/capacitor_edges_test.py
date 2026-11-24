"""Routes keep edges on the descriptor's layers out from under MIM plates.

`finish`'s and the lowering's checks are held on a capacitor placed as a row
of its own, its declaration given as data (`_placed`, the drawing step's
`Layout.place_declarations`), each case's shapes at offsets from the placed
top plate's lower left corner, as they stood from the origin where the
capacitor was drawn by `Layout.capacitor`. The tests of `Layout.route`'s
and `Devices.orient`'s own handling of the plates draw the capacitor so
still (`_layout`), and go with that API."""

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
from ledare.layout.spacing import obstacles_of, plate_obstacles, plate_problems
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


def _layout(pdk: str = "sky130A", multiplier: int = 1) -> Layout:
    """The capacitor drawn by `Layout.capacitor` at the origin, its
    terminals pinned: for the tests of that API's own routes and turns."""
    process = pdks.load(pdk)
    block = _block(process, multiplier).build(
        "capacitor_edges", [inout(n) for n in ("top", "bottom", "wire")]
    )
    layout = Layout(block, process)
    capacitor = layout.capacitor("C")
    for terminal in ("a", "b"):
        shape = capacitor.terminal("C", terminal)
        layout.cell.pin(shape.net, shape.layer, shape.rect)
    return layout


def _placed(pdk: str = "sky130A") -> tuple[Layout, int, int]:
    """The capacitor placed as a row of its own, its bottom plate reaching
    past its top plate on the right, as `Layout.capacitor` draws it, its
    terminals pinned; and its top plate's lower left corner, from which each
    case's shapes stand as they stood from the origin."""
    process = pdks.load(pdk)
    block = _block(process).build(
        "capacitor_edges", [inout(n) for n in ("top", "bottom", "wire")]
    )
    layout = Layout(block, process)
    native = layout.place_declarations(
        case_drawing.declarations(case_drawing.capacitors("cap", "C", contacts="right"))
    )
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
    def test_direct_route_passes_below_plate_whatever_its_net(self) -> None:
        for layer in ("li", "m1", "m2"):
            for net in ("wire", "top", "bottom"):
                with self.subTest(layer=layer, net=net):
                    layout = _layout()
                    start = Shape(layer, Rect(-3500, -140, -2500, 140), net)
                    layout.cell.add(layer, start.rect, net, cell_pb2.Shape.BLOCK)
                    layout.route(net, start, 14000, cuts=2, along="y")
                    shapes = layout._drawn_shapes()
                    self.assertEqual(plate_problems(layout.tech, shapes), [])
                    horizontal = [
                        s
                        for s in layout.cell.shapes
                        if s.layer == layer and s.rect.x0 < 0 and s.rect.x1 > 10000
                    ]
                    self.assertTrue(horizontal)
                    self.assertLessEqual(max(s.rect.y1 for s in horizontal), 0)

    def test_route_that_cannot_leave_plate_fails_without_drawing(self) -> None:
        layout = _layout()
        start = Shape("m1", Rect(4500, 4500, 5500, 5500), "wire")
        before = list(layout.cell.shapes)
        with self.assertRaisesRegex(LayoutError, "no route of wire.*MIM top plate"):
            layout.route("wire", start, 14000)
        self.assertEqual(layout.cell.shapes, before)

    def test_route_already_on_its_column_draws_nothing_at_the_plate_edge(self) -> None:
        layout = _layout()
        start = Shape("m1", Rect(-1000, 1000, 0, 2000), "top")
        layout.cell.add(start.layer, start.rect, start.net, cell_pb2.Shape.BLOCK)
        before = list(layout.cell.shapes)
        with mock.patch.object(
            layout, "_drawn_shapes", side_effect=AssertionError("no-op drew")
        ):
            layout.route("top", start, -500, "m1")
        self.assertEqual(layout.cell.shapes, before)

    def test_route_moves_its_vias_past_both_plates(self) -> None:
        layout = _layout()
        start = layout._devices[0].terminal("C", "a")
        layout.route("top", start, 0, "m1", cuts=2, along="y")
        shapes = layout._drawn_shapes()
        self.assertEqual(plate_problems(layout.tech, shapes), [])
        plate = next(
            o
            for o in obstacles_of(layout.tech, shapes)
            if o.shape.layer == "m3" and o.space == 1200
        )
        pads = [s for s in layout.cell.shapes if s.layer == "m3"]
        self.assertTrue(pads)
        self.assertTrue(all(plate.clears(s.rect) for s in pads))

    def test_without_descriptor_rule_route_stays_straight(self) -> None:
        layout = _layout("gf180mcuD")
        start = Shape("m1", Rect(-3500, -140, -2500, 140), "wire")
        with mock.patch.object(
            layout, "_drawn_shapes", side_effect=AssertionError("unused")
        ):
            layout.route("wire", start, 14000)
        self.assertEqual(plate_obstacles(layout.tech, layout._drawn_shapes()), [])
        wires = [s for s in layout.cell.shapes if s.layer == "m1"]
        self.assertEqual(len(wires), 2)  # Straight wire and the via's pad.
        self.assertEqual(wires[0].rect.cy, 0)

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

    def test_route_can_join_its_own_bottom_plate(self) -> None:
        layout = _layout()
        layout = Layout(layout.schematic, layout.pdk)
        unit = layout.capacitor_unit("C")
        start = unit.terminal("C", "b")
        layout.route("bottom", start, start.rect.x1 + 2000, "m3")
        self.assertTrue(layout.cell.shapes)
        self.assertEqual(plate_problems(layout.tech, layout._drawn_shapes()), [])

    def test_dogleg_keeps_other_nets_layer_spacing(self) -> None:
        for layer, rect in (
            ("m1", Rect(-1000, -300, 11000, -140)),
            ("m2", Rect(13500, -1000, 14500, 2000)),
        ):
            with self.subTest(layer=layer):
                layout = _layout()
                start = Shape("m1", Rect(-3500, -140, -2500, 140), "wire")
                layout.cell.add(
                    start.layer, start.rect, start.net, cell_pb2.Shape.BLOCK
                )
                layout.cell.add(layer, rect, "bottom", cell_pb2.Shape.BLOCK)
                layout.route("wire", start, 14000)
                routed = [
                    s
                    for s in layout.cell.shapes
                    if s.net == "wire" and s.layer == layer
                ]
                self.assertTrue(routed)
                self.assertTrue(
                    all(
                        s.rect.distance(rect) >= layout.tech.space(layer)
                        for s in routed
                    )
                )

    def test_finish_checks_placed_child_shapes_under_a_parent_plate(self) -> None:
        layout = _with_child()
        layout.cell.instances[0].move(5000, 0)
        with self.assertRaisesRegex(LayoutError, "m1 .*edge under a MIM top plate"):
            layout.finish()

    def test_each_plate_of_a_turned_capacitor_is_checked(self) -> None:
        for rotation in (0, 90, 180, 270):
            with self.subTest(rotation=rotation):
                layout = _layout(multiplier=2)
                layout._devices[0].orient(rotation).move(3000, 4000)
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
