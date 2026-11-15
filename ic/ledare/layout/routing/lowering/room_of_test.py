"""Tests the room of a failed lowering, a request of its own
(`passes.room_of`; decisions/authored_routing.md, "A lowering that can't
hold on native rows says what room between them it needs"): the lowering's
passes raise their error with plain values, the conflict and what the
room's request reads of the failure (its orders and its crossings), and no
room; from those the room builds the failed lowering's constraints again
without a solve, when it is asked for, from copies of `lower`'s arguments
(`lowered.request_of`), and is the room that `lower`'s error reports, the
least gaps at which the routing holds; a fault in building it is said after
the conflict. And a conflict whose text can't be written, which ends the
room's search, its builds and its entries, a refusal in its words."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from unittest import mock

from ic.ledare import units
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    auto,
    frame,
    order,
    row,
    single_cuts,
    tap,
)
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.graph import AccessBound
from ic.ledare.layout.routing.lowered import objects_of, rows_of
from ic.ledare.layout.routing.lowering import _cpsat, assembly, least_gaps, passes
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.metric import (
    Conflict,
    ConstraintError,
    IntegerMetric,
    Room,
    Unwritable,
)
from ic.ledare.layout.routing.lowering.open_orders import stated_orders
from ic.ledare.layout.routing.lowering.request import RoomRequest
from ic.ledare.layout.routing.lowering.results import Edge
from ic.ledare.layout.routing.lowering.rows import Rows
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Netlist, ground, inout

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
    native = layout.place_rows(
        row("M1", name="upper", sd="down"),
        row("M2", name="lower", sd="up"),
        tap("vss", name="vss"),
        gaps=list(gaps),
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
    def test_the_lowerings_error_carries_plain_values_and_no_room(self) -> None:
        # The passes' error: its conflict, the orders that it stated of
        # those that a picture leaves open (none here) and the crossings
        # that its discovery found (none), and no room, which is the
        # caller's (`lower`).
        layout, native = _placed()
        with self.assertRaises(ConstraintError) as raised:
            passes._lower_cut_choices(
                lowered.request_of(
                    layout.snapshot(),
                    GRAPH,
                    PINS,
                    objects_of(native),
                ),
                GRAPH,
                PINS,
                objects_of(native),
                tech=layout.tech,
            )
        error = raised.exception
        self.assertIsNotNone(error.conflict)
        self.assertIsNone(error.room)
        self.assertEqual((error.orders, error.crossings), ((), frozenset()))

    def test_the_room_is_built_again_from_the_error_without_a_solve(self) -> None:
        # `lower`'s error reports the room that the request of the failed
        # lowering with its error's orders and crossings finds, whose
        # constraints are built again with no metric model and no call of
        # the solver.
        layout, native, error = _failed()
        objects = objects_of(native)
        request = lowered.request_of(
            layout.snapshot(), GRAPH, PINS, objects, widen=False
        )
        assert error.conflict is not None and error.crossings is not None
        unsolved = AssertionError("the room's constraints are built with a solve")
        with (
            mock.patch.object(IntegerMetric, "__init__", side_effect=unsolved),
            mock.patch.object(_cpsat, "solve", side_effect=unsolved),
            mock.patch.object(_cpsat, "minimize", side_effect=unsolved),
            mock.patch.object(_cpsat, "narrow", side_effect=unsolved),
        ):
            made = passes._room_made(
                request,
                GRAPH,
                PINS,
                objects,
                error.orders,
                error.crossings,
                (),
                tech=layout.tech,
            )
        self.assertIsNotNone(made)
        room = passes.room_of(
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
        request = lowered.request_of(snapshot, GRAPH, PINS, objects_of(native))
        given = passes.room_of(
            RoomRequest(request, error.conflict, error.orders, error.crossings)
        )
        self.assertIsNotNone(given)
        pins.clear()
        objects.clear()
        self.assertEqual(error.room, given)

    def test_a_fault_in_the_rebuild_is_said_after_the_conflict(self) -> None:
        # A fault in building the room's constraints, other than a
        # LayoutError or a limit on the work, is no fault of `lower`'s,
        # which builds them only when the room is asked for: the message
        # says it after the conflict, as a fault in the room's solve.
        layout, native = _placed()
        fault = RuntimeError("a fault")
        with mock.patch.object(passes, "_single_room", side_effect=fault):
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
            "couldn't be found: RuntimeError: a fault",
        )
        self.assertIsNone(raised.exception.room)

    def test_the_room_holds_the_orders_that_the_layout_states(self) -> None:
        # The track held between the rows by the layout's statements, in
        # place of the graph's order, fails as the graph's order does, and
        # its room is the same: the room holds the orders that the layout
        # states as the draw pass holds them (`held_as_drawn`), here on
        # their own, as no completed order holds them, though the room's
        # build stops before the completion (decisions/
        # authored_routing.md, "A lowering that can't hold on native rows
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
        # no gaps would do. The room of the rows built again as the draw pass
        # builds them, with the completed order, is the same (`_built`).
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
        request = lowered.request_of(
            layout.snapshot(), HELD, HELD_PINS, objects_of(native), widen=False
        )
        stated, _ = stated_orders(request, HELD, request.objects or {})
        made = passes._built(
            request,
            core.Graph(
                stated.nodes,
                stated.segments,
                (*stated.orders, *completed),
                widths=stated.widths,
            ),
            HELD_PINS,
            request.objects,
            (),
            frozenset(),
            tech=layout.tech,
        )
        assert made is not None and request.placed.native_rows is not None
        built = least_gaps.lowest_room(*made, request.placed.native_rows)
        assert built is not None and built.gaps is not None
        self.assertEqual(tuple(g.least for g in built.gaps), gaps)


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
    native = layout.place_rows(
        row("M1", name=upper, sd="down"),
        row("M2", name="lower", sd="up"),
        tap("vss", name="vss"),
        gaps=[auto, auto],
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
        passes.first(request)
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
        self.assertIsNone(passes.room_of(of_named))
        self.assertIsNone(passes.room_of(of_y))


# A chain of relations that can't hold, each of them needed: v0 at least 1 nm;
# each next v at least K / (K + 1) of the one before, (K + 1) v[i + 1] = K
# v[i] + s[i] with s[i] at least 0; and v35 at most 0. The sum that cancels
# every variable takes v0's row K^35 times, link i's K^(34 - i) (K + 1)^i,
# s[i]'s as link i's and v35's (K + 1)^35: it says 0 >= K^35 nm, as v0's row
# alone is bound by more than 0. That excess, 10^315 nm, is past 1000 (2^1024
# - 2^970) nm, the least length whose um a float can't hold
# (conflict_test.py's `past`), so its text can't be written.
K, LINKS = 10**9, 35
EXCESS = K**LINKS
UNWRITABLE = (
    "a conflict's factors add up to an excess past a float's range in um, in "
    "which its text says it"
)


def _chained(constraints: Constraints) -> Constraints:
    """``constraints`` with the chain (`K`, `LINKS`), on a grid of 1 nm."""
    constraints.add("$zero", "v0", 1, "v0 at least 1 nm")
    for i in range(LINKS):
        constraints.add("$zero", f"s{i}", 0, f"s{i} at least 0")
        constraints.summed(
            ((f"v{i + 1}", K + 1), (f"v{i}", -K), (f"s{i}", -1)), 0, f"link {i}"
        )
    constraints.add(f"v{LINKS}", "$zero", 0, f"v{LINKS} at most 0")
    return constraints


def _held(placed: Rows) -> Constraints:
    """The chain on a grid of 1 nm, with ``placed``'s rows and frames
    pinned where they stand, as a lowering's constraints pin them."""
    pinned = {f"$row.{r.name}": r.offset for r in placed.rows}
    pinned |= {f"$frame.{f.name}": f.offset for f in placed.frames}
    return _chained(Constraints(1, pinned))


def _unbounded(_: Constraints) -> tuple[list[Edge], list[AccessBound]]:
    """No accesses' bounds."""
    return [], []


def _searched(placed: Rows) -> Room | None:
    """The room's search (`lowest_room`) of the chain on ``placed``."""
    constraints = _held(placed)
    return least_gaps.lowest_room(
        constraints, len(constraints.added), _unbounded, placed
    )


def _framed() -> Rows:
    """M1 and its tap in a frame left of M2 and its, on gf180mcuD, the gap
    between the frames auto, as the lowering reads them."""
    pdk = pdks.load("gf180mcuD")
    device = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", device, d="y", g="y", s="vss", b="vss")
    block = netlist.build("rows", [inout("x"), inout("y"), ground("vss")])
    layout = Layout(block, pdk)
    native = layout.place_frames(
        frame("one", row("M1", name="left", sd="down"), tap("vss", name="lt")),
        frame("two", row("M2", name="right", sd="down"), tap("vss", name="rt")),
        gaps=[auto],
        align="top",
    )
    return rows_of(native)


# The refusal of the chain's conflict, as its error's making raises it
# (`ConstraintError.of`), which `test_the_chains_conflict_cant_be_written`
# holds the chain's to.
REFUSED = Unwritable(UNWRITABLE)


class UnwritableTest(unittest.TestCase):
    """A conflict whose text can't be written, refused where its error is
    made (`metric.Unwritable`), ends the lowering where it is met, as the
    bare OverflowError of its text did before (proposals/
    lowering_in_rust.md, "Exactness"): no handler that goes on from a
    refusal goes on from it, and the lowering's entries raise it as the
    LayoutError in its words, the refusal that a request's result holds
    (lower_test.py); least_gaps_tests.rs and passes_tests.rs hold the Rust
    to the same."""

    def test_the_chains_conflict_cant_be_written(self) -> None:
        constraints = _chained(Constraints(1, {}))
        constraints.check_differences()
        conflict = constraints._metric().conflict()
        self.assertEqual(len(conflict.rows), 2 * LINKS + 2)
        self.assertEqual(conflict.excess, EXCESS)
        self.assertGreaterEqual(EXCESS, 1000 * (2**1024 - 2**970))
        self.assertEqual(conflict.unwritable(), UNWRITABLE)
        with self.assertRaises(Unwritable) as raised:
            ConstraintError.of(conflict)
        self.assertEqual(raised.exception.args, REFUSED.args)

    def test_the_rooms_search_ends_at_it(self) -> None:
        # Of rows stacked and of frames side by side, the search's solve
        # meets it, which the search doesn't go on from (`lowest_room`'s and
        # `_frames_room`'s `except` clauses), where a refusal of the solve's
        # gives no room. Without the check, the conflict's text raises the
        # bare OverflowError that it raised before, which the search didn't
        # catch either.
        stacked = rows_of(_placed()[1])
        for name, placed in (("stacked", stacked), ("framed", _framed())):
            with self.subTest(name):
                with self.assertRaises(Unwritable) as raised:
                    _searched(placed)
                self.assertEqual(str(raised.exception), UNWRITABLE)
        with (
            mock.patch.object(Conflict, "unwritable", return_value=""),
            self.assertRaises(OverflowError),
        ):
            _searched(stacked)

    def test_the_rooms_builds_end_at_it(self) -> None:
        # Each build that a room's request makes, which gives no room where
        # a lowering refuses the request, ends at it: the crossings that
        # the decide pass's discovery finds, whose single-cut pass solves
        # (`_discovery_crossings`), and the builds without a solve, which
        # can't meet it (`test_the_room_is_built_again_...` above), but
        # raise it again all the same, as they raise a work limit (`_build`,
        # `_single_room`).
        layout, native = _placed()
        request = lowered.request_of(layout.snapshot(), GRAPH, PINS, objects_of(native))
        with mock.patch.object(passes, "_choices_of", side_effect=REFUSED):
            with self.assertRaises(Unwritable):
                passes._discovery_crossings(
                    request, GRAPH, PINS, request.objects, (), tech=layout.tech
                )
        with mock.patch.object(assembly, "lower", side_effect=REFUSED):
            with self.assertRaises(Unwritable):
                passes._build(
                    request,
                    GRAPH,
                    PINS,
                    request.objects,
                    (),
                    frozenset(),
                    tech=layout.tech,
                )
            with self.assertRaises(Unwritable):
                passes._single_room(
                    request,
                    GRAPH,
                    PINS,
                    request.objects,
                    (),
                    frozenset(),
                    tech=layout.tech,
                )

    def test_the_entries_raise_it_as_the_refusal_in_its_words(self) -> None:
        # The room of a failed lowering and the room that its request needs,
        # each of whose search meets it: the LayoutError in its words, of the
        # class that a request's result holds and its caller reads; and
        # `lower`'s error, whose room is found when it is asked for, says
        # after its conflict that the room couldn't be found, for that
        # refusal, as for any other failure of the room's request.
        layout, native, error = _failed()
        assert error.conflict is not None and error.crossings is not None
        request = lowered.request_of(
            layout.snapshot(), GRAPH, PINS, objects_of(native), widen=False
        )
        room = RoomRequest(request, error.conflict, error.orders, error.crossings)
        with (
            mock.patch.object(passes, "reported", side_effect=REFUSED),
            mock.patch.object(passes, "lowest_room", side_effect=REFUSED),
        ):
            with self.assertRaises(LayoutError) as of_room:
                passes.room_of(room)
            with self.assertRaises(LayoutError) as needed:
                passes.needed_room(request)
            with self.assertRaises(ConstraintError) as raised:
                lowered.lower(
                    layout.snapshot(),
                    GRAPH,
                    PINS,
                    objects_of(native),
                    widen=False,
                )
            text = str(raised.exception)
        for refused in (of_room.exception, needed.exception):
            self.assertIs(type(refused), LayoutError)
            self.assertEqual(str(refused), UNWRITABLE)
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
