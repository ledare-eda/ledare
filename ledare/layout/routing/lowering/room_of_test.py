"""Tests the room of a failed lowering by lowered.py's own runners
(`lowered.room_of`; decisions/routing.md, "A lowering that can't hold on
native rows says what room between them it needs"): the room's request is
handed to the program by the runner that the failed lowering was given, so
at its limits; it is built when it is asked for, from copies of `lower`'s
arguments, whatever becomes of them; and a fault in finding it is said
after the conflict, as the refusal of a conflict whose text can't be
written is. The room that the failed lowering's conflict, orders and
crossings give its request, the least gaps at which the routing holds, and
the rooms of the layout's stated orders and of a conflict of the rows'
offsets alone, are the drawing's lowering cases' (draw/lowering_cases/
room_of_tests.rs; proposals/layout_in_rust.md, step 17). The passes' error
and the room's builds are held by the crates' tests (passes_tests.rs,
least_gaps_tests.rs)."""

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
