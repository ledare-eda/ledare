"""Authoring, retained structure, replay and geometry of named references."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from typing import assert_type, cast

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing import lower, segment_cases
from ic.ledare.layout.routing.authoring import (
    Design,
    Junction,
    Leg,
    Path,
    Routing,
    Via,
    Wire,
)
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


if __name__ == "__main__":
    unittest.main()
