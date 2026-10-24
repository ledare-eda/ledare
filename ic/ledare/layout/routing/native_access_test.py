"""Native access bounds and retained collectors without OTA-specific knowledge."""

from __future__ import annotations

import unittest
from collections import Counter
from collections.abc import Callable, Sequence
from dataclasses import replace
from typing import Literal, assert_type, cast

from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing import segment_cases
from ic.ledare.layout.routing.authoring import (
    Access,
    Collector,
    Design,
    EscapeSide,
    Routing,
)
from ic.ledare.layout.routing.lowering import DrawnGraph, lower
from ic.ledare.layout.routing.native_ports import vertical_window
from ic.ledare.layout.routing.orders import bottom_to_top
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks


class NativeAccessTest(unittest.TestCase):
    def test_native_join_closes_only_subspacing_necks_on_both_sides(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(name)
            fixture = segment_cases.prepare(pdk, "bend")
            tech = fixture.layout.tech
            half = -(-tech.width("m1") // (2 * tech.grid)) * tech.grid
            pads = primitives.via(tech, "m1", "m2", 0, 0, "link", landed={"m1", "m2"})
            m1 = next(s.rect for s in pads if s.layer == "m1")
            m2 = next(s.rect for s in pads if s.layer == "m2")
            for side in ("up", "down"):
                for gap in (0, tech.grid, tech.space("m1")):
                    layout = Layout(fixture.block, pdk)
                    native = Rect(-1000, 0, 1000, 400)
                    layout.add("m1", native, "link")
                    y = -m1.y1 - gap if side == "down" else native.y1 - m1.y0 + gap
                    pins = {
                        "native": Shape("m1", Rect(-half, 0, half, 400), "link"),
                        "anchor": Shape("m2", m2.moved(0, y), "link"),
                    }
                    graph = core.Graph(
                        (
                            core.Pin("native", "native", native_area=True),
                            core.Pin("anchor", "anchor"),
                            core.Via("landing", "m1", "m2", at="anchor"),
                        ),
                        (core.Segment("escape", "m1", "native", "landing", side),),
                        accesses=(
                            core.NativeAccess("access", "native", "landing", side),
                        ),
                    )
                    drawn = lower(layout, graph, pins)
                    patches = [s for n, s in drawn.shapes if n == "$native_join:access"]
                    self.assertEqual(len(patches), int(0 < gap < tech.space("m1")))
                    if patches:
                        patch = patches[0].rect
                        self.assertEqual(patch.height, gap)
                        self.assertEqual(patch.width, m1.width)
                        self.assertTrue(patch.touches(native))
                        self.assertTrue(patch.touches(m1.moved(0, y)))

    def test_native_notch_closes_a_landings_gap_to_other_metal_of_its_net(
        self,
    ) -> None:
        # The landing's pad overhangs its pin's bar, as a gate's access may,
        # towards other native metal of its net, such as a diode's drain
        # strap, which the proof keeps no spacing from: under the spacing,
        # the gap is filled, beyond the pad on either side.
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(name)
            tech = segment_cases.prepare(pdk, "bend").layout.tech
            m1 = _notch_pads(tech)[0]
            for side in ("up", "down"):
                for gap in (
                    0,
                    tech.grid,
                    tech.space("m1") - tech.grid,
                    tech.space("m1"),
                ):
                    with self.subTest(pdk=name, side=side, gap=gap):
                        pad, strap, drawn = _notch(pdk, side, gap)
                        fills = [
                            s.rect
                            for n, s in drawn.shapes
                            if n.startswith("$native_notch:access")
                        ]
                        self.assertEqual(len(fills), int(0 < gap < tech.space("m1")))
                        if fills:
                            self.assertEqual(fills[0].height, gap)
                            self.assertEqual(fills[0].width, m1.width)
                            self.assertTrue(fills[0].touches(strap))
                            self.assertTrue(fills[0].touches(pad))
            # Where the strap overlaps the pad across the lane by less than
            # m1's least width, a fill would be too narrow: refused.
            narrow = tech.width("m1") - tech.grid
            with self.assertRaisesRegex(
                LayoutError,
                r"\$native_notch:access:0: .* narrower than m1's least width",
            ):
                _notch(pdk, "up", tech.grid, overlap=narrow)

    def test_native_binding_uses_real_metal_and_rejects_empty_or_wrong_net(
        self,
    ) -> None:
        tech = segment_cases.prepare(pdks.load("gf180mcuD"), "bend").layout.tech
        native = Shape("m1", Rect(-300, 0, 300, 2000), "link")
        nominal = Shape("m1", Rect(-300, -1000, 300, 3000), "link")
        window, support = vertical_window("port", nominal, [native], tech)
        self.assertEqual(support, native.rect)
        self.assertTrue(support.contains(window.rect))
        self.assertEqual((window.rect.y0, window.rect.y1), (0, 2000))
        for shapes in ([], [replace(native, net="b0")], [replace(native, layer="m2")]):
            with self.assertRaisesRegex(LayoutError, "port: no covered"):
                vertical_window("port", nominal, shapes, tech)

    def test_collector_bounds_equal_explicit_orders_and_follow_moved_native_metal(
        self,
    ) -> None:
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(name)
            fixture = segment_cases.prepare(pdk, "bend")
            tech = fixture.layout.tech
            half = -(-tech.width("m1") // (2 * tech.grid)) * tech.grid
            pins = {
                n: Shape("m1", Rect(x - half, 0, x + half, 2000), "link")
                for n, x in (("a", 0), ("b", 4000))
            }
            floor = Shape(
                "m1",
                Rect(-2000, -tech.space("m1") - 200, 6000, -tech.space("m1")),
                "b0",
            )
            d = Design("collector")
            terminals = d.bundle("terminals", sources=tuple(pins), layer="m1")
            collector = d.collect("collector", terminals, layer="m2", side="up")
            program = d.finish()
            namespace: dict[str, object] = {}
            exec(program.python(), namespace)
            replay = cast(Callable[[], Routing], namespace["build"])()
            self.assertEqual(replay.graph(), program.graph())
            self.assertIsInstance(replay.definitions[-1], Collector)
            snapshots = []
            for offset in (0, -500):
                native_floor = replace(floor, rect=floor.rect.moved(0, offset))
                actual = Layout(fixture.block, pdk)
                explicit = Layout(fixture.block, pdk)
                for target in (actual, explicit):
                    for shape in (*pins.values(), native_floor):
                        target.add(shape.layer, shape.rect, shape.net)
                before = tuple(actual.cell.shapes)
                drawn = lower(actual, replay.graph(), pins)
                if offset == 0:
                    self.assertTrue(drawn.access_bounds)
                    self.assertTrue(
                        all(b.obstacle == native_floor for b in drawn.access_bounds)
                    )
                    manual = replace(
                        program.graph(),
                        accesses=(),
                        orders=tuple(
                            bottom_to_top(["floor", tap.name]) for tap in collector.taps
                        ),
                    )
                    old = lower(explicit, manual, pins, {"floor": native_floor.rect})
                    self.assertEqual(
                        Counter(s for _, s in drawn.shapes),
                        Counter(s for _, s in old.shapes),
                    )
                    reordered = Layout(fixture.block, pdk)
                    for shape in reversed(before):
                        reordered.add(shape.layer, shape.rect, shape.net)
                    reverse_graph = replace(
                        replay.graph(),
                        accesses=tuple(reversed(replay.graph().accesses)),
                    )
                    reverse_drawn = lower(reordered, reverse_graph, pins)
                    self.assertEqual(
                        Counter(s for _, s in drawn.shapes),
                        Counter(s for _, s in reverse_drawn.shapes),
                    )
                self.assertEqual(tuple(actual.cell.shapes[: len(before)]), before)
                snapshots.append(dict((n, (x, y)) for n, x, y in drawn.points))
            self.assertLess(
                snapshots[1][collector.spine.name][1],
                snapshots[0][collector.spine.name][1],
            )
            # A window straddling a nearby obstacle does not select above/below it.
            blocked = Layout(fixture.block, pdk)
            for pin in pins.values():
                blocked.add(pin.layer, pin.rect, pin.net)
            blocked.add("m1", Rect(half + tech.space("m1"), 500, 1000, 1500), "b0")
            before = tuple(blocked.cell.shapes)
            with self.assertRaisesRegex(LayoutError, "collector.access0:.*obstructs"):
                lower(blocked, program.graph(), pins)
            self.assertEqual(tuple(blocked.cell.shapes), before)

            # A layer edit is lowered against the same actual native interface.
            for layer in ("m2", "m3"):
                edited = Design("layer_edit")
                bundle = edited.bundle("ports", sources=tuple(pins), layer="m1")
                chosen = edited.collect("bus", bundle, layer=layer, side="up")
                layout = Layout(fixture.block, pdk)
                for pin in pins.values():
                    layout.add(pin.layer, pin.rect, pin.net)
                lowered = lower(layout, edited.finish().graph(), pins)
                self.assertTrue(
                    any(
                        s.layer == layer and n == chosen.wires[0].name
                        for n, s in lowered.shapes
                    )
                )

    def test_a_collector_between_two_rows_takes_each_contact_from_its_side(
        self,
    ) -> None:
        # One track for contacts below it, whose escapes rise to it, and
        # above it, whose escapes fall: each access is bounded by the native
        # metal of other nets in its own lane, so the track lies between
        # the bar over a's lane and the bar under b's.
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(name)
            fixture = segment_cases.prepare(pdk, "bend")
            tech = fixture.layout.tech
            half = -(-tech.width("m1") // (2 * tech.grid)) * tech.grid
            pins = {
                "a": Shape("m1", Rect(-half, 0, half, 2000), "link"),
                "b": Shape("m1", Rect(4000 - half, 7000, 4000 + half, 9000), "link"),
            }
            bars = (
                Shape("m1", Rect(-1000, 5000, 1000, 5400), "b0"),
                Shape("m1", Rect(3000, 3000, 5000, 3400), "b0"),
            )
            d = Design("between")
            contacts = d.bundle("contacts", sources=("a", "b"), layer="m1")
            collector = d.collect("track", contacts, layer="m2", side=("up", "down"))
            self.assertEqual(collector.sides, ("up", "down"))
            self.assertEqual([a.side for a in collector.accesses], ["up", "down"])
            program = d.finish()
            namespace: dict[str, object] = {}
            exec(program.python(), namespace)
            replay = cast(Callable[[], Routing], namespace["build"])()
            self.assertEqual(replay.graph(), program.graph())
            layout = Layout(fixture.block, pdk)
            for shape in (*pins.values(), *bars):
                layout.add(shape.layer, shape.rect, shape.net)
            drawn = lower(layout, program.graph(), pins)
            at = {n: y for n, _, y in drawn.points}
            low, high = at["track.via0"], at["track.via1"]
            self.assertEqual(low, high)
            self.assertGreater(low, bars[1].rect.y1)
            self.assertLess(low, bars[0].rect.y0)
            self.assertEqual(
                {(b.access, b.side) for b in drawn.access_bounds},
                {("track.access0", "below"), ("track.access1", "above")},
            )
            # Each escape reaches from its contact to the track.
            escapes = {
                n: s.rect for n, s in drawn.shapes if n.startswith("track.escape")
            }
            up, down = escapes["track.escape0"], escapes["track.escape1"]
            self.assertTrue(up.y0 <= pins["a"].rect.y1 and up.y1 >= low)
            self.assertTrue(down.y0 <= low and down.y1 >= pins["b"].rect.y0)
        # A sequence of sides gives one for each contact, in the bundle's
        # order; and a transform turns each.
        d = Design("sides")
        both = d.bundle("both", sources=["a", "b", "c"], layer="m1")
        wrong: tuple[tuple[str, ...], ...] = (("up", "down"), ("up", "down", "left"))
        for sides in wrong:
            with self.assertRaisesRegex(LayoutError, "one for each contact"):
                d.collect(
                    "bad", both, layer="m2", side=cast(Sequence[EscapeSide], sides)
                )
        route = d.collect("route", both, layer="m2", side=["down", "up", "down"])
        self.assertEqual(route.side, ("down", "up", "down"))
        other = d.bundle("other", sources=["d", "e", "f"], layer="m1")
        turned = d.transform(
            "turned",
            route,
            kind="mirror_y",
            attach=dict(zip(both.contacts, other.contacts, strict=True)),
            about=(both.first, other.first),
        )
        copy = assert_type(turned.counterpart(route), Collector)
        self.assertEqual(copy.sides, ("up", "down", "up"))
        self.assertEqual([a.side for a in copy.accesses], ["up", "down", "up"])
        # One side for all is kept as one.
        self.assertEqual(d.collect("one", other, layer="m2", side="up").side, "up")

    def test_named_spines_layers_and_transformed_collector_survive_replay(self) -> None:
        d = Design("references")
        left = d.bundle("left", sources=["a", "b", "c"], layer="m1")
        right = d.bundle("right", sources=["d", "e", "f"], layer="m1")
        route = d.collect(
            "route", left, layer="m2", side="up", spine=left.middle, spine_layer="m3"
        )
        other = d.transform(
            "other",
            route,
            kind="half_turn",
            attach=dict(zip(left.contacts, right.contacts, strict=True)),
            about=(left.first, right.first),
        )
        copy = assert_type(other.counterpart(route), Collector)
        self.assertEqual(copy.side, "down")
        self.assertIs(copy.selection, right.middle)
        self.assertEqual(copy.spine_layer, "m3")
        self.assertEqual(len(copy.accesses), 3)
        for access in copy.accesses:
            assert_type(access, Access)
            self.assertEqual(access.side, "down")
            self.assertEqual(access.envelope, copy.taps)
        d.export("port", "link", route.accesses[0].wire)
        source = d.finish().python()
        self.assertIn("collect(", source)
        self.assertNotIn(".access0'", source)
        namespace: dict[str, object] = {}
        exec(source, namespace)
        replay = cast(Callable[[], Routing], namespace["build"])()
        self.assertEqual(replay.graph(), d.finish().graph())

    def test_invalid_bundle_and_spine_choices_fail_before_registration(self) -> None:
        d = Design("invalid")
        for sources in ([], ["a", "a"]):
            with self.assertRaisesRegex(LayoutError, "nonempty distinct"):
                d.bundle("bad", sources=sources, layer="m1")
        bundle = d.bundle("bundle", sources=["a", "b", "c", "d"], layer="m1")
        foreign = Design("elsewhere").bundle("other", sources=["e"], layer="m1")
        with self.assertRaisesRegex(LayoutError, "unique middle"):
            _ = bundle.middle
        with self.assertRaisesRegex(LayoutError, "expected one"):
            _ = bundle.only
        before = d.finish()
        for selection in ((bundle.last, bundle.first), (bundle.first, bundle.last)):
            with self.assertRaisesRegex(LayoutError, "adjacent"):
                d.collect(
                    "bad",
                    bundle,
                    layer="m2",
                    side="up",
                    spine=selection,
                    spine_layer="m3",
                )
        with self.assertRaisesRegex(LayoutError, "foreign or stale"):
            d.collect(
                "bad",
                bundle,
                layer="m2",
                side="up",
                spine=foreign.only,
                spine_layer="m3",
            )
        with self.assertRaisesRegex(LayoutError, "layers must ascend"):
            d.collect(
                "bad",
                bundle,
                layer="m2",
                side="up",
                spine=bundle.first,
                spine_layer="m1",
            )
        self.assertEqual(d.finish(), before)


def _notch_pads(tech: Tech) -> tuple[Rect, Rect]:
    """A via's m1 and m2 pads, about its centre."""
    pads = primitives.via(tech, "m1", "m2", 0, 0, "link", landed={"m1", "m2"})
    m1 = next(s.rect for s in pads if s.layer == "m1")
    m2 = next(s.rect for s in pads if s.layer == "m2")
    return m1, m2


def _notch(
    pdk: pdks.Pdk, side: Literal["up", "down"], gap: int, overlap: int = 0
) -> tuple[Rect, Rect, DrawnGraph]:
    """An access from a bar, whose landing's pad overhangs the bar on
    ``side`` towards a strap of its net ``gap`` beyond the pad, which
    overlaps the pad across the lane by ``overlap``, else wholly: the pad,
    the strap and what the lowering draws."""
    fixture = segment_cases.prepare(pdk, "bend")
    tech = fixture.layout.tech
    half = -(-tech.width("m1") // (2 * tech.grid)) * tech.grid
    m1, m2 = _notch_pads(tech)
    layout = Layout(fixture.block, pdk)
    layout.add("m1", Rect(-1000, 0, 1000, 400), "link")
    x0 = m1.x1 - overlap if overlap else -1000
    if side == "up":
        y = 300 - m1.y0
        strap = Rect(x0, y + m1.y1 + gap, 1000, y + m1.y1 + gap + 400)
    else:
        y = 100 - m1.y1
        strap = Rect(x0, y + m1.y0 - gap - 400, 1000, y + m1.y0 - gap)
    layout.add("m1", strap, "link")
    pins = {
        "native": Shape("m1", Rect(-half, 0, half, 400), "link"),
        "anchor": Shape("m2", m2.moved(0, y), "link"),
    }
    graph = core.Graph(
        (
            core.Pin("native", "native", native_area=True),
            core.Pin("anchor", "anchor"),
            core.Via("landing", "m1", "m2", at="anchor"),
        ),
        (core.Segment("escape", "m1", "native", "landing", side),),
        accesses=(core.NativeAccess("access", "native", "landing", side),),
    )
    return m1.moved(0, y), strap, lower(layout, graph, pins)


if __name__ == "__main__":
    unittest.main()
