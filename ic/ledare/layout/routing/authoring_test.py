"""Authoring, retained structure, replay and geometry of named references."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from dataclasses import replace
from typing import Any, assert_type, cast

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing import lower, segment_cases
from ic.ledare.layout.routing.authoring import (
    Boundary,
    Design,
    Junction,
    Layer,
    Leg,
    Path,
    Point,
    Routing,
    Terminal,
    Via,
    Wire,
)
from ic.ledare.layout.routing.graph import Correspondence
from ic.ledare.layout.routing.transforms import transformed_side
from ic.ledare.pdk import pdk as pdks


class NamedTest(unittest.TestCase):
    def test_authored_dogleg_matches_the_explicit_graph_on_both_pdks(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                f = segment_cases.prepare(pdk, "dogleg")
                d = Design("link")
                a = d.pin("a", source="R0.a")
                b = d.pin("b", source="R1.a")
                left = d.obstacle("R0")
                right = d.obstacle("R1")
                spine = Leg("spine", "up")
                route = d.path(
                    "link",
                    a,
                    b,
                    layer="m1",
                    legs=[Leg("leave", "right"), spine, Leg("enter", "right")],
                )
                d.order("channel", "left_to_right", [left, route.segment(spine), right])
                d.export("link_port", "link", route.segments[0])
                source = d.finish()
                namespace: dict[str, object] = {}
                exec(source.python(), namespace)
                replay = cast(Callable[[], Routing], namespace["build"])()
                self.assertEqual(source.graph(), replay.graph())
                lower(f.layout, replay.graph(), f.pins, f.objects)
                self.assertEqual(
                    f.layout.finish().fingerprint(),
                    segment_cases.build(pdk, "dogleg").cell.fingerprint(),
                )

    def test_an_order_may_separate_only_some_layers(self) -> None:
        # The dogleg's spine is m1 and its obstacles have no layer, so an
        # order on m1 alone separates what the full order does.
        pdk = pdks.load("gf180mcuD")
        f = segment_cases.prepare(pdk, "dogleg")
        d = Design("link")
        a = d.pin("a", source="R0.a")
        b = d.pin("b", source="R1.a")
        left = d.obstacle("R0")
        right = d.obstacle("R1")
        spine = Leg("spine", "up")
        route = d.path(
            "link",
            a,
            b,
            layer="m1",
            legs=[Leg("leave", "right"), spine, Leg("enter", "right")],
        )
        d.order(
            "channel",
            "left_to_right",
            [left, route.segment(spine), right],
            layers=["m1"],
        )
        d.export("link_port", "link", route.segments[0])
        source = d.finish()
        namespace: dict[str, object] = {}
        exec(source.python(), namespace)
        replay = cast(Callable[[], Routing], namespace["build"])()
        self.assertEqual(source.graph(), replay.graph())
        self.assertEqual(replay.graph().orders[0].layers, ("m1",))
        lower(f.layout, replay.graph(), f.pins, f.objects)
        self.assertEqual(
            f.layout.finish().fingerprint(),
            segment_cases.build(pdk, "dogleg").cell.fingerprint(),
        )
        # On a layer the spine doesn't have, the order would separate
        # nothing; it's refused rather than ignored.
        orders = tuple(replace(o, layers=("m3",)) for o in source.graph().orders)
        graph = replace(source.graph(), orders=orders)
        g = segment_cases.prepare(pdk, "dogleg")
        with self.assertRaisesRegex(LayoutError, "has no shape on m3"):
            lower(g.layout, graph, g.pins, g.objects)

    def test_exported_terminal_is_the_pin_and_needs_no_wire_of_its_own(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                f = segment_cases.prepare(pdk, "dogleg")
                d = Design("link")
                a = d.pin("a", source="R0.a")
                d.export("link_port", "link", a)
                source = d.finish()
                namespace: dict[str, object] = {}
                exec(source.python(), namespace)
                replay = cast(Callable[[], Routing], namespace["build"])()
                self.assertEqual(source.graph(), replay.graph())
                drawn = lower(f.layout, replay.graph(), f.pins, f.objects)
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
        d = Design("link")
        d.pin("a", source="R0.a")
        with self.assertRaisesRegex(LayoutError, "a: terminal has no incident"):
            lower(f.layout, d.finish().graph(), f.pins, f.objects)

    def test_exported_terminal_must_carry_the_port_net(self) -> None:
        pdk = pdks.load("gf180mcuD")
        f = segment_cases.prepare(pdk, "dogleg")
        d = Design("link")
        d.export("wrong_port", "vss", d.pin("a", source="R0.a"))
        with self.assertRaisesRegex(LayoutError, "a is on link"):
            lower(f.layout, d.finish().graph(), f.pins, f.objects)

    def test_leg_object_reference_survives_insertion_without_index_edits(self) -> None:
        d = Design("insertion")
        a = d.pin("a", source="a")
        b = d.pin("b", source="b")
        leave = Leg("leave", "right")
        rise = Leg("rise", "up")
        route = d.path(
            "route", a, layer="m2", legs=[leave, Leg("approach", "right"), rise]
        )
        wire = assert_type(route.segment(rise), Wire)
        self.assertEqual(wire.name, "route.rise")
        other = d.half_turn("other", route, start=b)
        self.assertEqual(other.counterpart(wire).name, "other.route.rise")
        with self.assertRaisesRegex(LayoutError, "not part of this path"):
            route.segment(Leg("rise", "up"))

    def test_simple_half_turn_and_typed_counterpart(self) -> None:
        d = Design("simple")
        a = d.pin("a", source="a")
        b = d.pin("b", source="b")
        route = d.path("route", a, layer="m2", legs=[Leg("run", "right")])
        other = d.half_turn("other", route, start=b)
        wire = assert_type(other.counterpart(route.segments[0]), Wire)
        assert_type(other.counterpart(route), Path)
        self.assertEqual(wire.direction, "left")
        self.assertEqual(wire.name, "other.route.run")
        self.assertEqual(other.about, (a, b))
        self.assertEqual(other.counterpart(route.end).name, "other.route.end")
        with self.assertRaisesRegex(LayoutError, "not part of the source"):
            other.counterpart(b)

    def test_group_transform_preserves_shared_branch_via_and_nested_structure(
        self,
    ) -> None:
        d = Design("branch")
        a = d.pin("a", source="a")
        b = d.pin("b", source="b")
        joint = d.junction("joint", layer="m2")
        tip = d.junction("tip", layer="m3")
        stem = d.wire("stem", a, joint, layer="m2", direction="right")
        via = d.via("via", bottom="m2", top="m3", at=joint)
        branch = d.wire("branch", via, tip, layer="m3", direction="up")
        nested = d.group("nested", [stem, via, branch])
        source = d.group("source", [nested])
        other = d.transform(
            "other", source, kind="mirror_x", attach={a: b}, about=(a, b)
        )
        copied_joint = assert_type(other.counterpart(joint), Junction)
        copied_via = assert_type(other.counterpart(via), Via)
        self.assertIs(copied_via.at, copied_joint)
        self.assertIs(other.counterpart(stem).end, copied_joint)
        self.assertIs(other.counterpart(branch).start, copied_via)
        self.assertEqual(other.counterpart(stem).direction, "left")
        self.assertEqual(other.counterpart(branch).direction, "up")
        namespace: dict[str, object] = {}
        exec(d.finish().python(), namespace)
        replay = cast(Callable[[], Routing], namespace["build"])()
        self.assertEqual(replay.graph(), d.finish().graph())

    def test_names_foreign_handles_and_incomplete_maps_are_rejected(self) -> None:
        d = Design("first")
        a = d.pin("a", source="a")
        b = d.pin("b", source="b")
        foreign = Design("second").pin("a", source="a")
        with self.assertRaisesRegex(LayoutError, "foreign or stale reference a"):
            d.wire("bad", foreign, b, layer="m2", direction="right")
        with self.assertRaisesRegex(LayoutError, "duplicate or invalid name 'a'"):
            d.pin("a", source="another")
        route = d.path("route", a, b, layer="m2", legs=[Leg("run", "right")])
        with self.assertRaisesRegex(LayoutError, "every source terminal"):
            d.transform("bad", route, kind="half_turn", attach={a: b}, about=(a, b))
        with self.assertRaisesRegex(LayoutError, "every source terminal"):
            d.transform(
                "bad", route, kind="half_turn", attach={a: a, b: a}, about=(a, b)
            )
        with self.assertRaisesRegex(LayoutError, "provide end"):
            d.half_turn("bad", route, start=b)


def _to_the_edges(d: Design) -> tuple[Terminal, Wire, Wire]:
    """m3 from R0's terminal a up to the cell's top edge and down to its
    bottom edge: the terminal and the two wires."""
    a = d.pin("a", source="R0.a")
    lift = d.via("lift", bottom="m1", top="m3")
    d.wire("leave", a, lift, layer="m1", direction="right")
    up = d.boundary("up", layer="m3", side="top")
    down = d.boundary("down", layer="m3", side="bottom")
    rise = d.wire("rise", lift, up, layer="m3", direction="up")
    fall = d.wire("fall", lift, down, layer="m3", direction="down")
    d.export("link_port", "link", rise)
    return a, rise, fall


class BoundaryTest(unittest.TestCase):
    def test_a_boundary_ends_its_wire_at_the_cells_edge(self) -> None:
        """Without a reflection, and with one of the two ends about R0.a and
        R1.a: across their sides it moves neither, as they are at the edges
        of everything else; with the reflection, it also puts the via midway
        along them."""
        for name in ("gf180mcuD", "sky130A"):
            for reflected in (False, True):
                with self.subTest(pdk=name, reflected=reflected):
                    f = segment_cases.prepare(pdks.load(name), "bend")
                    # The resistors and the ground column, which join the
                    # cell when it is finished, included.
                    before = f.layout._extent()
                    d = Design("link")
                    _to_the_edges(d)
                    d.export("b_port", "link", d.pin("b", source="R1.a"))
                    source = d.finish()
                    namespace: dict[str, object] = {}
                    exec(source.python(), namespace)
                    replay = cast(Callable[[], Routing], namespace["build"])()
                    graph = replay.graph()
                    self.assertEqual(source.graph(), graph)
                    if reflected:
                        ends = Correspondence(
                            "ends", (("up", "down"),), ("a", "b"), "half_turn"
                        )
                        graph = replace(graph, correspondences=(ends,))
                    drawn = lower(f.layout, graph, f.pins, f.objects)
                    self.assertEqual(f.layout._extent(), before)
                    # One straight m3 run, over the cell's height; the pin
                    # is the wire up from the via.
                    column = max(
                        (s.rect for _, s in drawn.shapes if s.layer == "m3"),
                        key=lambda r: r.height,
                    )
                    self.assertEqual((column.y0, column.y1), (before.y0, before.y1))
                    (pin,) = [p.rect for p in f.layout.cell.pins if p.layer == "m3"]
                    self.assertEqual(pin.y1, before.y1)
                    self.assertGreater(pin.y0, before.y0)
                    if reflected:
                        a, b = f.pins["R0.a"].rect, f.pins["R1.a"].rect
                        lift = {n: x for n, x, _ in drawn.points}["lift"]
                        self.assertEqual(4 * lift, a.x0 + a.x1 + b.x0 + b.x1)

    def test_a_wire_to_the_bottom_or_left_edge_may_bend_or_change_layer(
        self,
    ) -> None:
        """Without a reflection: the bends on the way down, and the via where
        the m4 back to the left becomes the m5 out to the left edge, are held
        only by the wires on either side of them."""
        for name in ("gf180mcuD", "sky130A"):
            for case in ("bends", "via"):
                with self.subTest(pdk=name, case=case):
                    f = segment_cases.prepare(pdks.load(name), "bend")
                    before = f.layout._extent()
                    d = Design("link")
                    a = d.pin("a", source="R0.a")
                    top: Layer = "m3" if case == "bends" else "m4"
                    lift = d.via("lift", bottom="m1", top=top)
                    d.wire("leave", a, lift, layer="m1", direction="right")
                    if case == "bends":
                        down = d.boundary("down", layer="m3", side="bottom")
                        step, rest = Leg("step", "right"), Leg("rest", "down")
                        route = d.path(
                            "drop",
                            lift,
                            down,
                            layer="m3",
                            legs=[Leg("fall", "down"), step, rest],
                        )
                        d.order("aside", "left_to_right", [lift, route.segment(rest)])
                        d.order("below", "bottom_to_top", [route.segment(step), lift])
                        d.export("link_port", "link", route.segment(rest))
                    else:
                        hop = d.via("hop", bottom="m4", top="m5")
                        d.wire("back", lift, hop, layer="m4", direction="left")
                        edge = d.boundary("edge", layer="m5", side="left")
                        out = d.wire("out", hop, edge, layer="m5", direction="left")
                        d.export("link_port", "link", out)
                    lower(f.layout, d.finish().graph(), f.pins, f.objects)
                    box = f.layout._extent()
                    (pin,) = [p.rect for p in f.layout.cell.pins if p.net == "link"]
                    if case == "bends":
                        self.assertEqual((pin.y0, box.y0), (before.y0, before.y0))
                    else:
                        self.assertEqual((pin.x0, box.x0), (before.x0, before.x0))

    def test_a_boundary_reaches_past_the_rest_of_the_routing(self) -> None:
        """R1.a's m2 rises above R1, past every shape drawn before: the pin
        to the top edge reaches past it too."""
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                f = segment_cases.prepare(pdks.load(name), "bend")
                drawn_before = f.layout._extent()
                d = Design("link")
                _to_the_edges(d)
                b = d.pin("b", source="R1.a")
                hop = d.via("hop", bottom="m1", top="m2")
                d.wire("over", b, hop, layer="m1", direction="right")
                high = d.junction("high", layer="m2")
                d.wire("climb", hop, high, layer="m2", direction="up")
                d.order("above", "bottom_to_top", [d.obstacle("R1"), high])
                lower(f.layout, d.finish().graph(), f.pins, f.objects)
                box = f.layout._extent()
                self.assertGreater(box.y1, drawn_before.y1)
                (pin,) = [p.rect for p in f.layout.cell.pins if p.layer == "m3"]
                self.assertEqual(pin.y1, box.y1)

    def test_a_boundarys_counterpart_is_a_boundary_on_the_mirrored_side(
        self,
    ) -> None:
        f = segment_cases.prepare(pdks.load("gf180mcuD"), "bend")
        d = Design("link")
        _to_the_edges(d)
        d.export("b_port", "link", d.pin("b", source="R1.a"))
        graph = d.finish().graph()
        for pair, kind in ((("up", "lift"), "half_turn"), (("up", "down"), "mirror_x")):
            with self.subTest(pair=pair, kind=kind):
                bad = Correspondence("bad", (pair,), ("a", "b"), kind)
                with self.assertRaisesRegex(
                    LayoutError,
                    f"bad: {pair[0]} and {pair[1]}: a boundary's counterpart under "
                    f"{kind} is a boundary on the side it mirrors to",
                ):
                    lower(
                        f.layout,
                        replace(graph, correspondences=(bad,)),
                        f.pins,
                        f.objects,
                    )

    def test_a_transformed_boundary_is_on_the_mirrored_side(self) -> None:
        for kind, sides in (
            ("mirror_x", ("top", "bottom")),
            ("mirror_y", ("bottom", "top")),
            ("half_turn", ("bottom", "top")),
        ):
            with self.subTest(kind):
                d = Design("edges")
                a, rise, fall = _to_the_edges(d)
                b = d.pin("b", source="R1.a")
                source = d.group("source", [rise, fall])
                other = d.transform("other", source, kind=kind, attach={}, about=(a, b))
                copied = [
                    assert_type(other.counterpart(w.end), Point) for w in (rise, fall)
                ]
                self.assertEqual(
                    tuple(c.side for c in copied if isinstance(c, Boundary)), sides
                )
                namespace: dict[str, object] = {}
                exec(d.finish().python(), namespace)
                replay = cast(Callable[[], Routing], namespace["build"])()
                self.assertEqual(replay.graph(), d.finish().graph())
        d = Design("sideways")
        left = d.boundary("left", layer="m2", side="left")
        self.assertEqual(transformed_side(left.side, "mirror_x"), "right")
        self.assertEqual(transformed_side(left.side, "mirror_y"), "left")
        with self.assertRaisesRegex(LayoutError, "top, bottom, left or right"):
            d.boundary("middle", layer="m2", side=cast(Any, "middle"))

    def test_a_boundary_ends_one_wire_that_runs_to_its_side(self) -> None:
        f = segment_cases.prepare(pdks.load("gf180mcuD"), "bend")
        for direction, extra in (("down", False), ("up", True)):
            with self.subTest(direction=direction, extra=extra):
                d = Design("link")
                a = d.pin("a", source="R0.a")
                lift = d.via("lift", bottom="m1", top="m3")
                d.wire("leave", a, lift, layer="m1", direction="right")
                up = d.boundary("up", layer="m3", side="top")
                d.wire("rise", lift, up, layer="m3", direction=direction)
                if extra:
                    d.wire("again", lift, up, layer="m3", direction="up")
                with self.assertRaisesRegex(
                    LayoutError,
                    "up: a boundary ends one segment, which runs up to it, at the "
                    "cell's top edge",
                ):
                    lower(f.layout, d.finish().graph(), f.pins, f.objects)


if __name__ == "__main__":
    unittest.main()
