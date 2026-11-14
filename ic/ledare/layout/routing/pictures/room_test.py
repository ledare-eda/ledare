"""A lowering on native rows that can't hold says what room between the
rows its constraints need (routing.md, "When constraints contradict"): the
least gaps at which they hold, every row's order and x kept, or that no
gaps would; and where the layout lets the gaps widen (place_rows's
at_least, auto), it places the rows again there. Drawn on
landing_cases.py's TRACK, whose channels the picture needs room in: a
track below each row, and the tail's columns between."""

from __future__ import annotations

import copy
import dataclasses
import math
import unittest
from collections.abc import Callable, Sequence
from typing import Any
from unittest import mock

from ic.ledare import units
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    Ordered,
    at_least,
    auto,
    frame,
    resistors,
    row,
    single_cuts,
    tap,
)
from ic.ledare.layout.routing import Design, lowered, segment_cases
from ic.ledare.layout.routing.lowered import apply_lowering, lower, objects_of
from ic.ledare.layout.routing.lowering import (
    Object,
    _cpsat,
    assembly,
    least_gaps,
    passes,
    results,
)
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.metric import ConstraintError, Room, RowGap
from ic.ledare.layout.routing.pictures import (
    crossing_cases,
    derived_gaps,
    draw,
    expand,
    frame_cases,
    mirror_x,
    parse,
)
from ic.ledare.layout.routing.pictures.landing_cases import CASES
from ic.ledare.layout.rows.native import Gap, NativeRow
from ic.ledare.layout.taps import taps as tap_distance
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout
from ic.ledare.signoff.tap_distance import tap_distance as signoff


def _layerless(native: NativeRows) -> dict[str, Object]:
    """The rows' objects as this test lowers them, each standing for every
    layer (`lowered.objects_of`, its layers dropped)."""
    return {
        name: dataclasses.replace(o, layers=())
        for name, o in objects_of(native).items()
    }


_CASE = CASES["track"]

# The least gaps that the picture draws in, between the upper row and the
# tail and between the tail and vss's tap, in nm: on gf180mcuD, with two
# nets' metal at the layout's drawn space (`Tech.drawn_space`); on
# sky130A, some of its vias keep one cut there, as their second cuts need
# more room.
_LEAST = {"gf180mcuD": (425, 475), "sky130A": (495, 500)}
# The gaps that auto places the rows at, where every via of the picture's
# has its second cut, as the solve decides the cuts and the gaps together:
# on sky130A, the upper gap wider than the least; on gf180mcuD both, for
# the rooms that stand along their lines, as the pads' line ends come
# before the rows' span.
_AUTO = {"gf180mcuD": (685, 735), "sky130A": (655, 500)}


def _placed(pdk: pdks.Pdk, gaps: Sequence[Gap]) -> tuple[Layout, NativeRows]:
    layout = Layout(_CASE.block(pdk), pdk)
    native = layout.place_rows(
        row("M1 | M1", name="upper", sd="down"),
        row("M5 M0 | M0 M5", name="tail", sd="down"),
        tap("vss", name="vss"),
        gaps=gaps,
    )
    return layout, native


def _draw(pdk: pdks.Pdk, gaps: Sequence[Gap]) -> Layout:
    layout, native = _placed(pdk, gaps)
    expansion = expand(_CASE.routing(), native, name="track", symmetry=_CASE.symmetry)
    draw(layout, expansion, native)
    layout.finish()
    return layout


def _framed(row_name: str = "alone", frame_name: str = "single") -> NativeRows:
    """The segment fixture's two resistors, each in a one-row frame."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(segment_cases.prepare(pdk, "bend").block, pdk)
    return layout.place_frames(
        frame(frame_name, resistors("R0", name=row_name)),
        frame("other", resistors("R1", name="second")),
        align="bottom",
    )


def _refused(
    test: unittest.TestCase, pdk: pdks.Pdk, gaps: Sequence[Gap]
) -> ConstraintError:
    with test.assertRaises(ConstraintError) as caught:
        _draw(pdk, gaps)
    return caught.exception


# TRACK's rows between two tap rows of vss, `top` above the upper row, whose
# transistor's fingers are 4 um wide (`_tall`), so that with every gap at its
# least neither tap row holds all of it within the distance that the two
# together hold it at; and columns beyond the rows that join the two rails.
_BETWEEN_TAPS = """
         V            L                                    R            W
top      •────[──────────────── @vss ───────────────────────────────]───•
upper    ║    [ x.sd+g @x                                           ]   ║  # M1 | M1
         ║            •━• tail.sd↓ ━━━━━━━━━━━━ tail.sd↓ •━•            ║
tail     ║    [       ║ ibias.sd+g @ibias  vss.sd↓         ║        ]   ║  # M5 M0 | M0 M5
         ║   tail.sd↓━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━tail.sd↓   ║
vss      •────[──────────────── @vss ───────────────────────────────]───•
"""
# The rows are their own mirror images about the gate on the axis.
_AXIS = ("tail.ibias.g", "tail.ibias.g")
# How far above the upper row of TRACK's own block the top tap row stands
# where that centres the row between the two tap rows' contacts as placed.
_CENTRED = {"gf180mcuD": 2840, "sky130A": 2535}


def _tall(pdk: pdks.Pdk) -> Block:
    """TRACK's block (`landing_cases.track`) with the upper row's transistor's
    four fingers 4 um wide rather than 1."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for name, device, d, g, s in (
        (
            "M0",
            core.nmos(w=units.um(24), l=units.um(1), fingers=12),
            "tail",
            "ibias",
            "vss",
        ),
        (
            "M5",
            core.nmos(w=units.um(4), l=units.um(1), fingers=2),
            "ibias",
            "ibias",
            "vss",
        ),
        (
            "M1",
            core.nmos(w=units.um(16), l=core.min_length_nm, fingers=4),
            "x",
            "x",
            "tail",
        ),
    ):
        netlist.add(name, device, d=d, g=g, s=s, b="vss")
    return netlist.build("between_taps", [inout("x"), inout("ibias"), ground("vss")])


def _between_taps(
    pdk: pdks.Pdk,
    gaps: Sequence[Gap],
    block: Callable[[pdks.Pdk], Block] = _tall,
    orders: Sequence[Ordered] = (),
) -> tuple[Layout, NativeRows]:
    layout = Layout(block(pdk), pdk)
    if orders:
        layout.state(*orders)
    # tail keeps single cuts, as the subject is the reach of two tap rows,
    # not the cuts: on sky130A, the room that tail's second cuts need around
    # the tail would move the tap rows further apart than they can hold the
    # upper row together at a latch-up distance that neither holds it at
    # alone, and where that distance refuses the room, the lowering keeps
    # them at one cut rather than refuse it.
    layout.state(
        single_cuts("tail", why="the test's subject is the reach, not the cuts")
    )
    native = layout.place_rows(
        tap("vss", name="top"),
        row("M1 | M1", name="upper", sd="down"),
        row("M5 M0 | M0 M5", name="tail", sd="down"),
        tap("vss", name="vss"),
        gaps=gaps,
    )
    return layout, native


def _draw_between_taps(
    pdk: pdks.Pdk,
    gaps: Sequence[Gap] = (at_least(0),) * 3,
    block: Callable[[pdks.Pdk], Block] = _tall,
    orders: Sequence[Ordered] = (),
) -> Layout:
    """`_BETWEEN_TAPS` drawn of ``block``, its gaps as wide as it needs
    beyond ``gaps``, with ``orders`` stated."""
    layout, native = _between_taps(pdk, gaps, block, orders)
    symmetry = (mirror_x(L="R", V="W", about=_AXIS),)
    expansion = expand(
        parse(_BETWEEN_TAPS), native, name="between_taps", symmetry=symmetry
    )
    draw(layout, expansion, native)
    layout.finish()
    return layout


def _stepped(pdk: pdks.Pdk, low: int, high: int, space: int) -> pdks.Pdk:
    """`pdk` with a latch-up distance for its core devices of `low` nm, and
    of `high` where n-diffusion within 50 um of a transistor's diffusion
    stands `space` nm or more from an n-well."""
    descriptor = copy.deepcopy(pdk.descriptor)
    rules = descriptor.signoff.tap_distance.limits.rules
    del rules[:]
    rule = rules.add(device_class="core", well_space_within_nm=50_000)
    rule.steps.add(distance_nm=low)
    rule.steps.add(well_space_nm=space, distance_nm=high)
    return dataclasses.replace(pdk, descriptor=descriptor)


def _limited(pdk: pdks.Pdk, limit: int) -> pdks.Pdk:
    """`pdk` with a latch-up distance of `limit` nm for its core devices."""
    descriptor = copy.deepcopy(pdk.descriptor)
    rules = descriptor.signoff.tap_distance.limits.rules
    del rules[:]
    rules.add(device_class="core").steps.add(distance_nm=limit)
    return dataclasses.replace(pdk, descriptor=descriptor)


class RoomTest(unittest.TestCase):
    def test_rows_too_near_report_the_least_gaps_that_fit(self) -> None:
        # Placed as near as the rules let them, the rows leave the tracks
        # no room; the error gives the least gaps that the constraints
        # need, as placed, which the picture then draws in.
        for name in _LEAST:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                error = _refused(self, pdk, (0, 0))
                assert error.room is not None and error.room.gaps is not None
                _, native = _placed(pdk, (0, 0))
                upper, tail, vss = native.rows
                placed = (
                    upper.envelope.y0 - tail.envelope.y1,
                    tail.envelope.y0 - vss.envelope.y1,
                )
                self.assertEqual(
                    error.room.gaps,
                    (
                        RowGap("upper", "tail", placed[0], _LEAST[name][0]),
                        RowGap("tail", "vss", placed[1], _LEAST[name][1]),
                    ),
                )
                least = _LEAST[name]
                self.assertTrue(
                    str(error).endswith(
                        "\nMore room between the rows would let them all hold, at "
                        f"the least upper to tail {least[0]} nm (placed {placed[0]}) "
                        f"and tail to vss {least[1]} nm (placed {placed[1]}): "
                        f"Layout.place_rows's gaps=[{least[0]}, {least[1]}] nm, top "
                        "to bottom."
                    ),
                    str(error),
                )
                _draw(pdk, _LEAST[name])

    def test_a_failed_draw_leaves_the_layout_as_given(self) -> None:
        # The track's picture, which states that tail keeps single cuts,
        # which places the rows again, their heads on tail one cut, on rows
        # pinned too near for it: draw stages the statement and the rows on
        # its snapshot, and its failure leaves the layout as it was given:
        # its statements, its rows, its shapes and its fill's mark.
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (0, 0))
        stated = single_cuts("tail", why="a statement that places the rows again")
        expansion = expand(
            _CASE.routing(),
            native,
            name="track",
            symmetry=_CASE.symmetry,
            techniques=(stated,),
        )
        given = layout.snapshot()
        self.assertIsNot(given.state(stated).native_rows, native)
        before = (
            list(layout.cell.shapes),
            layout.describe(),
            list(layout._stated),
            set(layout.tech.least_rows),
            layout.cell.top_to_bottom,
            layout._lowerings,
        )
        with self.assertRaises(ConstraintError) as raised:
            draw(layout, expansion, native)
        self.assertIs(layout.native_rows, native)
        self.assertEqual(
            (
                list(layout.cell.shapes),
                layout.describe(),
                list(layout._stated),
                set(layout.tech.least_rows),
                layout.cell.top_to_bottom,
                layout._lowerings,
            ),
            before,
        )
        self.assertNotIn(stated, layout._stated)
        # What the room's request reads of the failed lowering stays on the
        # error that draw raises, located and noted from the lowering's.
        self.assertIsNotNone(raised.exception.crossings)

    def test_a_failed_lowering_on_pinned_rows_keeps_what_its_room_reads(
        self,
    ) -> None:
        # On rows that the layout pins, the lowering raises an error of its
        # own, with the room; it keeps what the room's request reads of the
        # lowering that failed (`passes.room_of`), the orders that it stated
        # and the crossings that its discovery found, as the errors made
        # from it do.
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (0, 0))
        expansion = expand(
            _CASE.routing(), native, name="track", symmetry=_CASE.symmetry
        )
        with self.assertRaises(ConstraintError) as raised:
            lower(
                layout.snapshot(),
                expansion.graph,
                native.pins,
                objects_of(native),
            )
        error = raised.exception
        self.assertIsNotNone(error.crossings)
        for copied in (error.located(str.upper), error.noted("a note")):
            self.assertIs(copied.orders, error.orders)
            self.assertIs(copied.crossings, error.crossings)

    def test_a_failed_lowering_leaves_the_rows_as_given(self) -> None:
        # The track's picture on rows at their least, auto: the lowering
        # needs them further apart, and its solve places them again, wider,
        # on its snapshot; a failure there, a fault of the check that
        # follows here, leaves them where they were given, by lower and by
        # draw, so that the caller's rows are the layout's again.
        pdk = pdks.load("gf180mcuD")
        for how in ("lower", "draw"):
            with self.subTest(how=how):
                layout, native = _placed(pdk, (auto, auto))
                shapes, described = list(layout.cell.shapes), layout.describe()
                expansion = expand(
                    _CASE.routing(), native, name="track", symmetry=_CASE.symmetry
                )
                real = passes.check_single_cuts

                def fails_once_widened(*args: Any, **kwargs: Any) -> Any:
                    # The rows that the lowering drew on: its request's.
                    if args[0].placed.native_rows is not native:
                        raise LayoutError("a fault on the rows placed again")
                    return real(*args, **kwargs)

                with (
                    mock.patch.object(passes, "check_single_cuts", fails_once_widened),
                    self.assertRaisesRegex(LayoutError, "a fault on the rows"),
                ):
                    if how == "lower":
                        apply_lowering(
                            layout,
                            expansion.graph,
                            native.pins,
                            objects_of(native),
                        )
                    else:
                        draw(layout, expansion, native)
                self.assertIs(layout.native_rows, native)
                self.assertEqual(layout.cell.shapes, shapes)
                self.assertEqual(layout.describe(), described)

    def test_a_grid_step_less_needs_that_step(self) -> None:
        # Each gap a grid step narrower than the least: the error asks for
        # the step back, between those two rows alone.
        for name, least in _LEAST.items():
            pdk = pdks.load(name)
            grid = pdk.descriptor.grid_nm
            for i, pair in enumerate((("upper", "tail"), ("tail", "vss"))):
                with self.subTest(pdk=name, between=pair):
                    gaps = list(least)
                    gaps[i] -= grid
                    error = _refused(self, pdk, gaps)
                    assert error.room is not None and error.room.gaps is not None
                    wider = [
                        (g.upper, g.lower, g.least - g.placed)
                        for g in error.room.gaps
                        if g.least > g.placed
                    ]
                    self.assertEqual(wider, [(*pair, grid)])

    def test_the_room_is_found_once_it_is_asked_for(self) -> None:
        # Finding the room is a solve of its own, which a caller that
        # recovers from the error, as draw does by turning orders, doesn't
        # pay for: the lowering finds it when the error's room or its
        # message is asked for, once.
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (0, 0))
        expansion = expand(
            _CASE.routing(), native, name="track", symmetry=_CASE.symmetry
        )
        with mock.patch.object(least_gaps, "_room", wraps=least_gaps._room) as found:
            with self.assertRaises(ConstraintError) as caught:
                apply_lowering(
                    layout,
                    expansion.graph,
                    native.pins,
                    objects_of(native),
                )
            self.assertEqual(found.call_count, 0)
            self.assertIn("More room between the rows", str(caught.exception))
            self.assertIsNotNone(caught.exception.room)
            self.assertEqual(found.call_count, 1)

    def test_a_conflict_across_x_says_nothing_of_the_rows(self) -> None:
        # Two vias at the tail's outer drains, the right one ordered left
        # of the left one: no gap between the rows moves either, so the
        # error lists the conflict alone, as before rows reported room.
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (0, 0))
        tail = native.row(native.rows[1].declaration)
        left, right = (tail.sources("tail", kind="sd")[i] for i in (0, -1))
        d = Design("across")
        vias = []
        for side, source in (("left", left), ("right", right)):
            pin = d.pin(f"{side}_pin", source=source)
            via = d.via(f"{side}_via", bottom="m1", top="m2", at=pin)
            vias.append(via)
        d.wire("link", vias[0], vias[1], layer="m2", direction="right")
        d.order("crossed", "left_to_right", [vias[1], vias[0]])
        with self.assertRaises(ConstraintError) as caught:
            apply_lowering(
                layout,
                d.finish().graph(),
                native.pins,
                _layerless(native),
            )
        self.assertIsNone(caught.exception.room)
        self.assertNotIn("room", str(caught.exception))

    def test_where_no_gaps_would_do_the_error_says_so(self) -> None:
        # A via on the tail's drain ordered above the tail's own bound:
        # moving rows apart moves the via with its row. The error says what
        # can't hold whatever the gaps: the via's window and the order,
        # each from the tail's offset.
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (0, 0))
        tail = native.rows[1]
        (source, *_) = tail.sources("tail", kind="sd")
        d = Design("within")
        via = d.via("via", bottom="m1", top="m2", at=d.pin("pin", source=source))
        d.wire(
            "stub", via, d.junction("end", layer="m2"), layer="m2", direction="right"
        )
        d.order("above", "bottom_to_top", [d.obstacle(tail.obstacle), via])
        with self.assertRaises(ConstraintError) as caught:
            apply_lowering(
                layout,
                d.finish().graph(),
                native.pins,
                _layerless(native),
            )
        room = caught.exception.room
        assert room is not None and room.conflict is not None
        self.assertIsNone(room.gaps)
        message = str(caught.exception)
        lead = (
            "\nMore room between the rows wouldn't let them all hold: whatever "
            "the gaps, every row's order and x kept: these 3 can't all hold"
        )
        self.assertIn(lead, message)
        self.assertIn("order above: row.tail below via", message.split(lead)[1])
        self.assertIn("$row.tail >= pin.y", message.split(lead)[1])

    def test_on_free_gaps_the_error_leads_with_what_no_gaps_fix(self) -> None:
        # The via ordered beyond its own row's bound on rows whose gaps may
        # widen: the conflict where the rows stand, at the rules' least, is
        # moot, so the error leads with what can't hold whatever the gaps.
        # On pinned gaps, it leads with the conflict as placed.
        pdk = pdks.load("gf180mcuD")
        lead = (
            "contradictory geometry constraints, whatever the gaps between the "
            "rows, every row's order and x kept: these 3 can't all hold"
        )
        for gaps, leads in (((auto, auto), True), ((0, 0), False)):
            with self.subTest(gaps=gaps):
                layout, native = _placed(pdk, gaps)
                tail = native.rows[1]
                (source, *_) = tail.sources("tail", kind="sd")
                d = Design("within")
                pin = d.pin("pin", source=source)
                via = d.via("via", bottom="m1", top="m2", at=pin)
                end = d.junction("end", layer="m2")
                d.wire("stub", via, end, layer="m2", direction="right")
                d.order("above", "bottom_to_top", [d.obstacle(tail.obstacle), via])
                with self.assertRaises(ConstraintError) as caught:
                    apply_lowering(
                        layout,
                        d.finish().graph(),
                        native.pins,
                        _layerless(native),
                    )
                message = str(caught.exception)
                self.assertEqual(message.startswith(lead), leads, message)
                self.assertIn("$row.tail >= pin.y", message)

    def test_the_cells_edges_move_with_the_rows_at_the_top_and_bottom(self) -> None:
        # A wire from the upper row's gate up to the cell's top edge, and one
        # from vss's rail down to its bottom edge: each edge is beyond what
        # is drawn before the lowering, which the top row, upper, and the
        # bottom one, vss, set, so the lowering states each from that row's
        # offset. (The edges bound nothing that the room's solve minimises,
        # so where they stand changes no room: this pins what moves with
        # the rows.)
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (600, 600))
        upper, _, vss = native.rows
        assert vss.rail is not None
        (gate, *_) = upper.sources("x", kind="gate")
        d = Design("edges")
        up = d.access("up", d.pin("gate", source=gate), layer="m2", side="up")
        d.wire(
            "to_top",
            up.landing,
            d.boundary("top", layer="m2", side="top"),
            layer="m2",
            direction="up",
        )
        rail = d.via(
            "rail_via", bottom="m1", top="m2", at=d.pin("rail", source=vss.rail.name)
        )
        d.wire(
            "to_bottom",
            rail,
            d.boundary("bottom", layer="m2", side="bottom"),
            layer="m2",
            direction="down",
        )
        graph = d.finish().graph()
        with self.assertRaises(results.Built) as built:
            assembly.lower(
                lowered.request_of(
                    layout.snapshot(),
                    graph,
                    native.pins,
                    _layerless(native),
                ),
                graph,
                native.pins,
                _layerless(native),
                build_only=True,
                tech=Tech(pdk),
            )
        stated = [
            (arguments[0], arguments[1])
            for method, arguments in built.exception.made[0].added
            if method == "add" and "shapes drawn before" in str(arguments[3])
        ]
        self.assertEqual(
            sorted(stated), [("$bottom", "$row.vss"), ("$row.upper", "$top")]
        )

    def test_the_latch_up_distance_keeps_the_rows_within_reach_of_their_tap(
        self,
    ) -> None:
        # With a latch-up distance just short of what the rows allow the
        # upper row at the least gaps, those gaps would put the row out of
        # reach, and no others fit; with that distance, they do. The rows
        # hold it by its furthest point from vss's contacts as placed, as the
        # sign-off check measures it, and by how much further apart the gaps
        # move the two rows, which a point's distance grows by no more than,
        # less the measure's tolerance.
        pdk = pdks.load("gf180mcuD")
        _, near = _placed(pdk, (0, 0))
        _, least = _placed(pdk, _LEAST[pdk.name])
        upper, _, vss = near.rows
        drawn = tap_distance.Drawing.of(near.shapes)
        far = tap_distance.Distances(drawn).furthest(upper.active).distance
        wider = least.rows[0].offset - least.rows[2].offset - upper.offset + vss.offset
        fit = math.ceil(far + tap_distance.TOLERANCE_NM) + wider
        for limit, fits in ((fit - pdk.descriptor.grid_nm, False), (fit, True)):
            with self.subTest(limit=limit):
                error = _refused(self, _limited(pdk, limit), (0, 0))
                assert error.room is not None
                if fits:
                    assert error.room.gaps is not None
                    self.assertEqual(
                        tuple(g.least for g in error.room.gaps), _LEAST[pdk.name]
                    )
                else:
                    self.assertIsNone(error.room.gaps)

    def test_two_tap_rows_hold_a_row_together_by_what_is_left_of_twice_it(
        self,
    ) -> None:
        # The upper row between two tap rows, neither of which holds it
        # alone at a latch-up distance L with every gap at its least: the
        # routing's room moves them `spread` further apart than there, more
        # than L - t - F (t the measure's tolerance, F the furthest point's
        # distance from both together, at the rows' least), so that a reach
        # by that alone would refuse it, and no more than 2(L - t) - S (S
        # the greatest sum of a point's distances to each), as each point is
        # then no further than half the sum from the nearer: each keeps the
        # row's distance, measured again, within L - t. The rows move apart
        # and the finished cell passes the sign-off check. A nanometre less,
        # or a grid step, and the reach refuses the room, named with how far
        # it lets the two move: at a nanometre less, a reach that left t
        # once, not twice, would draw. There the orders that the solve took
        # are stated, as the subject is the reach, not the orders: on
        # sky130A, the completion takes others in less room.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                grid = pdk.descriptor.grid_nm
                _, placed = _between_taps(pdk, (0, 0, 0))
                top, upper, _, vss = placed.rows
                drawn = tap_distance.Drawing.of(placed.shapes)

                def of(tap_row: NativeRow) -> tap_distance.Distances:
                    contacts = tuple(
                        c for c in drawn.contacts if c.overlaps(tap_row.active)
                    )
                    return tap_distance.Distances(
                        dataclasses.replace(drawn, contacts=contacts)
                    )

                alone = min(of(r).furthest(upper.active).distance for r in (vss, top))
                far = tap_distance.Distances(drawn).furthest(upper.active).distance
                summed = tap_distance.widest_sum(of(vss), of(top), upper.active)
                wide_layout = _draw_between_taps(pdk)
                wide = wide_layout.native_rows
                assert wide is not None
                spread = (wide.rows[0].offset - wide.rows[3].offset) - (
                    top.offset - vss.offset
                )
                t = tap_distance.TOLERANCE_NM
                limit = math.ceil((summed.distance + spread) / 2 + t)
                self.assertGreater(spread, limit - t - far)
                self.assertGreaterEqual(2 * (limit - 1) - t - summed.distance, spread)
                self.assertLess(limit, alone)
                varied = _limited(pdk, limit)
                layout = _draw_between_taps(varied)
                assert layout.native_rows is not None
                self.assertEqual(_gaps(layout.native_rows), _gaps(wide))
                found = signoff.findings(
                    layout.cell, layout.schematic.package, Tech(varied)
                )
                self.assertLessEqual(max(f.ratio for f in found), 1)
                for less in (1, grid):
                    with self.subTest(less=less):
                        lower = limit - less
                        with self.assertRaises(ConstraintError) as caught:
                            _draw_between_taps(
                                _limited(pdk, lower),
                                orders=wide_layout._orders_chosen,
                            )
                        # No gaps would do. On sky130A the passes hold one
                        # of the stated orders by nothing, as they leave
                        # its pair open, and the draw pass, which fails on
                        # it, on its own: so does the room
                        # (`held_as_drawn`), which without it offered gaps
                        # at which the drawing failed on it.
                        self.assertIsNone(caught.exception.room)
                        slack = max(
                            math.floor(lower - t - far),
                            math.floor(2 * (lower - t) - summed.distance),
                        )
                        self.assertIn(
                            f"row upper within {name}'s latch-up distance, "
                            f"{lower / 1000:g} um, of tap rows vss and top: vss "
                            f"and top at most {slack / 1000:g} um further apart "
                            "than at their least",
                            str(caught.exception),
                        )


def _alone(native: NativeRows, name: str) -> dict[str, float]:
    """How far row ``name``'s furthest point is from each tap row's contacts
    alone, by the tap row's name, as the rows are placed."""
    drawn = tap_distance.Drawing.of(native.shapes)
    active = next(r.active for r in native.rows if r.declaration.name == name)
    found: dict[str, float] = {}
    for r in native.rows:
        if r.rail is not None and not r.contacts:
            contacts = tuple(c for c in drawn.contacts if c.overlaps(r.active))
            only = dataclasses.replace(drawn, contacts=contacts)
            found[r.declaration.name] = (
                tap_distance.Distances(only).furthest(active).distance
            )
    return found


class PinnedTest(unittest.TestCase):
    def test_a_gap_pinned_at_its_solved_value_keeps_the_reaches(self) -> None:
        # TRACK's own rows between two tap rows, the top one as far above
        # the upper row as centres it between their contacts as placed
        # (`_CENTRED`): the solve widens the gaps below the upper row,
        # which makes the top tap row the nearer, as placed with either of
        # those gaps pinned at its solved value. The reaches, measured with
        # every gap at its least, are the same, and so are the discovery's
        # orders' candidates and the arrays' selection, and the cell
        # (decisions/rows.md, "As a lowering spreads the rows, ...").
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(name)
            given = (_CENTRED[name], at_least(0), at_least(0))
            _, placed = _between_taps(pdk, given, _CASE.block)
            alone = _alone(placed, "upper")
            self.assertLessEqual(alone["vss"], alone["top"])
            with derived_gaps.discovered() as found:
                drawn = _draw_between_taps(pdk, given, _CASE.block)
            assert drawn.native_rows is not None
            solved = _gaps(drawn.native_rows)
            for i in (1, 2):
                with self.subTest(pdk=name, gap=i):
                    pinned = [*given[:i], solved[i], *given[i + 1 :]]
                    _, again = _between_taps(pdk, pinned, _CASE.block)
                    alone = _alone(again, "upper")
                    self.assertLess(alone["top"], alone["vss"])
                    self.assertEqual(
                        (again.reaches, again.stepped),
                        (placed.reaches, placed.stepped),
                    )
                    with derived_gaps.discovered() as also:
                        layout = _draw_between_taps(pdk, pinned, _CASE.block)
                    self.assertEqual(also, found)
                    self.assertTrue(
                        derived_gaps.compared(drawn, layout, name).same_cells
                    )


class StepTest(unittest.TestCase):
    """A row's latch-up distance that steps as the rows move apart, a
    choice of the solve's, on crossing_cases.py's quad on gf180mcuD, every
    gap free, as varied to allow 7 um and 12 um where n-diffusion stands far
    enough from an n-well: the routing needs quad1 further above the
    ground's tap than 7 um holds it, 6.28 um as the rows at their least
    measure it, and no further than 12 um does; at its least, quad1 stands
    within 7 um of the tap, as placement checks it."""

    QUAD = crossing_cases.CASES["quad"]
    FREE = (at_least(0),) * 5

    def drawn(self, pdk: pdks.Pdk, gaps: Sequence[Gap] = FREE) -> NativeRows:
        """The quad's rows drawn on ``pdk`` at ``gaps``."""
        layout = Layout(self.QUAD.block(pdk), pdk)
        native = layout.place_rows(
            tap("vdd", name="vdd"),
            row("M3 | M4", name="load", sd="down"),
            row("M1 M2 | M1 M2", name="quad1", sd="up"),
            row("M2 M1 | M2 M1", name="quad2", sd="up"),
            row("M0 | M0", name="tail", sd="down"),
            tap("vss", name="vss"),
            gaps=gaps,
        )
        expansion = expand(
            self.QUAD.routing(pdk.name),
            native,
            name="quad",
            symmetry=self.QUAD.symmetry,
        )
        draw(layout, expansion, native)
        assert layout.native_rows is not None
        return layout.native_rows

    def space(self, native: NativeRows) -> float:
        """How far quad1's n-diffusion stands from an n-well."""
        quad1 = next(r for r in native.rows if r.declaration.name == "quad1")
        spaces = tap_distance.Distances(tap_distance.Drawing.of(native.shapes))
        return spaces.well_space(quad1.active, 50_000)

    def test_the_solve_takes_the_step_that_holds_a_row(self) -> None:
        # Where 7 um holds quad1 nearer the ground's tap than the routing
        # needs it, the solve takes 12 um, at which the loads' n-well
        # stands far enough: the drawn rows stand quad1 beyond the first
        # step's reach and within the second's, and its n-diffusion at
        # least the step's 1 um from the well.
        native = self.drawn(_stepped(pdks.load("gf180mcuD"), 7000, 12_000, 1000))
        (stepped,) = [s for s in native.stepped if s.row == "quad1"]
        low, high = stepped.steps
        self.assertEqual((low.limit, high.limit), (7000, 12_000))
        at = {r.declaration.name: r.offset for r in native.rows}
        apart = at["quad1"] - at["vss"]
        self.assertGreater(apart, low.reach.most)
        self.assertLessEqual(apart, high.reach.most)
        self.assertGreaterEqual(self.space(native), 1000)

    def test_the_solve_widens_the_space_that_a_step_needs(self) -> None:
        # 12 um from 4 um: the solve stands the loads further above quad1
        # than the routing needs, so that quad1's n-diffusion stands 4 um
        # from their n-well.
        base = pdks.load("gf180mcuD")
        near = _gaps(self.drawn(_stepped(base, 7000, 12_000, 1000)))
        native = self.drawn(_stepped(base, 7000, 12_000, 4000))
        self.assertGreaterEqual(self.space(native), 4000)
        self.assertGreater(_gaps(native)[1], near[1])

    def test_a_step_left_alone_keeps_its_space(self) -> None:
        # 12 um from 4 um, and below that 5 um, which doesn't hold quad1 even
        # at the rows' least, 5.58 um from the ground's tap there; the loads
        # at least 5 um above quad1 as placed, where its n-diffusion stands 4
        # um and more from their n-well: the one step left is an option of
        # its own, which needs its space, as a choice's does.
        pdk = _stepped(pdks.load("gf180mcuD"), 5000, 12_000, 4000)
        gaps = (at_least(0), at_least(5000), at_least(0), at_least(0), at_least(0))
        native = self.drawn(pdk, gaps)
        (stepped,) = [s for s in native.stepped if s.row == "quad1"]
        (step,) = stepped.steps
        self.assertEqual(step.limit, 12_000)
        # quad1's n-diffusion, and quad2's, within 4 um of the loads' well at
        # the rows' least.
        self.assertEqual(
            [(a.lower, a.upper) for a in step.apart],
            [("quad2", "load"), ("quad1", "load")],
        )
        self.assertGreaterEqual(self.space(native), 4000)

    def test_a_step_whose_space_a_pinned_gap_keeps_short_is_refused(self) -> None:
        # The loads' gap above quad1 pinned at the 3.37 um that the routing
        # draws them at, which keeps quad1's n-diffusion under 4 um from
        # their n-well, where 12 um from 1 um draws: at 7 um alone, or with
        # 12 um only from 4 um, nothing holds quad1 where the routing needs
        # it, and the reach refuses it, or the choice of its step.
        base = pdks.load("gf180mcuD")
        pinned = (at_least(0), 3370, at_least(0), at_least(0), at_least(0))
        self.assertLess(
            self.space(self.drawn(_stepped(base, 7000, 12_000, 1000), pinned)), 4000
        )
        for pdk, why in (
            (
                _limited(base, 7000),
                "row quad1 within gf180mcuD's latch-up distance, 7 um",
            ),
            (
                _stepped(base, 7000, 12_000, 4000),
                "at a step of their latch-up distance",
            ),
        ):
            with self.subTest(why=why), self.assertRaisesRegex(ConstraintError, why):
                self.drawn(pdk, pinned)


def _gaps(native: NativeRows) -> tuple[int, ...]:
    """The gaps between the rows' envelopes, top to bottom, as placed."""
    return tuple(
        upper.envelope.y0 - lower.envelope.y1
        for upper, lower in zip(native.rows, native.rows[1:], strict=False)
    )


class WidenedTest(unittest.TestCase):
    def test_auto_gaps_draw_what_the_least_draw_stated(self) -> None:
        # Placed as near as the rules let them, the rows are placed again
        # at the least gaps that the picture needs with every via's second
        # cut, and the layout is the one that those gaps, stated, draw.
        for name, least in _AUTO.items():
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                layout = _draw(pdk, (auto, auto))
                native = layout.native_rows
                assert native is not None
                self.assertEqual(_gaps(native), least)
                self.assertEqual(layout._cuts_kept, {})
                self.assertEqual(native.stated, (auto, auto))
                self.assertIn(
                    f"gaps (nm): {least}, stated as (auto, auto)", layout.describe()
                )
                stated = _draw(pdk, least)
                self.assertEqual(layout.cell.fingerprint(), stated.cell.fingerprint())

    def test_gaps_that_fit_stay_as_stated(self) -> None:
        # At least 800 nm, which the picture fits in with every via's second
        # cut: what 800 draws.
        for name in _LEAST:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                wide = _draw(pdk, (at_least(800), at_least(800)))
                self.assertEqual(
                    wide.cell.fingerprint(), _draw(pdk, (800, 800)).cell.fingerprint()
                )

    def test_a_pinned_gap_stays_and_the_error_says_so(self) -> None:
        # The tail as near its tap as the rules let it, pinned: the room
        # that the routing needs there isn't the lowering's to give, so it
        # fails, and the error names the gap that the layout pins.
        pdk = pdks.load("gf180mcuD")
        error = _refused(self, pdk, (auto, 0))
        self.assertIn("tail to vss 475 nm (placed 160, pinned)", str(error))
        room = error.room
        assert room is not None
        self.assertFalse(room.widens)

    def test_lower_places_the_rows_again_for_authored_routing(self) -> None:
        # The picture's expansion, lowered as authored routing is, without
        # draw: the lowering places the rows again itself, where its solve
        # put them, and its pins and objects of the rows with them, whether
        # or not it widens frames, and says on which rows it drew; the rows
        # as they stood before are refused.
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (auto, auto))
        expansion = expand(
            _CASE.routing(), native, name="track", symmetry=_CASE.symmetry
        )
        args = (expansion.graph, native.pins, objects_of(native))
        drawn = apply_lowering(layout, *args, widen=False)
        moved = layout.native_rows
        assert moved is not None
        self.assertIs(drawn.native, moved)
        self.assertEqual(_gaps(moved), _AUTO["gf180mcuD"])
        with self.assertRaisesRegex(LayoutError, "before a lowering placed the rows"):
            apply_lowering(layout, *args)
        with self.assertRaisesRegex(LayoutError, "draw's rows aren't the layout's"):
            draw(layout, expansion, native)
        layout.finish()

    def test_nothing_drawn_after_the_rows_is_left_behind(self) -> None:
        # A shape drawn between place_rows and the routing would no longer
        # stand where the rows are, so the rows aren't placed again.
        pdk = pdks.load("gf180mcuD")
        layout, native = _placed(pdk, (auto, auto))
        layout.add("m4", Rect(30000, 0, 30500, 500), "x")
        expansion = expand(
            _CASE.routing(), native, name="track", symmetry=_CASE.symmetry
        )
        with self.assertRaisesRegex(LayoutError, "drawn before the routing"):
            draw(layout, expansion, native)

    def test_nothing_drawn_before_the_rows_is_left_behind(self) -> None:
        # Nor a shape drawn before place_rows, which stays where it is.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(_CASE.block(pdk), pdk)
        layout.add("m4", Rect(30000, 0, 30500, 500), "x")
        native = layout.place_rows(
            row("M1 | M1", name="upper", sd="down"),
            row("M5 M0 | M0 M5", name="tail", sd="down"),
            tap("vss", name="vss"),
        )
        self.assertEqual(native.stated, (auto, auto))
        expansion = expand(
            _CASE.routing(), native, name="track", symmetry=_CASE.symmetry
        )
        with self.assertRaisesRegex(LayoutError, "drawn before the routing"):
            draw(layout, expansion, native)


def _lowest(
    native: NativeRows, *relations: tuple[str, str, int], hold: bool = True
) -> Room | None:
    """The room that ``relations`` (b >= a + distance, of the rows' offset
    variables) need on ``native``'s rows, as the lowering finds it."""
    constraints = Constraints(
        5, {"$row." + r.declaration.name: r.offset for r in native.rows}
    )
    for a, b, distance in relations:
        constraints.add(a, b, distance, f"{b} at least {distance} nm above {a}")
    return least_gaps.lowest_room(
        constraints,
        len(constraints.added),
        lambda _: ([], []),
        lowered.rows_of(native),
        hold=hold,
    )


class FramesRoomTest(unittest.TestCase):
    def test_the_frames_span_reaches_down_to_their_lowest_envelope(self) -> None:
        # TOP's frames, aligned at their tops, on the rows' own relations:
        # the room's span, which it makes least, runs from the aligned rows
        # down to the lowest of the frames' envelopes where it puts their
        # rows, each frame's envelope below its lowest row's offset.
        loaded = pdks.load("gf180mcuD")
        case = frame_cases.CASES["top"]
        native = case.place(Layout(case.block(loaded), loaded))
        offsets = {"$row." + r.declaration.name: r.offset for r in native.rows}
        offsets.update({"$frame." + f.name: f.offset for f in native.frames})
        constraints = Constraints(5, offsets)
        found: list[dict[str, int]] = []
        least = Constraints.least

        def recorded(self: Constraints, *args: Any) -> dict[str, int]:
            values = least(self, *args)
            found.append(values)
            return values

        with mock.patch.object(Constraints, "least", recorded):
            room = least_gaps.lowest_room(
                constraints,
                len(constraints.added),
                lambda _: ([], []),
                lowered.rows_of(native),
            )
        assert room is not None and room.gaps is not None
        (values,) = found
        bottoms = []
        for f in native.frames:
            lowest = [r for r in native.rows if r.frame == f.name][-1]
            at = values["$row." + lowest.declaration.name]
            self.assertLess(f.envelope.y0, lowest.offset)
            bottoms.append(f.envelope.y0 - lowest.offset + at)
        self.assertEqual(values["$floor"], min(bottoms))


class LowestRoomTest(unittest.TestCase):
    """The room's solve on TRACK's rows, on relations of the rows' offsets
    alone: upper's offset 1000 nm above vss's, more than placed."""

    def native(self, gaps: Sequence[Gap]) -> NativeRows:
        return _placed(pdks.load("gf180mcuD"), gaps)[1]

    def test_a_free_gap_takes_the_room_that_a_pinned_one_would(self) -> None:
        # Upper 1000 nm further above vss: held, the pinned gap between
        # upper and tail stays, and the free one below takes the room;
        # free, the room goes where each row is as low as it can be from
        # the bottom up, to the upper gap, which the layout pins.
        native = self.native((0, auto))
        upper, _, vss = native.rows
        need = upper.offset - vss.offset + 1000
        held = _lowest(native, ("$row.vss", "$row.upper", need))
        assert held is not None and held.gaps is not None
        self.assertEqual([g.least - g.placed for g in held.gaps], [0, 1000])
        self.assertTrue(held.widens)
        free = _lowest(native, ("$row.vss", "$row.upper", need), hold=False)
        assert free is not None and free.gaps is not None
        self.assertEqual([g.least - g.placed for g in free.gaps], [1000, 0])
        self.assertFalse(free.widens)

    def test_the_span_is_the_least_before_each_row(self) -> None:
        # upper + tail 2000 nm more than placed, as a sum (a reflection's
        # kind of relation, which the metric solve decides): the least span
        # lifts both rows 1000 nm, the lower gap taking it; tail as low as
        # it can be first would lift upper 2000 nm.
        native = self.native((auto, auto))
        upper, tail, _ = native.rows
        constraints = Constraints(
            5, {"$row." + r.declaration.name: r.offset for r in native.rows}
        )
        for point, offset in (("a", "$row.upper"), ("b", "$row.tail")):
            constraints.equal(offset, point, f"{point} with {offset}")
        constraints.reflected(
            "a", "b", upper.offset + tail.offset + 2000, "upper and tail", ()
        )
        room = least_gaps.lowest_room(
            constraints,
            len(constraints.added),
            lambda _: ([], []),
            lowered.rows_of(native),
        )
        assert room is not None and room.gaps is not None
        self.assertEqual([g.least - g.placed for g in room.gaps], [0, 1000])

    def test_a_room_that_no_gaps_give_names_its_conflict(self) -> None:
        # Relations that no gaps meet, with a reflection's, which the metric
        # solve decides: the room names some that can't hold, narrowed.
        native = self.native((auto, auto))
        constraints = Constraints(
            5, {"$row." + r.declaration.name: r.offset for r in native.rows}
        )
        constraints.add("$zero", "a", 100, "a after the origin")
        constraints.add("$zero", "b", 0, "b after the origin")
        constraints.reflected("a", "b", 50, "a + b", ())
        room = least_gaps.lowest_room(
            constraints,
            len(constraints.added),
            lambda _: ([], []),
            lowered.rows_of(native),
        )
        assert room is not None
        self.assertIsNone(room.gaps)
        assert room.conflict is not None
        self.assertEqual(
            sorted(row.reason for row in room.conflict.rows),
            ["a + b", "a after the origin", "b after the origin"],
        )

    def test_a_room_that_the_box_decides_gives_no_gaps(self) -> None:
        # A row's or frame's offset less t is 31000 or 35000 grid units, and
        # y is t times 75000, or 2^16 by sixteen reflections, each point the
        # image of the origin about the one before it: y within the box
        # holds t to -28633 or -32768 at least, so that the offset's least,
        # 2367 or 2232 units (within upper's latch-up reach of vss, 4056),
        # is the box's, at which y stands beyond half of it, where nothing
        # anchors it, and a drawing at those gaps finds y unanchored.
        # Whether a point within half the box holds the room's values tells
        # the two apart.
        def times(constraints: Constraints) -> None:
            constraints.summed((("y", 1), ("t", -75000)), 0, "y = 75000 t")

        def reflected(constraints: Constraints) -> None:
            for k in range(16):
                before = f"x{k}" if k else "t"
                after = f"x{k + 1}" if k < 15 else "y"
                constraints.reflected_about(
                    after, "$zero", before, f"{after} = 2 {before}"
                )

        for native in (self.native((auto, auto)), _framed()):
            framed = bool(native.frames)
            moved = "$frame.other" if framed else "$row.upper"
            for factor, apart in ((times, 31000), (reflected, 35000)):
                with self.subTest(framed=framed, factor=factor.__name__):
                    constraints = Constraints(
                        5,
                        {
                            **{
                                "$row." + r.declaration.name: r.offset
                                for r in native.rows
                            },
                            **{"$frame." + f.name: f.offset for f in native.frames},
                        },
                    )
                    constraints.summed(
                        ((moved, 1), ("t", -1)), apart * 5, "offset less t"
                    )
                    factor(constraints)
                    room = least_gaps.lowest_room(
                        constraints,
                        len(constraints.added),
                        lambda _: ([], []),
                        lowered.rows_of(native),
                    )
                    assert room is not None
                    self.assertIsNone(room.gaps)
                    self.assertIsNone(room.conflict)
                    where = "the rows and the frames" if framed else "the rows"
                    self.assertEqual(
                        room.describe(),
                        f"The room between {where} could not be determined "
                        "because its least gaps depend on the metric solver's "
                        "box: at them, some coordinates stand only beyond half "
                        "of it, where nothing anchors them. No gaps are "
                        "recommended.",
                    )

    def test_a_room_of_differences_needs_a_witness_too(self) -> None:
        # Upper 100 nm higher than placed, and bad.y at least half the box
        # and a grid step, $top above it: only differences, whose least
        # values hold every relation at once, but with bad.y beyond half
        # the box, where nothing in a layout stands, so that a drawing at
        # the room's gaps finds bad.y and $top unanchored. Without bad.y,
        # the least values are the witness, and the room is the gaps.
        native = self.native((auto, auto))
        pins = {"$row." + r.declaration.name: r.offset for r in native.rows}
        for far in (False, True):
            with self.subTest(far=far):
                constraints = Constraints(5, pins)
                constraints.add(
                    "$zero", "$row.upper", pins["$row.upper"] + 100, "more room"
                )
                if far:
                    constraints.add(
                        "$zero", "bad.y", (_cpsat.BOX // 2 + 1) * 5, "bad.y far up"
                    )
                    constraints.add("bad.y", "$top", 0, "bad.y within the top")
                room = least_gaps.lowest_room(
                    constraints,
                    len(constraints.added),
                    lambda _: ([], []),
                    lowered.rows_of(native),
                )
                assert room is not None
                if far:
                    self.assertIsNone(room.gaps)
                    self.assertIn("depend on the metric solver's box", room.describe())
                else:
                    assert room.gaps is not None
                    self.assertEqual([g.least for g in room.gaps], [340, 160])

    def test_a_room_whose_solve_is_unanchored_says_so(self) -> None:
        # A row's or frame's offset at least half the box and a grid step:
        # the room's own solve puts it beyond half the box, unanchored,
        # which says nothing of whether some gaps would let the relations
        # hold. A sum puts them in a metric solve.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(segment_cases.prepare(pdk, "bend").block, pdk)
        plain = layout.place_rows(
            resistors("R0", name="upper"), resistors("R1", name="lower")
        )
        for native, unanchored in (
            (plain, "['$row.upper']"),
            (_framed(), "['$frame.other', '$width']"),
        ):
            framed = bool(native.frames)
            moved = "$frame.other" if framed else "$row.upper"
            with self.subTest(framed=framed):
                constraints = Constraints(
                    5,
                    {
                        **{"$row." + r.declaration.name: r.offset for r in native.rows},
                        **{"$frame." + f.name: f.offset for f in native.frames},
                    },
                )
                constraints.add(
                    "$zero", moved, (_cpsat.BOX // 2 + 1) * 5, "far from the origin"
                )
                constraints.summed((("z", 1),), 0, "z at the origin")
                room = least_gaps.lowest_room(
                    constraints,
                    len(constraints.added),
                    lambda _: ([], []),
                    lowered.rows_of(native),
                )
                assert room is not None
                self.assertIsNone(room.gaps)
                self.assertIsNone(room.conflict)
                where = "the rows and the frames" if framed else "the rows"
                self.assertEqual(
                    room.describe(),
                    f"The room between {where} could not be determined because "
                    f"its solve is unanchored: nothing anchors {unanchored}. No "
                    "gaps are recommended.",
                )


if __name__ == "__main__":
    unittest.main()
