"""Routes keep edges on the descriptor's layers out from under MIM plates."""

from __future__ import annotations

import unittest
from unittest import mock

from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing import Design, Unproven
from ic.ledare.layout.routing.lowered import apply_lowering
from ic.ledare.layout.routing.lowering import Object
from ic.ledare.layout.spacing import obstacles_of, plate_obstacles, plate_problems
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Netlist, inout


def _layout(pdk: str = "sky130A", multiplier: int = 1) -> Layout:
    process = pdks.load(pdk)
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
    block = netlist.build(
        "capacitor_edges", [inout(n) for n in ("top", "bottom", "wire")]
    )
    layout = Layout(block, process)
    capacitor = layout.capacitor("C")
    for terminal in ("a", "b"):
        shape = capacitor.terminal("C", terminal)
        layout.pin(shape.net, shape.layer, shape.rect)
    return layout


def _with_child(*, shorted: bool = False) -> Layout:
    """A capacitor beside a child's m1 pin, abutting the plate's left edge.
    With shorted terminals, only capm.10 holds the connection off the plate;
    its upper metals may join the capacitor's own metal."""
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
        a="wire" if shorted else "top",
        b="wire" if shorted else "bottom",
    )
    nets.add("X", child, wire="wire", bottom="wire" if shorted else "bottom")
    ports = ("wire",) if shorted else ("top", "bottom", "wire")
    layout = Layout(nets.build("edge_parent", [inout(n) for n in ports]), pdk)
    layout.capacitor("C")
    cell = Cell(child.name)
    pin = Rect(-140, 0, 0, 12000)
    cell.add("m1", pin, "wire")
    cell.pin("wire", "m1", pin)
    cell.freeze()
    layout.cell.place("X", cell)
    return layout


class CapacitorEdgesTest(unittest.TestCase):
    def test_direct_route_passes_below_plate_whatever_its_net(self) -> None:
        for layer in ("li", "m1", "m2"):
            for net in ("wire", "top", "bottom"):
                with self.subTest(layer=layer, net=net):
                    layout = _layout()
                    start = Shape(layer, Rect(-3500, -140, -2500, 140), net)
                    layout.add(layer, start.rect, net)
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
        layout.add(start.layer, start.rect, start.net)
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
                    layout = _layout()
                    layout.add(layer, rect, "top")
                    with self.assertRaisesRegex(
                        LayoutError, f"{layer} .*edge under a MIM top plate"
                    ):
                        layout.finish()

    def test_outside_abutting_and_enclosing_are_allowed_but_inside_is_not(self) -> None:
        layout = _layout()
        plate = next(s.rect for s in layout._drawn_shapes() if s.layer == "capm")
        space = layout.tech.space("m1")
        inside = Shape("m1", Rect(0, 1000, 1000, 2000), "top")
        outside = Shape("m1", Rect(-1000, 1000, 0, 2000), "top")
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
                    layout = _layout()
                    xs = (2000, 8000) if y == 5000 else (-3000, 14000)
                    pins = {
                        name: Shape("m1", Rect.centered(x, y, 140, 140), net)
                        for name, x in zip(("a", "b"), xs, strict=True)
                    }
                    for shape in pins.values():
                        layout.add(shape.layer, shape.rect, shape.net)
                    d = Design("edge")
                    a, b = d.pin("a", source="a"), d.pin("b", source="b")
                    d.wire("across", a, b, layer="m1", direction="right")
                    graph = d.finish().graph()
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
        layout = _layout()
        pins = {
            name: Shape("m1", Rect.centered(x, -70, 140, 140), "wire")
            for name, x in (("a", -3000), ("b", 14000))
        }
        for shape in pins.values():
            layout.add(shape.layer, shape.rect, shape.net)
        d = Design("abutting")
        a, b = d.pin("a", source="a"), d.pin("b", source="b")
        wire = d.wire("across", a, b, layer="m1", direction="right")
        d.order("below", "bottom_to_top", [wire, d.obstacle("plate")], layers=["m1"])
        apply_lowering(
            layout,
            d.finish().graph(),
            pins,
            {"plate": Object(Rect(0, 0, 10000, 10000), ("m1",), {"m1": 0})},
        )
        self.assertEqual(plate_problems(layout.tech, layout._drawn_shapes()), [])

    def test_lowering_proves_enclosure_of_the_whole_plate(self) -> None:
        layout = _layout()
        layout.add("m1", Rect(-10000, -5000, 20000, 15000), "wire")
        pins = {
            name: Shape("m1", Rect.centered(x, 5000, 12000, 12000), "wire")
            for name, x in (("a", 0), ("b", 10000))
        }
        d = Design("enclosing")
        a, b = d.pin("a", source="a"), d.pin("b", source="b")
        d.wire("across", a, b, layer="m1", direction="right", width=12000)
        apply_lowering(layout, d.finish().graph(), pins)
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
                layout.add(start.layer, start.rect, start.net)
                layout.add(layer, rect, "bottom")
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

    def test_connect_keeps_its_vias_out_from_under_the_plate(self) -> None:
        layout = _with_child(shorted=True)
        y = layout.connect("wire").y
        self.assertGreater(y, 10000)
        self.assertEqual(plate_problems(layout.tech, layout._drawn_shapes()), [])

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

    def test_finish_and_lowering_skip_projection_work_without_restricted_layers(
        self,
    ) -> None:
        layout = _layout("gf180mcuD")
        with mock.patch(
            "ic.ledare.layout.layout._plate_problems",
            side_effect=AssertionError("unused"),
        ):
            with self.assertRaises(LayoutError):
                layout.finish()  # The fixture's resistor is not drawn.
        layout = _layout("gf180mcuD")
        pins = {
            n: Shape("m1", Rect.centered(x, -3000, 230, 230), "wire")
            for n, x in (("a", -3000), ("b", 14000))
        }
        for shape in pins.values():
            layout.add(shape.layer, shape.rect, shape.net)
        d = Design("without_projection")
        a, b = d.pin("a", source="a"), d.pin("b", source="b")
        d.wire("across", a, b, layer="m1", direction="right")
        with mock.patch(
            "ic.ledare.layout.routing.lowering.proofs.plate_obstacles",
            side_effect=AssertionError("unused"),
        ):
            apply_lowering(layout, d.finish().graph(), pins)


if __name__ == "__main__":
    unittest.main()
