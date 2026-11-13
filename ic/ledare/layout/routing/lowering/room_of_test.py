"""Tests the room of a failed lowering, a request of its own
(`passes.room_of`; decisions/authored_routing.md, "A lowering that can't
hold on native rows says what room between them it needs"): the lowering's
passes raise their error with plain values, the conflict and what the
room's request reads of the failure (its orders and its crossings), and no
room; from those the room builds the failed lowering's constraints again
without a solve, when it is asked for, from copies of `lower`'s arguments
(`lowered.request_of`), and is the room that `lower`'s error reports, the
least gaps at which the routing holds; a fault in building it is said after
the conflict."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from unittest import mock

from ic.ledare import units
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowering import _cpsat, passes
from ic.ledare.layout.routing.lowering.metric import ConstraintError, IntegerMetric
from ic.ledare.layout.routing.lowering.request import RoomRequest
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


def _placed(gaps: Sequence[int] = (0, 0)) -> tuple[Layout, NativeRows]:
    """M1 above M2, each a diode of two fingers, and vss's tap, on
    gf180mcuD, every gap pinned at ``gaps``, at its least by default."""
    pdk = pdks.load("gf180mcuD")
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
            native.objects,
            native.object_layers,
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
                    native.objects,
                    native.object_layers,
                ),
                GRAPH,
                PINS,
                native.objects,
                native.object_layers,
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
        objects, object_layers = native.objects, native.object_layers
        request = lowered.request_of(
            layout.snapshot(), GRAPH, PINS, objects, object_layers, widen=False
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
                object_layers,
                None,
                error.orders,
                error.crossings,
                (),
                None,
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
                    native.objects,
                    native.object_layers,
                )
                if holds:
                    lowered.lower(*lowering, widen=False)
                else:
                    with self.assertRaises(ConstraintError):
                        lowered.lower(*lowering, widen=False)

    def test_the_room_holds_whatever_becomes_of_lowers_arguments(self) -> None:
        # The room is built when it is asked for, from copies of what
        # `lower` was given: a caller that clears or reuses its mappings
        # after the error gets the same room.
        layout, native = _placed()
        snapshot = layout.snapshot()
        pins, objects = dict(PINS), dict(native.objects)
        object_layers = {n: list(ls) for n, ls in native.object_layers.items()}
        alike: list[list[int]] = [[0]]
        with self.assertRaises(ConstraintError) as raised:
            lowered.lower(
                snapshot, GRAPH, pins, objects, object_layers, widen=False, alike=alike
            )
        error = raised.exception
        assert error.conflict is not None and error.crossings is not None
        request = lowered.request_of(
            snapshot, GRAPH, PINS, native.objects, native.object_layers
        )
        given = passes.room_of(
            RoomRequest(request, error.conflict, error.orders, error.crossings)
        )
        self.assertIsNotNone(given)
        pins.clear()
        objects.clear()
        for layers in object_layers.values():
            layers.clear()
        alike[0].append(1)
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
                    native.objects,
                    native.object_layers,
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


if __name__ == "__main__":
    unittest.main()
