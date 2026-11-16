"""Authoring, retained structure, replay and geometry of named references."""

from __future__ import annotations

import re
import unittest
from collections.abc import Callable
from dataclasses import replace
from typing import Any, Literal, assert_type, cast

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import LayoutError, single_cuts
from ic.ledare.layout.routing import segment_cases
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
from ic.ledare.layout.routing.graph import (
    Correspondence,
    Pin,
    SameMetal,
    Segment,
    Spacing,
)
from ic.ledare.layout.routing.graph import Via as GraphVia
from ic.ledare.layout.routing.lowered import apply_lowering
from ic.ledare.layout.routing.lowering import Unproven
from ic.ledare.layout.routing.lowering.metric import ConstraintError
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
                apply_lowering(f.layout, replay.graph(), f.pins, f.objects)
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
        apply_lowering(f.layout, replay.graph(), f.pins, f.objects)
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
            apply_lowering(g.layout, graph, g.pins, g.objects)

    def test_an_order_on_cuts_survives_replay_and_separates_the_cuts(self) -> None:
        # Two landings on one resistor head share their m1 and m2 pads;
        # the cuts alone must stay a space apart.
        f = segment_cases.prepare(pdks.load("gf180mcuD"), "bend")
        # The native head alone is shorter than a via1's landing pad.
        # Extend its m1 so both cuts can land within a physical pad.
        head = f.pins["R0.a"]
        pad = Shape("m1", head.rect.grown(1000), head.net)
        f.layout.add(pad.layer, pad.rect, pad.net)
        f.pins["R0.a"] = pad
        d = Design("head")
        left = d.via("left", bottom="m1", top="m2", at=d.pin("a", source="R0.a"))
        right = d.via("right", bottom="m1", top="m2", at=d.pin("b", source="R0.a"))
        order = d.order("cuts", "left_to_right", [left, right], layers=["via1"])
        assert_type(order.layers, tuple[str, ...])
        assert_type(left.bottom, Layer)
        bridge = d.wire("bridge", left, right, layer="m2", direction="right")
        d.export("port", "link", bridge)
        source = d.finish()
        namespace: dict[str, object] = {}
        exec(source.python(), namespace)
        replay = cast(Callable[[], Routing], namespace["build"])()
        self.assertEqual(source.graph(), replay.graph())
        self.assertEqual(replay.graph().orders[0].layers, ("via1",))
        drawn = apply_lowering(f.layout, replay.graph(), f.pins, f.objects)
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

    def test_a_spacing_names_two_sets_of_nets_and_survives_replay(self) -> None:
        d = Design("link")
        stated = d.spacing("apart", "link", ("vss", "b0"), times=3)
        self.assertEqual(
            (stated.a, stated.b, stated.times), (("link",), ("vss", "b0"), 3)
        )
        source = d.finish()
        self.assertEqual(
            source.graph().spacings, (Spacing("apart", ("link",), ("vss", "b0"), 3),)
        )
        namespace: dict[str, object] = {}
        exec(source.python(), namespace)
        replay = cast(Callable[[], Routing], namespace["build"])()
        self.assertEqual(source.graph(), replay.graph())
        for a, b, times, message in (
            ("link", (), 2, "name a net, or nets, on each side"),
            ("link", "link", 2, "link is on both sides"),
            ("link", "vss", 1, "times=1: a whole number"),
        ):
            with (
                self.subTest(message),
                self.assertRaisesRegex(LayoutError, f"link: spacing wrong: {message}"),
            ):
                Design("link").spacing("wrong", a, b, times=times)

    def test_a_statement_of_the_same_metal_names_a_group_and_survives_replay(
        self,
    ) -> None:
        d = Design("link")
        stated = d.same_metal("off", ("M1", "M2"), coverage="none")
        d.same_metal("alike", ("M3", "M4"), coverage="equal")
        self.assertEqual(stated.members, ("M1", "M2"))
        source = d.finish()
        self.assertEqual(
            source.graph().same_metals,
            (
                SameMetal("off", ("M1", "M2"), "none"),
                SameMetal("alike", ("M3", "M4"), "equal"),
            ),
        )
        namespace: dict[str, object] = {}
        exec(source.python(), namespace)
        replay = cast(Callable[[], Routing], namespace["build"])()
        self.assertEqual(source.graph(), replay.graph())
        for members, coverage, message in (
            (("M1",), "none", "at least two devices"),
            (("M1", "M2"), "some", "coverage='some': say \"none\""),
        ):
            with (
                self.subTest(members=members, coverage=coverage),
                self.assertRaisesRegex(
                    LayoutError, f"link: same_metal wrong: .*{message}"
                ),
            ):
                Design("link").same_metal("wrong", members, coverage=coverage)

    def test_a_landing_stands_on_its_collectors_track_and_survives_replay(
        self,
    ) -> None:
        # Between the track's first and last contacts, from its layer up;
        # transformed only with its collector, as its track is that one's.
        d = Design("landing")
        drains = d.bundle("drains", sources=("a", "b", "c"), layer="m1")
        track = d.collect("track", drains, layer="m2", side="down")
        with self.assertRaisesRegex(
            LayoutError, "low: a landing rises from track's track, on m2, to a "
        ):
            d.land("low", track, top="m2")
        landing = d.land("landing", track, top="m3")
        self.assertEqual((landing.bottom, landing.on), ("m2", track))
        source = d.finish()
        (node,) = [n for n in source.graph().nodes if n.name == "landing"]
        self.assertEqual(
            node, GraphVia("landing", "m2", "m3", None, ("track.via0", "track.via2"))
        )
        namespace: dict[str, object] = {}
        exec(source.python(), namespace)
        replay = cast(Callable[[], Routing], namespace["build"])()
        self.assertEqual(source.graph(), replay.graph())
        alone = d.group("alone", [landing])
        with self.assertRaisesRegex(LayoutError, "transform a landing with its"):
            d.transform(
                "mirrored",
                alone,
                kind="mirror_x",
                attach={},
                about=(drains.contacts[0], drains.contacts[2]),
            )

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
        # The lowering keeps it for finish, which checks the drawn cell:
        # here vss's m3 drawn after it, a spacing from link's lift.
        pdk = pdks.load("gf180mcuD")
        f = segment_cases.prepare(pdk, "transition")
        spaced = (Spacing("apart", ("link",), ("vss",), 2),)
        graph = replace(segment_cases.program("transition"), spacings=spaced)
        drawn = apply_lowering(f.layout, graph, f.pins, f.objects)
        lift = next(
            s.rect for o, s in drawn.shapes if o == "a_lift" and s.layer == "m3"
        )
        space = f.layout.tech.space("m3")
        near = Rect(lift.x1 + space, lift.y0, lift.x1 + 2 * space, lift.y1)
        f.layout.cell.add("m3", near, "vss")
        with self.assertRaisesRegex(
            LayoutError,
            re.escape('spacing("link", "vss", times=2): link\'s m3 at ')
            + r".* um and vss's at .* are 0\.28 um apart, less than 0\.56 um, 2 "
            "times m3's least spacing",
        ):
            f.layout.finish()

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
            f = segment_cases.prepare(pdk, "transition")
            if single:
                f.layout.state(single_cuts(("link", "b0"), why="one cut"))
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
            # words (routing.md, "Lowering a request").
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
                drawn = apply_lowering(f.layout, replay.graph(), f.pins, f.objects)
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
            apply_lowering(f.layout, d.finish().graph(), f.pins, f.objects)

    def test_exported_terminal_must_carry_the_port_net(self) -> None:
        pdk = pdks.load("gf180mcuD")
        f = segment_cases.prepare(pdk, "dogleg")
        d = Design("link")
        d.export("wrong_port", "vss", d.pin("a", source="R0.a"))
        with self.assertRaisesRegex(LayoutError, "a is on link"):
            apply_lowering(f.layout, d.finish().graph(), f.pins, f.objects)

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


def _mirrored_pads(about_pads: bool, free: tuple[Literal["x", "y"], ...]) -> Routing:
    """`segment_cases.three_vias`'s mirrored pads, p and q either side of x =
    0, with a via on each, joined on m2 through vj to the m1 that joins
    R0's a to R1's a: q's via the image of p's under mirror_x, about p and q
    or about R0's a and R1's a, with ``free``."""
    d = Design("link")
    a = d.pin("a", source="R0.a")
    b = d.pin("b", source="R1.a")
    p = d.pin("p", source="p")
    q = d.pin("q", source="q")
    vj = d.via("vj", bottom="m1", top="m2")
    rise = d.wire("rise", a, vj, layer="m1", direction="up")
    d.wire("across", vj, b, layer="m1", direction="right")
    d.export("link_port", "link", rise)
    vp = d.via("vp", bottom="m1", top="m2", at=p)
    image = d.transform(
        "image",
        d.group("pad", [vp]),
        kind="mirror_x",
        attach={p: q},
        about=(p, q) if about_pads else (a, b),
        free=free,
    )
    d.wire("p-j", vp, vj, layer="m2", direction="right")
    d.wire("j-q", vj, image.counterpart(vp), layer="m2", direction="right")
    return d.finish()


class FreeCentreTest(unittest.TestCase):
    def test_a_transform_may_free_an_axis_that_it_reflects(self) -> None:
        """About R0's a and R1's a, whose midpoint is off the pads', the
        pads' vias can't be each other's images; with x free, the lowering
        reflects them about a centre where they stand, x = 0, as about the
        pads themselves."""
        pdk = pdks.load("gf180mcuD")
        for about_pads, free in ((True, ()), (False, ("x",))):
            with self.subTest(about_pads=about_pads, free=free):
                prepared, _ = segment_cases.three_vias(pdk, mirrored=True)
                routing = _mirrored_pads(about_pads, free)
                (relation,) = routing.graph().correspondences
                self.assertEqual(relation.free, free)
                drawn = apply_lowering(
                    prepared.layout, routing.graph(), prepared.pins, prepared.objects
                )
                x = {n: x for n, x, _ in drawn.points}
                self.assertEqual(x["vp"] + x["image.vp"], 0)
                self.assertLess(x["vp"], 0)
        prepared, _ = segment_cases.three_vias(pdk, mirrored=True)
        with self.assertRaisesRegex(ConstraintError, r"about a, b \(x\)"):
            apply_lowering(
                prepared.layout,
                _mirrored_pads(False, ()).graph(),
                prepared.pins,
                prepared.objects,
            )

    def test_a_free_axis_survives_replay_and_must_be_reflected(self) -> None:
        for kind, free in (
            ("mirror_x", ("x",)),
            ("mirror_y", ("y",)),
            ("half_turn", ("x", "y")),
        ):
            with self.subTest(kind=kind):
                d = Design("free")
                a = d.pin("a", source="a")
                b = d.pin("b", source="b")
                route = d.path("route", a, layer="m2", legs=[Leg("run", "right")])
                other = d.transform(
                    "other", route, kind=kind, attach={a: b}, about=(a, b), free=free
                )
                self.assertEqual(other.free, free)
                namespace: dict[str, object] = {}
                exec(d.finish().python(), namespace)
                replay = cast(Callable[[], Routing], namespace["build"])()
                self.assertEqual(replay.graph(), d.finish().graph())
                self.assertEqual(replay.graph().correspondences[0].free, free)
        d = Design("kept")
        a = d.pin("a", source="a")
        b = d.pin("b", source="b")
        route = d.path("route", a, layer="m2", legs=[Leg("run", "right")])
        with self.assertRaisesRegex(LayoutError, "mirror_x doesn't reflect 'y'"):
            d.transform(
                "other",
                route,
                kind="mirror_x",
                attach={a: b},
                about=(a, b),
                free=("y",),
            )
        with self.assertRaisesRegex(LayoutError, "free names an axis twice"):
            d.half_turn("twice", route, start=b, free=("x", "x"))
        turned = d.half_turn("turned", route, start=b, free=("y",))
        self.assertEqual(turned.free, ("y",))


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
                    drawn = apply_lowering(f.layout, graph, f.pins, f.objects)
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
                    apply_lowering(f.layout, d.finish().graph(), f.pins, f.objects)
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
                apply_lowering(f.layout, d.finish().graph(), f.pins, f.objects)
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
                    apply_lowering(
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
                    apply_lowering(f.layout, d.finish().graph(), f.pins, f.objects)


if __name__ == "__main__":
    unittest.main()
