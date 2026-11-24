"""The lowering of graphs on segment_cases' specimens: an author's graphs,
kept in textproto (testdata/*.txtpb), and segment_cases' own programs with
spacings: orders on some layers, exports, a reflection's free centre, the
cell's edges, and the spacings kept, checked and refused. What builds such
graphs, and what it refuses, is the procedural layouts' host's
(ledare/layout/procedural/fixtures/)."""

from __future__ import annotations

import re
import unittest
from collections import Counter
from dataclasses import replace
from pathlib import Path

from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError, single_cuts
from ledare.layout.routing import graph_texts, segment_cases
from ledare.layout.routing.graph import (
    Correspondence,
    Graph,
    Pin,
    Segment,
    Spacing,
)
from ledare.layout.routing.graph import Via as GraphVia
from ledare.layout.routing.lowered import apply_lowering
from ledare.layout.routing.lowering import Object, Unproven
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.transforms import transformed_side
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, inout


def _graph(name: str) -> Graph:
    """The graph of testdata/<name>.txtpb."""
    return graph_texts.read(Path(__file__).parent / "testdata" / f"{name}.txtpb")


def _m3_pins(layout: Layout) -> list[Rect]:
    """The rectangles of `layout`'s cell's pins on m3."""
    return [p.rect for p in layout.cell.pins if p.layer == "m3"]


class OrdersTest(unittest.TestCase):
    def test_an_authors_dogleg_draws_the_explicit_graphs_cell_on_both_pdks(
        self,
    ) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                f = segment_cases.prepare(pdk, "dogleg")
                apply_lowering(f.layout, _graph("dogleg"), f.pins, f.objects)
                self.assertEqual(
                    f.layout.finish().fingerprint(),
                    segment_cases.build(pdk, "dogleg").cell.fingerprint(),
                )

    def test_an_order_may_separate_only_some_layers(self) -> None:
        # The dogleg's spine is m1 and its obstacles have no layer, so an
        # order on m1 alone separates what the full order does.
        pdk = pdks.load("gf180mcuD")
        f = segment_cases.prepare(pdk, "dogleg")
        graph = _graph("dogleg_on_m1")
        self.assertEqual(graph.orders[0].layers, ("m1",))
        apply_lowering(f.layout, graph, f.pins, f.objects)
        self.assertEqual(
            f.layout.finish().fingerprint(),
            segment_cases.build(pdk, "dogleg").cell.fingerprint(),
        )
        # On a layer the spine doesn't have, the order would separate
        # nothing; it's refused rather than ignored.
        orders = tuple(replace(o, layers=("m3",)) for o in graph.orders)
        g = segment_cases.prepare(pdk, "dogleg")
        with self.assertRaisesRegex(LayoutError, "has no shape on m3"):
            apply_lowering(g.layout, replace(graph, orders=orders), g.pins, g.objects)

    def test_an_order_on_cuts_separates_the_cuts(self) -> None:
        # Two landings on one resistor head share their m1 and m2 pads;
        # the cuts alone must stay a space apart.
        f = segment_cases.prepare(pdks.load("gf180mcuD"), "bend")
        # The native head alone is shorter than a via1's landing pad.
        # Extend its m1 so both cuts can land within a physical pad.
        head = f.pins["R0.a"]
        pad = Shape("m1", head.rect.grown(1000), head.net)
        f.layout.cell.add(pad.layer, pad.rect, pad.net, cell_pb2.Shape.BLOCK)
        f.pins["R0.a"] = pad
        graph = _graph("cuts_order")
        self.assertEqual(graph.orders[0].layers, ("via1",))
        drawn = apply_lowering(f.layout, graph, f.pins, f.objects)
        cuts = {
            name: Rect.bounding(
                shape.rect
                for owner, shape in drawn.shapes
                if owner == name and shape.layer == "via1"
            )
            for name in ("left", "right")
        }
        self.assertGreaterEqual(
            cuts["right"].x0 - cuts["left"].x1, f.layout.tech.cut("via1").space_nm
        )


def _rowless(pdk: pdks.Pdk) -> tuple[Layout, dict[str, Shape], dict[str, Object]]:
    """On gf180mcuD, link's two heads, m1 drawn directly where
    `segment_cases`' transition had R0's and R1's a before its resistors
    were rows, those resistors' boxes as objects, and vss's m3 column from
    the specimen's bottom to its top, four of m3's column pitches left of
    R0, where the specimen's stood, on a layout of no devices and no rows:
    the transition's graph lowers on it as it did on the specimen, for a
    check that `finish` makes only of a layout without native rows."""
    ports = [inout("link", no_connect=True), inout("vss", no_connect=True)]
    block = Netlist().build("rowless", ports)
    layout = Layout(block, pdk)
    pins = {
        "R0.a": Shape("m1", Rect(655, 8145, 1465, 8375), "link"),
        "R1.a": Shape("m1", Rect(5135, 19345, 5945, 19575), "link"),
    }
    for pin in pins.values():
        layout.cell.add(pin.layer, pin.rect, pin.net, cell_pb2.Shape.BLOCK)
    tech = layout.tech
    x = -4 * layout.column_pitch("m3")
    half = -(-tech.width("m3") // (2 * tech.grid)) * tech.grid
    column = Rect(x - half, 0, x + half, 20040)
    layout.cell.add("m3", column, "vss", cell_pb2.Shape.BLOCK)
    objects = {
        "R0": Object(Rect(0, 0, 2120, 8840)),
        "R1": Object(Rect(4480, 11200, 6600, 20040)),
    }
    return layout, pins, objects


class SpacingsTest(unittest.TestCase):
    def test_the_lowering_keeps_a_spacing_or_says_what_it_lacks(self) -> None:
        # The transition's lifts reach m3, where vss's column stands left of
        # R0: far enough for 6 times m3's least spacing, which the order
        # against R0 proves, but not for 40. The column, drawn before the
        # routing, is no object's, so no order, stated or completed, can
        # keep the lifts from it, and the proof lacks them.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                graph = segment_cases.program("transition")
                for times in (2, 6):
                    f = segment_cases.prepare(pdk, "transition")
                    spaced = (Spacing("apart", ("link",), ("vss",), times),)
                    apply_lowering(
                        f.layout, replace(graph, spacings=spaced), f.pins, f.objects
                    )
                f = segment_cases.prepare(pdk, "transition")
                spaced = (Spacing("apart", ("link",), ("vss",), 40),)
                with self.assertRaisesRegex(
                    Unproven,
                    r"\(m\d, link\) and .+ \(m\d, vss\) lack a proven separation of "
                    r"\S+ um, by spacing apart; ",
                ):
                    apply_lowering(
                        f.layout, replace(graph, spacings=spaced), f.pins, f.objects
                    )

    def test_finish_checks_a_lowered_spacing_without_native_rows(self) -> None:
        # The lowering keeps it for finish, which checks the drawn cell of a
        # layout without native rows (`_rowless`, as the specimen's rows
        # would leave the check to the rows'): here vss's m3 drawn after it,
        # a spacing from link's lift.
        pdk = pdks.load("gf180mcuD")
        layout, pins, objects = _rowless(pdk)
        spaced = (Spacing("apart", ("link",), ("vss",), 2),)
        graph = replace(segment_cases.program("transition"), spacings=spaced)
        drawn = apply_lowering(layout, graph, pins, objects)
        lift = next(
            s.rect for o, s in drawn.shapes if o == "a_lift" and s.layer == "m3"
        )
        space = layout.tech.space("m3")
        near = Rect(lift.x1 + space, lift.y0, lift.x1 + 2 * space, lift.y1)
        layout.cell.add("m3", near, "vss")
        with self.assertRaisesRegex(
            LayoutError,
            re.escape('spacing("link", "vss", times=2): link\'s m3 at ')
            + r".* um and vss's at .* are 0\.28 um apart, less than 0\.56 um, 2 "
            "times m3's least spacing",
        ):
            layout.finish()

    def test_the_completion_keeps_routed_nets_apart_that_no_order_relates(
        self,
    ) -> None:
        # A second net, b0, lifted to m3 from R0's other terminal, which no
        # stated order relates to link's lift from R0's first: the rules'
        # space follows from the two terminals' windows, a larger spacing
        # doesn't. The solve keeps each lift's pads, whose room it chooses,
        # apart on a side of the other's that it chooses, by the spacing
        # too; at one cut's room, which no choice makes larger, the proof
        # can't keep them apart unordered, and the order completion relates
        # the two lifts, as every lowering completes the orders that its
        # graph leaves open: the drawing keeps the spacing.
        pdk = pdks.load("gf180mcuD")
        graph = segment_cases.program("transition")
        graph = replace(
            graph,
            nodes=(*graph.nodes, Pin("c", "R0.b"), GraphVia("c_lift", "m1", "m3")),
            segments=(
                *graph.segments,
                Segment("native_c", "m1", "c", "c_lift", "right"),
            ),
        )

        def lowered(
            times: int | None, single: bool = False
        ) -> tuple[int, set[tuple[str, tuple[str, ...], tuple[str, ...]]]]:
            stated = (single_cuts(("link", "b0"), why="one cut"),) if single else ()
            f = segment_cases.prepare(pdk, "transition", stated)
            pin = next(p for p in f.layout.cell.pins if p.net == "b0")
            pins = {**f.pins, "R0.b": Shape(pin.layer, pin.rect, pin.net)}
            spaced = (Spacing("apart", ("link",), ("b0",), times),) if times else ()
            drawn = apply_lowering(
                f.layout, replace(graph, spacings=spaced), pins, f.objects
            )
            nets = [(s.net, s.rect) for _, s in drawn.shapes if s.layer == "m2"]
            apart = min(
                max(q.x0 - p.x1, p.x0 - q.x1, q.y0 - p.y1, p.y0 - q.y1)
                for a, p in nets
                if a == "link"
                for b, q in nets
                if b == "b0"
            )
            return apart, {(o.direction, o.items, o.layers) for o in drawn.orders}

        lowered(None)
        space = segment_cases.prepare(pdk, "transition").layout.tech.space("m2")
        self.assertGreaterEqual(lowered(40)[0], 40 * space)
        apart, orders = lowered(40, single=True)
        self.assertGreaterEqual(apart, 40 * space)
        self.assertIn(("left_to_right", ("a_lift", "c_lift"), ("m2", "m3")), orders)

    def test_the_lowering_refuses_a_spacing_that_keeps_nothing_apart(self) -> None:
        pdk = pdks.load("gf180mcuD")
        for kind, spaced, message in (
            # The bend's link is m1 alone.
            (
                "bend",
                (Spacing("apart", ("link",), ("vss",), 2),),
                "spacing apart: link and vss have no shapes on one metal of m2, m3, "
                "m4, m5, so it keeps nothing apart",
            ),
            # A name twice, which the request's message can't carry: the
            # lowering's program refuses it as malformed, in its conversion's
            # words (lowering.md, "Lowering a request").
            (
                "transition",
                (
                    Spacing("apart", ("link",), ("vss",), 2),
                    Spacing("apart", ("link",), ("vss",), 3),
                ),
                "request.graph: graph.spacings: the name 'apart' repeats, where the "
                "lowering asks for unique names",
            ),
            (
                "transition",
                (Spacing("apart", ("link",), ("link",), 2),),
                "spacing apart: link is on both sides",
            ),
            # A misspelling, beside a net that would keep something apart.
            (
                "transition",
                (Spacing("apart", ("link", "lnik"), ("vss",), 2),),
                "spacing apart: lnik is no net of the graph, its pins or what is "
                "drawn before it",
            ),
        ):
            with self.subTest(message):
                f = segment_cases.prepare(pdk, kind)
                graph = replace(segment_cases.program(kind), spacings=spaced)
                with self.assertRaisesRegex(LayoutError, message):
                    apply_lowering(f.layout, graph, f.pins, f.objects)


class ExportsTest(unittest.TestCase):
    def test_exported_terminal_is_the_pin_and_needs_no_wire_of_its_own(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                f = segment_cases.prepare(pdk, "dogleg")
                graph = _graph("exported_terminal")
                drawn = apply_lowering(f.layout, graph, f.pins, f.objects)
                self.assertEqual(drawn.shapes, ())
                window = f.pins["R0.a"]
                pins = [
                    (p.layer, p.rect) for p in f.layout.cell.pins if p.net == "link"
                ]
                self.assertEqual(pins, [(window.layer, window.rect)])
                ((_, x, y),) = [point for point in drawn.points if point[0] == "a"]
                r = window.rect
                self.assertTrue(r.x0 <= x <= r.x1 and r.y0 <= y <= r.y1, (x, y))

    def test_unexported_terminal_without_a_wire_is_rejected(self) -> None:
        pdk = pdks.load("gf180mcuD")
        f = segment_cases.prepare(pdk, "dogleg")
        with self.assertRaisesRegex(LayoutError, "a: terminal has no incident"):
            apply_lowering(f.layout, _graph("unexported_terminal"), f.pins, f.objects)

    def test_exported_terminal_must_carry_the_port_net(self) -> None:
        pdk = pdks.load("gf180mcuD")
        f = segment_cases.prepare(pdk, "dogleg")
        with self.assertRaisesRegex(LayoutError, "a is on link"):
            apply_lowering(f.layout, _graph("wrong_port"), f.pins, f.objects)


class FreeCentreTest(unittest.TestCase):
    def test_a_reflection_may_free_an_axis_that_it_reflects(self) -> None:
        """`segment_cases.three_vias`'s mirrored pads, q's via the image of
        p's under mirror_x (testdata/mirrored_pads*.txtpb): about R0's a
        and R1's a, whose midpoint is off the pads', the pads' vias can't be
        each other's images; with x free, the lowering reflects them about a
        centre where they stand, x = 0, as about the pads themselves."""
        pdk = pdks.load("gf180mcuD")
        for case, free in (("mirrored_pads", ()), ("mirrored_pads_free_x", ("x",))):
            with self.subTest(case=case):
                prepared, _ = segment_cases.three_vias(pdk, mirrored=True)
                graph = _graph(case)
                (relation,) = graph.correspondences
                self.assertEqual(relation.free, free)
                drawn = apply_lowering(
                    prepared.layout, graph, prepared.pins, prepared.objects
                )
                x = {n: x for n, x, _ in drawn.points}
                self.assertEqual(x["vp"] + x["image.vp"], 0)
                self.assertLess(x["vp"], 0)
        prepared, _ = segment_cases.three_vias(pdk, mirrored=True)
        with self.assertRaisesRegex(ConstraintError, r"about a, b \(x\)"):
            apply_lowering(
                prepared.layout,
                _graph("mirrored_pads_about_ends"),
                prepared.pins,
                prepared.objects,
            )


class BoundaryTest(unittest.TestCase):
    def _one_added(self, before: list[Rect], after: list[Rect]) -> Rect:
        """The one m3 pin that the lowering added, of `after`, asserting
        that it kept each of `before`, the specimen's own, vss's column's
        among them, and added no other."""
        self.assertEqual(Counter(before) - Counter(after), Counter())
        added = list((Counter(after) - Counter(before)).elements())
        self.assertEqual(len(added), 1, added)
        return added[0]

    def test_a_boundary_ends_its_wire_at_the_cells_edge(self) -> None:
        """m3 from R0's a to the top and bottom edges
        (testdata/to_the_edges.txtpb). Without a reflection, and with one of
        the two ends about R0.a and R1.a: across their sides it moves
        neither, as they are at the edges of everything else; with the
        reflection, it also puts the via midway along them."""
        for name in ("gf180mcuD", "sky130A"):
            for reflected in (False, True):
                with self.subTest(pdk=name, reflected=reflected):
                    f = segment_cases.prepare(pdks.load(name), "bend")
                    # The ground column, which the specimen writes into the
                    # cell before its routing is lowered, included.
                    before = f.layout._extent()
                    pins_before = _m3_pins(f.layout)
                    graph = _graph("to_the_edges")
                    if reflected:
                        ends = Correspondence(
                            "ends", (("up", "down"),), ("a", "b"), "half_turn"
                        )
                        graph = replace(graph, correspondences=(ends,))
                    drawn = apply_lowering(f.layout, graph, f.pins, f.objects)
                    self.assertEqual(f.layout._extent(), before)
                    # One straight m3 run, over the cell's height; the pin
                    # is the wire up from the via.
                    column = max(
                        (s.rect for _, s in drawn.shapes if s.layer == "m3"),
                        key=lambda r: r.height,
                    )
                    self.assertEqual((column.y0, column.y1), (before.y0, before.y1))
                    pin = self._one_added(pins_before, _m3_pins(f.layout))
                    self.assertEqual(pin.y1, before.y1)
                    self.assertGreater(pin.y0, before.y0)
                    if reflected:
                        a, b = f.pins["R0.a"].rect, f.pins["R1.a"].rect
                        lift = {n: x for n, x, _ in drawn.points}["lift"]
                        self.assertEqual(4 * lift, a.x0 + a.x1 + b.x0 + b.x1)

    def test_a_wire_to_the_bottom_or_left_edge_may_bend_or_change_layer(
        self,
    ) -> None:
        """Without a reflection: the bends on the way down
        (testdata/edge_bends.txtpb), and the via where the m4 back to the
        left becomes the m5 out to the left edge (testdata/edge_via.txtpb),
        are held only by the wires on either side of them."""
        for name in ("gf180mcuD", "sky130A"):
            for case in ("bends", "via"):
                with self.subTest(pdk=name, case=case):
                    f = segment_cases.prepare(pdks.load(name), "bend")
                    before = f.layout._extent()
                    graph = _graph(f"edge_{case}")
                    apply_lowering(f.layout, graph, f.pins, f.objects)
                    box = f.layout._extent()
                    (pin,) = [p.rect for p in f.layout.cell.pins if p.net == "link"]
                    if case == "bends":
                        self.assertEqual((pin.y0, box.y0), (before.y0, before.y0))
                    else:
                        self.assertEqual((pin.x0, box.x0), (before.x0, before.x0))

    def test_a_boundary_reaches_past_the_rest_of_the_routing(self) -> None:
        """R1.a's m2 rises above R1, past every shape drawn before: the pin
        to the top edge reaches past it too (testdata/edge_past_routing.txtpb)."""
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                f = segment_cases.prepare(pdks.load(name), "bend")
                drawn_before = f.layout._extent()
                pins_before = _m3_pins(f.layout)
                graph = _graph("edge_past_routing")
                apply_lowering(f.layout, graph, f.pins, f.objects)
                box = f.layout._extent()
                self.assertGreater(box.y1, drawn_before.y1)
                pin = self._one_added(pins_before, _m3_pins(f.layout))
                self.assertEqual(pin.y1, box.y1)

    def test_a_boundarys_counterpart_is_a_boundary_on_the_mirrored_side(
        self,
    ) -> None:
        f = segment_cases.prepare(pdks.load("gf180mcuD"), "bend")
        graph = _graph("to_the_edges")
        for pair, kind in ((("up", "lift"), "half_turn"), (("up", "down"), "mirror_x")):
            with self.subTest(pair=pair, kind=kind):
                bad = Correspondence("bad", (pair,), ("a", "b"), kind)
                with self.assertRaisesRegex(
                    LayoutError,
                    f"bad: {pair[0]} and {pair[1]}: a boundary's counterpart under "
                    f"{kind} is a boundary on the side it mirrors to",
                ):
                    apply_lowering(
                        f.layout,
                        replace(graph, correspondences=(bad,)),
                        f.pins,
                        f.objects,
                    )

    def test_a_reflection_turns_the_sides_that_it_reflects(self) -> None:
        self.assertEqual(transformed_side("left", "mirror_x"), "right")
        self.assertEqual(transformed_side("left", "mirror_y"), "left")
        self.assertEqual(transformed_side("top", "mirror_y"), "bottom")
        self.assertEqual(transformed_side("top", "half_turn"), "bottom")

    def test_a_boundary_ends_one_wire_that_runs_to_its_side(self) -> None:
        f = segment_cases.prepare(pdks.load("gf180mcuD"), "bend")
        for case in ("edge_run_away", "edge_two_segments"):
            with (
                self.subTest(case=case),
                self.assertRaisesRegex(
                    LayoutError,
                    "up: a boundary ends one segment, which runs up to it, at the "
                    "cell's top edge",
                ),
            ):
                apply_lowering(f.layout, _graph(case), f.pins, f.objects)


if __name__ == "__main__":
    unittest.main()
