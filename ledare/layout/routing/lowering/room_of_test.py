"""Tests the room of a failed lowering, a request of its own
(`lowered.room_of`; decisions/routing.md, "A lowering that can't
hold on native rows says what room between them it needs"): the room that
the failed lowering's error, its conflict, orders and crossings, gives the
room's request is the room that `lower`'s error reports, found when it is
asked for from copies of `lower`'s arguments (`lowered.request_of`), the
least gaps at which the routing holds; a fault in finding it is said after
the conflict, as the refusal of a conflict whose text can't be written is;
and the room's request is handed to the program as the failed lowering's
were, so at its limits.
The passes' error and the room's builds are held by the crates' tests
(passes_tests.rs, least_gaps_tests.rs)."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from unittest import mock

from ledare import units
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    order,
    single_cuts,
)
from ledare.layout.routing import graph as core
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import objects_of
from ledare.layout.routing.lowering import (
    lowering_pb2,
    messages,
)
from ledare.layout.routing.lowering.metric import (
    ConstraintError,
)
from ledare.layout.routing.lowering.request import RoomRequest
from ledare.layout.routing.lowering.results import Limits
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.stick.cases import case_drawing
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, ground, inout

# x's m2 track w, 4 um wide, between two pins beyond the rows, which an
# order holds between the upper row and the lower, whose gap the rows pin
# at its least: too narrow for it.
GRAPH = core.Graph(
    (core.Pin("w0", "w0"), core.Pin("w1", "w1")),
    (core.Segment("w", "m2", "w0", "w1", "right"),),
    orders=(SpatialOrder("top_to_bottom", ("row.upper", "w", "row.lower")),),
    widths=(core.Width("wide", ("x",), 4000, ("m2",)),),
)
PINS = {
    "w0": Shape("m2", Rect(-12000, -8000, -8000, 12000), "x"),
    "w1": Shape("m2", Rect(8000, -8000, 12000, 12000), "x"),
}

# GRAPH without its order, which the layout states in its place (`order`):
# w below the upper row and above the lower.
UNORDERED = core.Graph(GRAPH.nodes, GRAPH.segments, widths=GRAPH.widths)
STATED = (
    order("w", "row.upper", "below"),
    order("w", "row.lower", "above"),
)


# x's m2 wire w from a's pin to the via n on n0's larger pad, 4 um to its
# right, and y's via v at v0, above w's run but left of n's pad, which the
# layout states w below on m2: the completion holds the pair so, by its own
# relation, which keeps w's own shapes below v and not its end's pads; and
# x's m3 track wide, 3 um wide, which an order holds between the upper row
# and the lower, too narrow for it at their least. Neither keeps a second
# cut.
HELD = core.Graph(
    (
        core.Pin("a", "a"),
        core.Pin("n0", "n0"),
        core.Via("n", "m1", "m2", "n0"),
        core.Pin("v0", "v0"),
        core.Via("v", "m1", "m2", "v0"),
        core.Pin("wide0", "wide0"),
        core.Pin("wide1", "wide1"),
    ),
    (
        core.Segment("w", "m2", "a", "n", "right"),
        core.Segment("wide", "m3", "wide0", "wide1", "right"),
    ),
    orders=(SpatialOrder("top_to_bottom", ("row.upper", "wide", "row.lower")),),
    widths=(core.Width("wide", ("x",), 3000, ("m3",)),),
)
HELD_PINS = {
    "a": Shape("m2", Rect(-2500, -10080, -1500, -9920), "x"),
    "n0": Shape("m2", Rect(3500, -10500, 4500, -9500), "x"),
    "v0": Shape("m2", Rect(-160, -9860, 160, -9540), "y"),
    "wide0": Shape("m3", Rect(-12000, -8000, -8000, 12000), "x"),
    "wide1": Shape("m3", Rect(8000, -8000, 12000, 12000), "x"),
}
HELD_STATED = (
    single_cuts(("x", "y"), why="the test's subject is the room, not the cuts"),
    order("w", "v", "below", layers="m2"),
)


def _placed(
    gaps: Sequence[int] = (0, 0), pdk_name: str = "gf180mcuD"
) -> tuple[Layout, NativeRows]:
    """M1 above M2, each a diode of two fingers, and vss's tap, on
    ``pdk_name``, every gap pinned at ``gaps``, at its least by default."""
    pdk = pdks.load(pdk_name)
    core_class = pdk.device_class("core")
    device = core_class.nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", device, d="y", g="y", s="vss", b="vss")
    block = netlist.build("rows", [inout("x"), inout("y"), ground("vss")])
    layout = Layout(block, pdk)
    native = layout.place_declarations(
        case_drawing.declarations(
            case_drawing.transistors("upper", "M1", sd="down"),
            case_drawing.transistors("lower", "M2", sd="up"),
            case_drawing.taps("vss", "vss"),
            gaps=gaps,
        )
    )
    return layout, native


def _failed() -> tuple[Layout, NativeRows, ConstraintError]:
    """The rows at their least and `lower`'s error there."""
    layout, native = _placed()
    try:
        lowered.lower(
            layout.snapshot(),
            GRAPH,
            PINS,
            objects_of(native),
            widen=False,
        )
    except ConstraintError as error:
        return layout, native, error
    raise AssertionError("the track fits between the rows at their least")


class RoomOfTest(unittest.TestCase):
    def test_a_room_is_asked_by_the_runner_that_its_lowering_was(self) -> None:
        # The track between the rows at their least, which fails there: its
        # first request, then its room's, made when the room is asked for,
        # are each handed to the program by the runner that the lowering was
        # given (`lowered.lower_with`), so that a room is found at the
        # limits that its lowering's runner gives, and the error names the limits
        # that the first request's result named, a build's here, 10 units
        # and 100,000 conflicts a solve and 110 a metric. A room's request
        # handed to the program by `result_of` whatever the lowering's
        # runner would be missing from the runner's.
        layout, native = _placed()
        asked: list[str] = []

        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            asked.append(request.WhichOneof("request") or "")
            return lowered.result_of(request)

        with self.assertRaises(ConstraintError) as failed:
            lowered.lower_with(
                layout.snapshot(),
                GRAPH,
                PINS,
                objects_of(native),
                widen=False,
                run=run,
            )
        self.assertEqual(asked, ["first"])
        self.assertIsNotNone(failed.exception.room)
        self.assertEqual(asked, ["first", "room"])
        self.assertEqual(
            lowered.limits_of(failed.exception), Limits(10.0, 100_000, 110.0)
        )

    def test_the_errors_room_is_its_room_requests(self) -> None:
        # `lower`'s error reports the room that the request of the failed
        # lowering with its error's orders and crossings finds. That its
        # constraints are built again with no solve is the crate `passes`'
        # test's (`a_rooms_constraints_are_built_again_without_a_solve`).
        layout, native, error = _failed()
        request = lowered.request_of(
            layout.snapshot(), GRAPH, PINS, objects_of(native), widen=False
        )
        assert error.conflict is not None and error.crossings is not None
        room = lowered.room_of(
            RoomRequest(request, error.conflict, error.orders, error.crossings)
        )
        self.assertEqual(room, error.room)

    def test_the_rows_at_the_rooms_gaps_hold_the_track_and_no_nearer(
        self,
    ) -> None:
        # The room is the least: the rows pinned at its gaps, the track
        # holds, which needs the upper row and the lower further apart and
        # the lower and the tap no further; a grid step nearer, it can't.
        # Neither of those lowerings reads the room.
        layout, _, error = _failed()
        room = error.room
        assert room is not None and room.gaps is not None
        between, below = room.gaps
        self.assertGreater(between.least, between.placed)
        self.assertEqual(below.least, below.placed)
        grid = layout.tech.grid
        for gaps, holds in (
            ((between.least, below.least), True),
            ((between.least - grid, below.least), False),
        ):
            with self.subTest(gaps=gaps):
                at, native = _placed(gaps)
                lowering = (
                    at.snapshot(),
                    GRAPH,
                    PINS,
                    objects_of(native),
                )
                if holds:
                    lowered.lower(*lowering, widen=False)
                else:
                    with self.assertRaises(ConstraintError):
                        lowered.lower(*lowering, widen=False)

    def test_the_room_holds_whatever_becomes_of_lowers_arguments(self) -> None:
        # The room is built when it is asked for, from copies of what
        # `lower` was given: a caller that clears or reuses its mappings
        # after the error gets the same room. The objects' records hold
        # their layers as tuples, which no caller changes.
        layout, native = _placed()
        snapshot = layout.snapshot()
        pins, objects = dict(PINS), objects_of(native)
        with self.assertRaises(ConstraintError) as raised:
            lowered.lower(snapshot, GRAPH, pins, objects, widen=False)
        error = raised.exception
        assert error.conflict is not None and error.crossings is not None
        with self.assertRaises(ConstraintError) as expected:
            lowered.lower(snapshot, GRAPH, dict(PINS), objects_of(native), widen=False)
        given = expected.exception.room
        self.assertIsNotNone(given)
        pins.clear()
        objects.clear()
        self.assertEqual(error.room, given)

    def test_the_room_holds_the_orders_that_the_layout_states(self) -> None:
        # The track held between the rows by the layout's statements, in
        # place of the graph's order, fails as the graph's order does, and
        # its room is the same: the room holds the orders that the layout
        # states as the draw pass holds them (`held_as_drawn`), here on
        # their own, as no completed order holds them, though the room's
        # build stops before the completion (decisions/
        # routing.md, "A lowering that can't hold on native rows
        # says what room between them it needs"). Without them, the room
        # said that no gaps would do.
        _, _, by_graph = _failed()
        layout, native = _placed()
        layout.state(*STATED)
        with self.assertRaises(ConstraintError) as raised:
            lowered.lower(
                layout.snapshot(), UNORDERED, PINS, objects_of(native), widen=False
            )
        room, expected = raised.exception.room, by_graph.room
        assert room is not None and expected is not None
        self.assertEqual(room.gaps, expected.gaps)
        assert room.gaps is not None
        between = room.gaps[0]
        self.assertGreater(between.least, between.placed)

    def test_the_room_holds_a_stated_order_as_the_draw_pass_holds_it(self) -> None:
        # The order that the layout states between w and v, which the
        # completion holds by its own relation of the same pair, side and
        # layers, as the draw pass does too (`held_as_drawn`), keeping w's
        # own shapes below v and not n's larger pad, which stands right of
        # v: the room holds it so, and is the gaps at which the rows hold the
        # track, which draws there (2750 and 135 nm on sky130A). Held as the
        # stated order alone, its end's pads below v too, the room said that
        # no gaps would do.
        layout, native = _placed(pdk_name="sky130A")
        layout.state(*HELD_STATED)
        with self.assertRaises(ConstraintError) as raised:
            lowered.lower(
                layout.snapshot(), HELD, HELD_PINS, objects_of(native), widen=False
            )
        room = raised.exception.room
        assert room is not None and room.gaps is not None
        gaps = tuple(g.least for g in room.gaps)
        self.assertGreater(gaps[0], room.gaps[0].placed)
        at, placed = _placed(gaps, "sky130A")
        at.state(*HELD_STATED)
        drawn = lowered.lower(
            at.snapshot(), HELD, HELD_PINS, objects_of(placed), widen=False
        )
        completed = tuple(o for o in drawn.orders if set(o.items) == {"w", "v"})
        self.assertEqual([o.own for o in completed], [True])


def _crossed(upper: str) -> tuple[ConstraintError, RoomRequest]:
    """The first request's error where an order stands the lower row's bound
    above the upper row's, named ``upper``, every gap free, and the room's
    request of it: the rows' order, which the lowering keeps, rules it out,
    a conflict of the rows' offsets alone."""
    pdk = pdks.load("gf180mcuD")
    device = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", device, d="y", g="y", s="vss", b="vss")
    block = netlist.build("rows", [inout("x"), inout("y"), ground("vss")])
    layout = Layout(block, pdk)
    native = layout.place_declarations(
        case_drawing.declarations(
            case_drawing.transistors(upper, "M1", sd="down"),
            case_drawing.transistors("lower", "M2", sd="up"),
            case_drawing.taps("vss", "vss"),
            gaps=[case_drawing.least(), case_drawing.least()],
        )
    )
    graph = core.Graph(
        GRAPH.nodes,
        GRAPH.segments,
        orders=(
            SpatialOrder(
                "top_to_bottom", ("row.lower", "row." + upper), name="crossed"
            ),
        ),
    )
    request = lowered.request_of(layout.snapshot(), graph, PINS, objects_of(native))
    try:
        lowered.first(request)
    except ConstraintError as error:
        assert error.conflict is not None
        return error, RoomRequest(request, error.conflict, error.orders, frozenset())
    raise AssertionError("the order holds")


class RowNamedYTest(unittest.TestCase):
    def test_a_row_named_y_is_no_coordinate_to_the_room(self) -> None:
        # A conflict of the rows' offsets alone relates nothing across the
        # rows by a coordinate, whatever the rows are named, so its room's
        # request finds no room: of a row named y, whose offset ($row.y)
        # the variables' names once read as a y and found a room for, as of
        # a row named otherwise. The conflicts are the same but for the
        # row's name.
        (named, of_named), (y, of_y) = _crossed("upper"), _crossed("y")
        assert y.conflict is not None
        self.assertIn(("$row.y", 1), [t for r in y.conflict.rows for t in r.terms])
        self.assertEqual(str(y), str(named).replace("upper", "y"))
        self.assertIsNone(lowered.room_of(of_named))
        self.assertIsNone(lowered.room_of(of_y))


# The refusal of a conflict whose text can't be written (metric.py's
# `Conflict.unwritable`).
UNWRITABLE = (
    "a conflict's factors add up to an excess past a float's range in um, in "
    "which its text says it"
)


class UnwritableTest(unittest.TestCase):
    """A conflict whose text can't be written, refused where its error is
    made (`metric.Unwritable`), ends the lowering where it is met
    (proposals/done/lowering_in_rust.md, "Exactness"), which
    least_gaps_tests.rs and passes_tests.rs hold; the caller's side says so
    of a room."""

    def test_the_entries_raise_it_as_the_refusal_in_its_words(self) -> None:
        # `lower`'s error, whose room is found when it is asked for, says
        # after its conflict that the room couldn't be found, for the
        # refusal of a conflict that can't be written, the LayoutError in its
        # words, which the program's result of the room's request holds, as
        # for any other failure of the room's request. That the room's search
        # meets it is the crates' tests' (least_gaps_tests.rs,
        # passes_tests.rs).
        layout, native, error = _failed()
        assert error.conflict is not None
        program = lowered.result_of

        def refusing(
            given: lowering_pb2.LoweringRequest,
        ) -> lowering_pb2.Result:
            if given.WhichOneof("request") == "room":
                return lowering_pb2.Result(
                    failure=messages.failure_of(LayoutError(UNWRITABLE)),
                    limits=messages.message_of(Limits(10.0, 100_000, 110.0)),
                )
            return program(given)

        with mock.patch.object(lowered, "result_of", refusing):
            with self.assertRaises(ConstraintError) as raised:
                lowered.lower(
                    layout.snapshot(),
                    GRAPH,
                    PINS,
                    objects_of(native),
                    widen=False,
                )
            text = str(raised.exception)
        conflict = raised.exception.conflict
        assert conflict is not None
        self.assertEqual(
            text,
            f"{conflict.describe()}\nThe room between the rows that they need "
            f"couldn't be found: LayoutError: {UNWRITABLE}",
        )
        self.assertIsNone(raised.exception.room)


if __name__ == "__main__":
    unittest.main()
