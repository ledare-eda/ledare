"""Native access bounds and retained collectors without OTA-specific knowledge."""

from __future__ import annotations

import unittest
from collections import Counter
from collections.abc import Callable, Sequence
from dataclasses import dataclass, replace
from itertools import pairwise
from typing import Literal, assert_type, cast

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import primitives
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    Stated,
    cut_choices,
    single_cuts,
    two_cuts,
)
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing import segment_cases
from ic.ledare.layout.routing.authoring import (
    Access,
    Collector,
    Design,
    EscapeSide,
    Routing,
)
from ic.ledare.layout.routing.lowered import DrawnGraph, apply_lowering
from ic.ledare.layout.routing.lowering import Object, Unproven
from ic.ledare.layout.routing.lowering.metric import UnspecifiedGeometry
from ic.ledare.layout.routing.native_ports import vertical_window
from ic.ledare.layout.routing.orders import bottom_to_top
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2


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
                    drawn = apply_lowering(layout, graph, pins)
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
            # m1's least width, a fill would be too narrow: none is drawn,
            # and the proof lacks the gap, which the strap leaves beside the
            # landing's pad and its escape, one conductor with it.
            narrow = tech.width("m1") - tech.grid
            with self.assertRaisesRegex(
                Unproven,
                r"which the proof takes as one conductor, face each other "
                r".* um apart, under m1's space .*: their common extent across "
                r"it, .* um, is under m1's least width",
            ) as raised:
                _notch(pdk, "up", tech.grid, overlap=narrow)
            self.assertEqual(
                {(lack.first, lack.second) for lack in raised.exception.lacks},
                {("escape", "existing geometry"), ("landing", "existing geometry")},
            )

    def test_a_narrow_notch_beside_a_landing_is_lacked(self) -> None:
        # A strap of the landing's net beside its pad along x, a grid step
        # under m1's space from it, on the bar's piece, and so one conductor
        # with the pad: across their common extent of m1's width the gap is
        # filled; a grid step less, no fill closes it, and the proof lacks
        # it, where the lowering once drew it open for finish to name.
        pdk = pdks.load("gf180mcuD")
        fixture = segment_cases.prepare(pdk, "bend")
        tech = fixture.layout.tech
        half = -(-tech.width("m1") // (2 * tech.grid)) * tech.grid
        m1, m2 = _notch_pads(tech)
        y = 300 - m1.y0
        pad = m1.moved(0, y)
        gap = tech.space("m1") - tech.grid
        for across in (tech.width("m1"), tech.width("m1") - tech.grid):
            with self.subTest(across=across):
                layout = Layout(fixture.block, pdk)
                layout.add("m1", Rect(-1000, 0, 1000, 400), "link")
                strap = Rect(pad.x1 + gap, 200, pad.x1 + gap + 400, pad.y0 + across)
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
                    (core.Segment("escape", "m1", "native", "landing", "up"),),
                    accesses=(core.NativeAccess("access", "native", "landing", "up"),),
                )
                if across < tech.width("m1"):
                    with self.assertRaisesRegex(
                        Unproven,
                        r"landing \(m1, link\) and existing geometry \(m1, link\), "
                        r"which the proof takes as one conductor, face each other "
                        r"0\.225 um apart, .*: their common extent across it, "
                        r"0\.225 um, is under m1's least width, 0\.23 um",
                    ):
                        apply_lowering(layout, graph, pins)
                    continue
                drawn = apply_lowering(layout, graph, pins)
                fills = [
                    s.rect for n, s in drawn.shapes if n.startswith("$native_fill:")
                ]
                self.assertEqual(
                    fills, [Rect(pad.x1, pad.y0, strap.x0, pad.y0 + across)]
                )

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
            # Another net's native metal below the pins, as far below them
            # as the layout draws two nets' metal apart (`Tech.drawn_space`),
            # which the escapes along the pins keep from it too.
            space = tech.drawn_space("m1")
            floor = Shape("m1", Rect(-2000, -space - 200, 6000, -space), "b0")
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
                drawn = apply_lowering(actual, replay.graph(), pins)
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
                    old = apply_lowering(
                        explicit, manual, pins, {"floor": Object(native_floor.rect)}
                    )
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
                    reverse_drawn = apply_lowering(reordered, reverse_graph, pins)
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
                apply_lowering(blocked, program.graph(), pins)
            self.assertEqual(tuple(blocked.cell.shapes), before)

            # A layer edit is lowered against the same actual native interface.
            for layer in ("m2", "m3"):
                edited = Design("layer_edit")
                bundle = edited.bundle("ports", sources=tuple(pins), layer="m1")
                chosen = edited.collect("bus", bundle, layer=layer, side="up")
                layout = Layout(fixture.block, pdk)
                for pin in pins.values():
                    layout.add(pin.layer, pin.rect, pin.net)
                lowered = apply_lowering(layout, edited.finish().graph(), pins)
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
            drawn = apply_lowering(layout, program.graph(), pins)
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
    return m1.moved(0, y), strap, apply_lowering(layout, graph, pins)


class ContactCutsTest(unittest.TestCase):
    """A contact's via, an access's landing, is as many cuts as fit within
    the native metal that it lands on and the segment that it joins (the
    crates `cuts` and `cut_room`), and two where only one fits there, the
    lowering making room for the second (the crate `passes`): a gate's head
    of the tests' own, as tall as a track of m2 along it and m1's enclosure
    of a via1's ends either side, on sky130A over the li and mcons under it
    that the rows draw, its accesses up to the track."""

    def test_a_head_with_room_for_two_under_a_track_along_it_holds_two(
        self,
    ) -> None:
        for name in PDKS:
            with self.subTest(name):
                tech = Tech(pdks.load(name))
                drawn = _head(pdks.load(name), _room(tech, 2), [0])
                (cuts,) = drawn.cuts.values()
                self.assertEqual(len(cuts), 2)
                # The rows' mcons under the head stay as they were drawn.
                self.assertEqual(drawn.native_cuts, drawn.native_cuts_drawn)
                if tech.end_pad_layers(drawn.via1.name):
                    # Where the PDK asks for end pads at the cut, the room
                    # stands along the line that the access's landing
                    # stands on, y, whose ends a room across it would need
                    # (the crate `via_choices`): the landing's own
                    # pads hold the cuts past the head.
                    self.assertEqual(len({c.cx for c in cuts}), 1)
                    continue
                for cut in cuts:
                    self.assertEqual(cut.width, drawn.via1.size_nm)
                    self.assertEqual(cut.height, drawn.via1.size_nm)
                    # Within the head and the track, each enclosing it by its
                    # layer's enclosure of via1.
                    for layer, outer in (("m1", drawn.head), ("m2", drawn.track)):
                        self.assertTrue(
                            _enclosed(tech, layer, drawn.via1.name, cut, outer),
                            (layer, cut, outer),
                        )
                first, second = sorted(cuts, key=lambda r: r.x0)
                self.assertGreaterEqual(second.x0 - first.x1, drawn.via1.space_nm)

    def test_a_head_a_grid_step_short_of_two_holds_two_past_it(self) -> None:
        """A head a grid step short of two cuts holds one within it, which
        the lowering makes two about the access, along x, as its wires run
        along both axes, its escape and its track, so that the graph's
        order takes x where either way holds, the landing's own pads
        holding them past the head; where the PDK asks for end pads at the
        cut, along y, the line that the access's landing stands on, whose
        ends a room across it would need (the crate `via_choices`);
        on a net that keeps single cuts (`single_cuts`), the one."""
        for name in PDKS:
            for single in (False, True):
                with self.subTest(name, single=single):
                    tech = Tech(pdks.load(name))
                    drawn = _head(
                        pdks.load(name),
                        _room(tech, 2) - tech.grid,
                        [0],
                        single=single,
                    )
                    (cuts,) = drawn.cuts.values()
                    self.assertEqual(len(cuts), 1 if single else 2)
                    box = Rect.bounding(cuts)
                    self.assertEqual(box.cx, 0)
                    ends = tech.end_pad_layers(drawn.via1.name)
                    self.assertEqual(
                        box.width if ends else box.height, drawn.via1.size_nm
                    )

    def test_two_gates_accesses_on_one_head_share_it_by_no_order(self) -> None:
        """Two accesses on one head under one track fill it each to its side
        of the line halfway between them, less half the space, whichever
        the graph names first; and another via1 drawn on the head before
        the lowering keeps the space from their cuts."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdks.load(name)
                tech = Tech(pdk)
                via1 = tech.cut_between("m1", "m2")
                pitch = via1.size_nm + via1.space_nm
                at = 2 * pitch
                drawn = _head(pdk, 14 * pitch, [-at, at], other=at + 3 * pitch)
                left, right = drawn.cuts["landing0"], drawn.cuts["landing1"]
                self.assertGreaterEqual(min(len(left), len(right)), 2)
                self.assertLessEqual(
                    max(c.x1 for c in left), -tech.snap_up(via1.space_nm // 2)
                )
                self.assertGreaterEqual(
                    min(c.x0 for c in right), tech.snap_up(via1.space_nm // 2)
                )
                assert drawn.other is not None
                other = drawn.other
                for cut in [*left, *right]:
                    # Apart from the other via1 by the cuts' space, along x
                    # or along y, as the lowering keeps cuts apart.
                    apart = max(
                        other.x0 - cut.x1,
                        cut.x0 - other.x1,
                        other.y0 - cut.y1,
                        cut.y0 - other.y1,
                    )
                    self.assertGreaterEqual(apart, via1.space_nm, (cut, other))
                reversed_ = _head(
                    pdk, 14 * pitch, [-at, at], other=at + 3 * pitch, reverse=True
                )
                self.assertEqual(reversed_.cuts, drawn.cuts)


class CutChoicesTest(unittest.TestCase):
    """The lowering makes room for a second cut at every via that would
    make a connection by one, its solve choosing the cuts
    (the crate `passes`; decisions/authored_routing.md, "The
    lowering makes room for a second cut at every via ..."): two along
    whichever axis holds, mirror images alike, one cut where neither way
    does; or in the mode or with the value that the layout states."""

    def test_a_vias_cuts_stand_along_the_pin_that_it_stands_on(self) -> None:
        # A pin as wide as one cut's pad across and three two cuts' pads
        # long: the cuts stand along it, upright or level, the one way
        # whose pads its window holds; in the heuristic mode, which takes
        # two cuts along the line's axis or one where the PDK asks for end
        # pads at the cut, the pin's longer side
        # (the crate `via_choices`), so too; else along the wires'
        # axis or one, along the m2 wire, which runs along x, so that the
        # upright pin's via keeps one cut.
        for name in PDKS:
            tech = Tech(pdks.load(name))
            ends = tech.end_pad_layers(tech.cut_between("m1", "m2").name)
            for shape in ("upright", "level"):
                for mode in ("auto", "heuristic"):
                    with self.subTest(name, shape=shape, mode=mode):
                        layout, cuts = _at_pin(
                            pdks.load(name), shape, (cut_choices(mode),)
                        )
                        if mode == "heuristic" and shape == "upright" and not ends:
                            self.assertEqual(len(cuts), 1)
                            self.assertIn("v", layout._cuts_kept)
                            continue
                        self.assertGreaterEqual(len(cuts), 2)
                        if shape == "upright":
                            self.assertEqual(len({c.cx for c in cuts}), 1)
                        else:
                            self.assertEqual(len({c.cy for c in cuts}), 1)
                        self.assertEqual(layout._cuts_kept, {})
                        # Its cuts chosen, where its one cut's shapes held
                        # one: those that hold two fill them after the solve.
                        axis = "y" if shape == "upright" else "x"
                        self.assertEqual(_ways(layout).get("v", axis), axis)

    def test_a_stated_axis_is_drawn_or_refused(self) -> None:
        # Stated along the pin, the cuts stand so; stated across it, whose
        # window their pads don't fit, the lowering fails, saying so.
        for name in PDKS:
            with self.subTest(name):
                pdk = pdks.load(name)
                _, cuts = _at_pin(pdk, "upright", (two_cuts("v", along="y"),))
                self.assertGreaterEqual(len(cuts), 2)
                self.assertEqual(len({c.cx for c in cuts}), 1)
                with self.assertRaisesRegex(
                    UnspecifiedGeometry, "pin window holds no pad of x"
                ):
                    _at_pin(pdk, "upright", (two_cuts("v", along="x"),))

    def test_a_statement_of_a_via_that_chooses_nothing_is_refused(self) -> None:
        # A name of the routing's that is no via whose cuts the solve
        # chooses: a wire, a pin, a via kept single.
        for name in PDKS:
            pdk = pdks.load(name)
            for named, word in (
                ("v-far", "wire"),
                ("far", "pin"),
            ):
                with self.subTest(name, named=named):
                    with self.assertRaisesRegex(LayoutError, f"{named} is a {word}"):
                        _at_pin(pdk, "upright", (two_cuts(named, along="y"),))
            with (
                self.subTest(name, named="v"),
                self.assertRaisesRegex(LayoutError, "already named"),
            ):
                _at_pin(
                    pdk,
                    "upright",
                    (
                        two_cuts("v", along="y"),
                        single_cuts("link", at="v", why="a test"),
                    ),
                )

    def test_the_stated_ways_draw_what_the_solve_chose(self) -> None:
        # Pinned equals derived: each via's way as the solve chose it,
        # stated, draws the same shapes.
        for name in PDKS:
            for shape in ("upright", "level", "square"):
                with self.subTest(name, shape=shape):
                    pdk = pdks.load(name)
                    derived, _ = _at_pin(pdk, shape)
                    chosen = _ways(derived)
                    pinned_by = tuple(
                        two_cuts(via, along=way)
                        for via, way in chosen.items()
                        if way != "one"
                    )
                    pinned, _ = _at_pin(pdk, shape, pinned_by)
                    self.assertEqual(
                        sorted(pinned.cell.shapes, key=_shape_key),
                        sorted(derived.cell.shapes, key=_shape_key),
                    )

    def test_a_via_that_fits_neither_way_keeps_one_cut(self) -> None:
        # On a pin as wide as one cut's pad either way, a second cut's pad
        # fits neither way: the via keeps one cut, which the check
        # reports, with why.
        for name in PDKS:
            with self.subTest(name):
                layout, cuts = _at_pin(pdks.load(name), "square")
                self.assertEqual(len(cuts), 1)
                self.assertEqual(
                    layout._cuts_kept,
                    {"v": "the solve finds no room for a second cut"},
                )
                self.assertEqual(_ways(layout), {"v": "one"})

    def test_mirror_images_take_mirrored_cuts(self) -> None:
        # Two accesses on one head, at each other's images about the
        # native pins' middle: paired by the correspondence, or not, where
        # it pairs only the track's ends, their cuts are mirror images.
        for name in PDKS:
            pdk = pdks.load(name)
            tech = Tech(pdk)
            via1 = tech.cut_between("m1", "m2")
            pitch = via1.size_nm + via1.space_nm
            at = 2 * pitch
            for pairs in (
                (("west", "east"), ("landing0", "landing1")),
                (("west", "east"),),
            ):
                with self.subTest(name, pairs=pairs):
                    drawn = _head(pdk, 14 * pitch, [-at, at], mirrored=pairs)
                    left, right = drawn.cuts["landing0"], drawn.cuts["landing1"]
                    self.assertGreaterEqual(len(left), 2)
                    self.assertEqual(
                        sorted((-c.x1, c.y0, -c.x0, c.y1) for c in left),
                        sorted((c.x0, c.y0, c.x1, c.y1) for c in right),
                    )


def _shape_key(shape: Shape) -> tuple[str, int, int, int, int, str]:
    r = shape.rect
    return (shape.layer, r.x0, r.y0, r.x1, r.y1, shape.net)


def _ways(layout: Layout) -> dict[str, str]:
    """The way of each via's cuts that ``layout``'s lowerings took, by
    via, as they reported them (`Layout.lowered_choices`)."""
    found: dict[str, str] = {}
    for choices in layout.lowered_choices:
        found.update(choices.ways())
    return found


def _at_pin(
    pdk: pdks.Pdk,
    shape: Literal["upright", "level", "square"],
    stated: Sequence[Stated] = (),
) -> tuple[Layout, list[Rect]]:
    """A via from m1 up to m2 at a pin of m1, upright or level, as wide as
    one via1's pad across and three two via1s' pads long, or square, as
    wide as one via1's pad either way, at the origin,
    which a wire on m2 joins to a pin far to its right: the layout, and
    the via's cuts, from the left and the bottom, as many as fit along the
    pin where it stands two or more."""
    fixture = segment_cases.prepare(pdk, "bend")
    tech = fixture.layout.tech
    grid = tech.grid
    via1 = tech.cut_between("m1", "m2")
    m1 = tech.enclosure("m1", via1.name)
    m2 = tech.enclosure("m2", via1.name)
    # A pad's enclosure of its cut, as the pin's window holds it, the PDK's
    # figure for a matched device's cuts at least.
    enclosure = max(
        m1.sides, m1.ends, tech.snap_up(tech.matched_enclosure("m1", via1.name))
    )
    across = -(-(via1.size_nm + 2 * enclosure) // (2 * grid)) * 2 * grid
    along = 3 * (2 * via1.size_nm + via1.space_nm + 2 * enclosure)
    along = -(-along // (2 * grid)) * 2 * grid
    w, h = {
        "upright": (across, along),
        "level": (along, across),
        "square": (across, across),
    }[shape]
    wide = -(-max(tech.width("m2"), via1.size_nm + 2 * m2.sides) // (2 * grid)) * (
        2 * grid
    )
    far = 4 * along
    pins = {
        "pin": Shape("m1", Rect.centered(0, 0, w, h), "link"),
        "far": Shape("m2", Rect.centered(far, 0, wide, wide), "link"),
    }
    layout = Layout(fixture.block, pdk)
    layout.add("m1", pins["pin"].rect, "link")
    if stated:
        layout.state(*stated)
    graph = core.Graph(
        (
            core.Pin("pin", "pin"),
            core.Via("v", "m1", "m2", at="pin"),
            core.Pin("far", "far"),
        ),
        (core.Segment("v-far", "m2", "v", "far", "right", width=wide),),
    )
    drawn = apply_lowering(layout, graph, pins)
    cuts = sorted(
        (s.rect for n, s in drawn.shapes if s.layer == via1.name and n.startswith("v")),
        key=lambda r: (r.x0, r.y0),
    )
    return layout, cuts


PDKS = ("gf180mcuD", "sky130A")


def _enclosed(tech: Tech, layer: str, cut: str, rect: Rect, outer: Rect) -> bool:
    """Whether ``outer`` of ``layer`` encloses ``rect``, a cut of ``cut``, by
    the layer's enclosure of it: its sides along one axis and its ends along
    the other, either way round."""
    enclosure = tech.enclosure(layer, cut)
    sides, ends = enclosure.sides, enclosure.ends
    return any(
        outer.contains(rect.grown(x, y)) for x, y in ((sides, ends), (ends, sides))
    )


def _room(tech: Tech, count: int) -> int:
    """How long a head holds `count` via1s in a row, their spaces and m1's
    enclosure of their sides at its ends."""
    via1 = tech.cut_between("m1", "m2")
    sides = tech.enclosure("m1", via1.name).sides
    return count * via1.size_nm + (count - 1) * via1.space_nm + 2 * sides


@dataclass(frozen=True)
class _Drawn:
    """A head's lowering: the via1, the head, the track
    as drawn, the landings' via1s by landing, the other via1 drawn before
    the lowering, and the cuts under the head as drawn and after it."""

    via1: pdk_pb2.Cut
    head: Rect
    track: Rect
    cuts: dict[str, list[Rect]]
    other: Rect | None
    native_cuts_drawn: list[Rect]
    native_cuts: list[Rect]


def _head(
    pdk: pdks.Pdk,
    length: int,
    xs: Sequence[int],
    *,
    other: int | None = None,
    reverse: bool = False,
    single: bool = False,
    mirrored: Sequence[tuple[str, str]] | None = None,
) -> _Drawn:
    """A gate's head of m1 `length` long, centred on x = 0, and as tall as
    a track of m2 along it that encloses a via1 across and m1's enclosure of
    a via1's ends either side, on sky130A over li and a row of mcons, as the
    rows draw a head; an access up from it at each of `xs` to a landing on
    the track, which runs through the landings to either side, beyond the
    head; with another via1 of the net on the head at `other`, drawn before
    the lowering; the graph's nodes, segments and accesses in reverse
    order if `reverse`; its net keeping single cuts if `single`; and with
    `mirrored`, a correspondence that mirrors x about the first and last
    native pins' middle, pairing those nodes."""
    fixture = segment_cases.prepare(pdk, "bend")
    tech = fixture.layout.tech
    grid = tech.grid
    via1 = tech.cut_between("m1", "m2")
    m1 = tech.enclosure("m1", via1.name)
    m2 = tech.enclosure("m2", via1.name)
    half = -(-tech.width("m1") // (2 * grid)) * grid
    wide = -(-max(tech.width("m2"), via1.size_nm + 2 * m2.sides) // (2 * grid)) * (
        2 * grid
    )
    height = -(-(wide + 2 * m1.ends) // (2 * grid)) * (2 * grid)
    x0 = -(length // (2 * grid)) * grid
    head = Rect(x0, 0, x0 + length, height)
    y = height // 2
    layout = Layout(fixture.block, pdk)
    if single:
        layout.state(single_cuts("link", why="the test's subject is the cuts' room"))
    native_cuts: list[Rect] = []
    if tech.conductors[0] == "li":
        mcon = tech.cut_between("li", "m1")
        inset = tech.enclosure("m1", mcon.name).ends
        layout.add("li", head, "link")
        for c in primitives.cuts(tech, mcon.name, head.grown(-inset), "link"):
            layout.add(c.layer, c.rect, c.net)
            native_cuts.append(c.rect)
    layout.add("m1", head, "link")
    placed = None
    if other is not None:
        placed = Rect.centered(other, y, via1.size_nm, via1.size_nm)
        layout.add(via1.name, placed, "link")
    far = max(abs(x) for x in xs) + length
    pins = {
        "west": Shape("m2", Rect.centered(-far, y, wide, wide), "link"),
        "east": Shape("m2", Rect.centered(far, y, wide, wide), "link"),
    }
    nodes: list[core.Node] = [core.Pin("west", "west"), core.Pin("east", "east")]
    segments: list[core.Segment] = []
    accesses: list[core.NativeAccess] = []
    for i, x in enumerate(xs):
        pins[f"native{i}"] = Shape("m1", Rect(x - half, 0, x + half, height), "link")
        nodes += [
            core.Pin(f"native{i}", f"native{i}", native_area=True),
            core.Via(f"landing{i}", "m1", "m2"),
        ]
        segments.append(
            core.Segment(f"escape{i}", "m1", f"native{i}", f"landing{i}", "up")
        )
        accesses.append(
            core.NativeAccess(f"access{i}", f"native{i}", f"landing{i}", "up")
        )
    ends = ["west", *(f"landing{i}" for i in range(len(xs))), "east"]
    for a, b in pairwise(ends):
        segments.append(core.Segment(f"{a}-{b}", "m2", b, a, "left", width=wide))
    if reverse:
        nodes, segments, accesses = nodes[::-1], segments[::-1], accesses[::-1]
    correspondences: tuple[core.Correspondence, ...] = ()
    if mirrored is not None:
        correspondences = (
            core.Correspondence(
                "mirror",
                tuple(mirrored),
                ("native0", f"native{len(xs) - 1}"),
                "mirror_x",
            ),
        )
    graph = core.Graph(
        tuple(nodes),
        tuple(segments),
        accesses=tuple(accesses),
        correspondences=correspondences,
    )
    drawn = apply_lowering(layout, graph, pins)
    track = Rect.bounding(
        s.rect
        for n, s in drawn.shapes
        if s.layer == "m2" and not n.startswith("landing")
    )
    cuts: dict[str, list[Rect]] = {}
    for n, s in sorted(drawn.shapes, key=lambda item: (item[0], item[1].rect.x0)):
        if s.layer == via1.name and n.startswith("landing"):
            cuts.setdefault(n, []).append(s.rect)
    return _Drawn(
        via1,
        head,
        track,
        cuts,
        placed,
        native_cuts,
        [s.rect for s in layout._drawn_shapes() if s.layer in ("mcon",)],
    )


if __name__ == "__main__":
    unittest.main()
