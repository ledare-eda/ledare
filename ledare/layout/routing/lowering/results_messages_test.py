"""Tests the room's request and the lowering's results as messages
(lowering.proto, messages.py) both ways: what some picture fixtures' first
requests and drawings drew (`Drawn`), on both PDKs, goes to its message and
back to an equal record and the same message; a failed lowering's room's
request and its room, a room with no gaps and its conflict, the rooms that
couldn't be determined, and a conflict with and without its factors, too;
and a conflict with every field away from its default, and one whose
certificate's factors pass 64 bits, which the solve gives; the limits that
a result names, which a result that names none is refused for; and the way
back refuses, naming the field, a conflict's factors that aren't one for
each row or a factor that isn't an integer in decimal, a row's axes or
edges that aren't what its terms give, a room's request without its
conflict, and a drawing's kept statement or order of another kind.

And the failures (`Failure`): a failed lowering's conflict and a refusal of
its request, which `lowered.first` raises, and each kind of failure, each
held kind, lead and lacking, and each limit and pass of a work limit, among
them, go to their message and are raised again of the same class with the
same text, and the same message, through their bytes; a work limit is of
its limit's class; `failure_of` refuses what isn't the lowering's failure,
and the way back what a failure can't hold. And message_edits.py's edits of the
written room's request, room and drawing's result: the way back refuses
each in its words, or takes it."""

from __future__ import annotations

import decimal
import functools
import re
import sys
import unittest
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from typing import Any, Literal
from unittest import mock

from google.protobuf import text_format

from ledare import units
from ledare.layout import cell_pb2, statements_messages
from ledare.layout.cell import CellError, NamedCut, Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows, row, tap
from ledare.layout.routing import graph as core
from ledare.layout.routing import lowered
from ledare.layout.routing.graph import AccessBound
from ledare.layout.routing.lowered import objects_of
from ledare.layout.routing.lowering import (
    lowering_pb2,
    message_edits,
    messages,
    metric,
)
from ledare.layout.routing.lowering.failures import (
    Corner,
    Limit,
    OpenChoices,
    OpenPair,
    OrderKinds,
    Spent,
    Undetermined,
    Unfilled,
    Unseparated,
)
from ledare.layout.routing.lowering.metric import (
    BoxDependent,
    Conflict,
    ConstraintError,
    Fault,
    FrameGap,
    OutOfBudget,
    Room,
    Row,
    RowGap,
    Unanchored,
    UnspecifiedGeometry,
    WorkLimit,
)
from ledare.layout.routing.lowering.request import RoomRequest
from ledare.layout.routing.lowering.results import (
    Band,
    Candidates,
    Choices,
    Crossing,
    DecidedLevels,
    Discovery,
    Drawn,
    Found,
    FrameGapTaken,
    GapTaken,
    Lack,
    Limits,
    Objective,
    OrderTaken,
    PassWork,
    RoomTaken,
    RoomVia,
    Ruled,
    RuledOut,
    SideTaken,
    Unproven,
    Work,
)
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.routing.pictures import fixture_goldens
from ledare.layout.rows.placed import AtLeast
from ledare.layout.statements import Ordered, SameMetal, Spaced, Widened
from ledare.layout.tech import TechError
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, ground, inout

TESTDATA = Path(__file__).parent / "testdata"

# x's m2 track w, 4 um wide, between two pins beyond the rows, which an
# order holds between the upper row and the lower, whose gap the rows pin
# at its least: too narrow for it (as room_of_test's).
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

# The picture fixtures whose drawings go both ways: a first request that
# draws, decisions of the arrays' selection and of completed orders, and
# frames side by side.
_DRAWN = (
    ("widths", "stacked_pads"),
    ("widths", "square"),
    ("landings", "track"),
    ("frames", "top gaps=auto"),
)


def _placed() -> tuple[Layout, NativeRows]:
    """M1 above M2, each a diode of two fingers, and vss's tap, on
    gf180mcuD, every gap pinned at its least."""
    pdk = pdks.load("gf180mcuD")
    device = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", device, d="y", g="y", s="vss", b="vss")
    block = netlist.build("rows", [inout("x"), inout("y"), ground("vss")])
    layout = Layout(block, pdk)
    native = layout.place_rows(
        row("M1", name="upper", sd="down"),
        row("M2", name="lower", sd="up"),
        tap("vss", name="vss"),
        gaps=[0, 0],
    )
    return layout, native


def _drawn(drawn: Callable[[], object]) -> list[Drawn]:
    """What each request of the lowering that ``drawn`` asks drew, as the
    caller's side reads it from the program (`lowered.first`,
    `lowered.drawing`)."""
    found: list[Drawn] = []
    first, drawing = lowered.first, lowered.drawing

    def firsts(*args: Any, **kwargs: Any) -> Any:
        result = first(*args, **kwargs)
        if isinstance(result, Drawn):
            found.append(result)
        return result

    def drawings(*args: Any, **kwargs: Any) -> Any:
        result = drawing(*args, **kwargs)
        found.append(result)
        return result

    with (
        mock.patch.object(lowered, "first", firsts),
        mock.patch.object(lowered, "drawing", drawings),
    ):
        drawn()
    return found


def _conflict(factors: tuple[int, ...] | None = (1, 1)) -> Conflict:
    rows = (
        Row((("p.y", 1), ("$row.upper", -1)), 0, None, "p above the row", ("p",)),
        Row((("$top", 1), ("p.y", -1)), 5, 9, "p below the top", ("p",), "", "c"),
    )
    return Conflict(rows, 5, factors, 10, "", off_grid=False, chooses=False)


class ResultsMessagesTest(unittest.TestCase):
    def assert_both_ways(self, value: Any, back: Callable[[Any], Any]) -> None:
        """``value`` goes to its message and back to an equal record, and
        back to the same message."""
        message = messages.message_of(value)
        again = back(message)
        self.assertEqual(again, value)
        self.assertEqual(messages.message_of(again), message)

    def test_the_pictures_drawings_go_both_ways(self) -> None:
        drawn = 0
        for family, name in _DRAWN:
            (fixture,) = (f for f in fixture_goldens.fixtures(family) if f.name == name)
            for pdk in fixture_goldens.PDKS:
                for i, d in enumerate(_drawn(lambda f=fixture, p=pdk: f.drawn(p))):
                    with self.subTest(fixture=name, pdk=pdk, drawn=i):
                        self.assert_both_ways(d, messages.drawn_of_message)
                    drawn += 1
        self.assertGreater(drawn, 0)

    def test_a_drawing_with_every_field_goes_both_ways(self) -> None:
        # Each field of a drawing filled, as a few fixtures don't between
        # them: the wires at the cell's edge, the cuts kept, the vias that
        # statements name and the cuts that they drew, the discovery's
        # groups, the rows' spans of the objective, each level another value,
        # the decide pass's levels, each another value again, work of each
        # kind of call and pass, and the choices' values: a room
        # of each way and each mode, one of two vias, one of cuts on two
        # layers and one of another group; an order open and one stated; and
        # gaps between rows and between frames, each pinned and at least a
        # value. The decide pass's levels and the work aren't of the
        # record's equality, so its message holds them only where the
        # message made again from the record read back is the same
        # (`assert_both_ways`).
        m2 = Shape("m2", Rect(0, 0, 100, 100), "x", cell_pb2.Shape.GENERATED)
        cut = Shape("via1", Rect(10, 10, 60, 60), "x")
        drawn = Drawn(
            points=(("p", 0, 5), ("q", -10, 20)),
            shapes=(("w", m2),),
            constraints=12,
            runs=(("w", ("w", "w2")),),
            access_bounds=(AccessBound("a", m2, "below", 300),),
            orders=(
                SpatialOrder("left_to_right", ("p", "q"), "completed: p left of q"),
            ),
            pins=(("x", m2),),
            to_edges=(("w", "top", m2), ("w2", "left", m2)),
            meeting=(("bottom", m2),),
            kept=(
                Spaced(("x",), ("y",), 2),
                Widened(("x",), 400, ("m2",)),
                SameMetal(("x", "y"), "equal"),
            ),
            cuts_kept=(("v", "the solve finds no room for a second cut"),),
            vias_found=frozenset({"v", "u"}),
            named_cuts=(NamedCut("v", cut),),
            orders_found=(Ordered("q", "p", "above"),),
            discovery=Discovery(
                (("u", "v"),), (Found(candidates=Candidates(), pass_="single_cut"),)
            ),
            objective=Objective(1, 2, 3000, 4000, 5000, -600, 7),
            decided=DecidedLevels(5060, -610),
            decided_points=(("u", -150, 1800), ("v", 250, 1850)),
            work=Work(
                (
                    PassWork(
                        "decide",
                        (Spent("solve", 2, 0.5), Spent("minimum", 3, 0.25)),
                        0.75,
                    ),
                    PassWork(
                        "draw",
                        (Spent("anchored", 1, 0.125), Spent("narrow", 1, 2.0)),
                        2.125,
                    ),
                    PassWork("room"),
                ),
                2.875,
            ),
            choices=Choices(
                rooms=(
                    RoomTaken(
                        "u",
                        (
                            RoomVia("u", "x", frozenset({"via2", "via1"})),
                            RoomVia("w", "y", frozenset({"via1"})),
                        ),
                        "x",
                        "auto",
                        "u",
                        False,
                    ),
                    RoomTaken(
                        "v",
                        (RoomVia("v", "x", frozenset({"via1"})),),
                        "one",
                        "stated",
                        "u",
                        True,
                    ),
                    RoomTaken(
                        "t",
                        (RoomVia("t", "y", frozenset({"via2"})),),
                        "y",
                        "heuristic",
                        "t",
                        False,
                    ),
                ),
                orders=(
                    OrderTaken(Ordered("p", "q", "left of", ("m2",)), True, False),
                    OrderTaken(Ordered("q", "p", "above"), False, True),
                ),
                sides=(
                    SideTaken("u", "m2", "s", "right of"),
                    SideTaken("w", "via1", "existing geometry", "below", 1),
                ),
                gaps=(
                    GapTaken("a", "b", "f", 300, AtLeast(200)),
                    GapTaken("c", "d", "g", 500, 500),
                ),
                frame_gaps=(
                    FrameGapTaken("f", "g", 900, AtLeast(0)),
                    FrameGapTaken("g", "h", 1200, 1200),
                ),
            ),
        )
        self.assert_both_ways(drawn, messages.drawn_of_message)
        # The written drawing's choices are these, as the program reads
        # them too (messages_tests.rs).
        written = text_format.Parse(
            (TESTDATA / "drawn.txtpb").read_text(), lowering_pb2.Drawn()
        )
        self.assertEqual(messages.drawn_of_message(written).choices, drawn.choices)
        # Each via's cuts sorted, as a set is written.
        self.assertEqual(
            list(messages.message_of(drawn).choices.rooms[0].vias[0].cuts),
            ["via1", "via2"],
        )
        # The written drawing's decide pass's levels are these, as the
        # program reads them too (messages_tests.rs).
        self.assertEqual(messages.drawn_of_message(written).decided, drawn.decided)
        # And so its decide pass's points.
        self.assertEqual(
            messages.drawn_of_message(written).decided_points, drawn.decided_points
        )
        # The decide pass's levels and points and the work outside the
        # drawing's equality, the levels and the choices within it.
        self.assertEqual(drawn, replace(drawn, work=Work()))
        self.assertEqual(drawn, replace(drawn, decided=None))
        self.assertEqual(drawn, replace(drawn, decided_points=()))
        self.assertNotEqual(drawn, replace(drawn, objective=Objective()))
        self.assertNotEqual(drawn, replace(drawn, choices=Choices()))
        # A span left None is left unset, apart from one of 0.
        spanless = replace(
            drawn, objective=Objective(rows_span_height=0, rows_span_width=None)
        )
        self.assert_both_ways(spanless, messages.drawn_of_message)
        held = messages.message_of(spanless).objective
        self.assertEqual(
            (held.HasField("rows_span_height"), held.HasField("rows_span_width")),
            (True, False),
        )
        # The decide pass's levels read back as written, and None, of a
        # drawing whose decide pass drew, left unset, apart from levels of 0.
        for decided in (DecidedLevels(5060, -610), DecidedLevels(), None):
            given = replace(drawn, decided=decided)
            message = messages.message_of(given)
            self.assertEqual(message.HasField("decided"), decided is not None)
            self.assertEqual(messages.drawn_of_message(message).decided, decided)
        message = messages.message_of(drawn)
        self.assertEqual(list(message.vias_found), ["u", "v"])
        self.assertEqual(message.shapes[0].shape.source, cell_pb2.Shape.GENERATED)

    def test_a_discoverys_pairs_ruled_out_go_both_ways(self) -> None:
        # A drawing whose decide pass's discovery reports a pair ruled out,
        # the two of its relations each with its own rows: back to an equal
        # record and the same message.
        def relation(
            direction: Literal["left_to_right", "bottom_to_top"],
            items: tuple[str, ...],
            lower: int,
        ) -> Ruled:
            """``items`` towards ``direction``, ruled out by a row that
            needs 0 >= ``lower`` steps."""
            return Ruled(
                SpatialOrder(direction, items, own=True),
                Conflict((Row((), lower, None, "never"),), 5, (1,), 3),
            )

        candidates = Candidates(
            ruled_out=(
                RuledOut(
                    ("u", "v"),
                    (
                        relation("bottom_to_top", ("v", "u"), 1),
                        relation("left_to_right", ("u", "v"), 2),
                    ),
                ),
            )
        )
        drawn = Drawn(
            points=(),
            shapes=(),
            constraints=0,
            discovery=Discovery(passes=(Found(candidates=candidates, pass_="decide"),)),
        )
        self.assert_both_ways(drawn, messages.drawn_of_message)
        (found,) = messages.message_of(drawn).discovery.passes
        self.assertEqual(
            [r.conflict.rows[0].lower for r in found.candidates.ruled_out[0].relations],
            [1, 2],
        )

    def test_a_failed_lowerings_room_request_and_room_go_both_ways(self) -> None:
        layout, native = _placed()
        request = lowered.request_of(
            layout.snapshot(), GRAPH, PINS, objects_of(native), widen=False
        )
        with self.assertRaises(ConstraintError) as raised:
            lowered.first(request)
        error = raised.exception
        assert error.conflict is not None and error.crossings is not None
        room = RoomRequest(request, error.conflict, error.orders, error.crossings)
        self.assert_both_ways(room, messages.room_request_of_message)
        found = lowered.room_of(room)
        assert found is not None and found.gaps is not None
        self.assert_both_ways(found, messages.room_of_message)

    def test_rooms_of_every_kind_go_both_ways(self) -> None:
        conflict = _conflict()
        gaps = (
            RowGap("upper", "lower", 160, 475, False),
            RowGap("a", "b", 0, 5, True, "f"),
        )
        for room in (
            Room(gaps),
            Room(None, of="The room of the frames", conflict=conflict),
            Room(
                (),
                frames=(FrameGap("left", "right", 100, 300, True),),
                framed=True,
            ),
            Room(None, undetermined=Undetermined(("p.y", "q.y"))),
            Room(None, framed=True, undetermined=Undetermined()),
        ):
            with self.subTest(room=room):
                self.assert_both_ways(room, messages.room_of_message)

    def test_a_conflict_goes_both_ways_its_factors_or_none(self) -> None:
        for factors in ((1, 1), None):
            with self.subTest(factors=factors):
                self.assert_both_ways(_conflict(factors), messages.conflict_of_message)
        message = messages.message_of(_conflict())
        self.assertEqual(
            [list(r.axes) for r in message.rows],
            [
                [lowering_pb2.ConflictRow.Y, lowering_pb2.ConflictRow.AXIS_NONE],
                [lowering_pb2.ConflictRow.AXIS_NONE, lowering_pb2.ConflictRow.Y],
            ],
        )
        self.assertEqual(
            list(message.rows[1].edges),
            [lowering_pb2.ConflictRow.TOP, lowering_pb2.ConflictRow.EDGE_NONE],
        )
        self.assertFalse(message.rows[0].HasField("upper"))
        self.assertEqual(message.rows[1].upper, 9)

    def test_a_conflicts_every_field_goes_both_ways(self) -> None:
        # Each field away from its default: a row's unit, the narrowing's
        # stop, a conflict on the grid alone and one that chooses, and
        # factors of either sign, unequal, in their order.
        rows = (
            Row((("p.y", 1),), 0, None, "p's cuts", ("p",), "cuts"),
            Row((("p.y", -1),), 3, 4, "p's cuts again", ("p",), "cuts", "c"),
        )
        conflict = Conflict(
            rows,
            5,
            (7, -2),
            12,
            "the metric solve's budget ran out",
            off_grid=True,
            chooses=True,
        )
        self.assert_both_ways(conflict, messages.conflict_of_message)
        message = messages.message_of(conflict)
        self.assertEqual(list(message.factors.factors), ["7", "-2"])
        self.assertEqual(
            (message.stopped, message.off_grid, message.chooses),
            ("the metric solve's budget ran out", True, True),
        )
        self.assertEqual([r.unit for r in message.rows], ["cuts", "cuts"])

    def test_a_certificates_factor_past_64_bits_goes_both_ways(self) -> None:
        # x0 at least 0, each next at least twice the last, and the last
        # below 0: the certificate sums them with factors up to 2**64, which
        # no int64 holds, so the message writes them in decimal.
        rows = [
            Row((("x0", 1),), 0, None, "x0 at least zero"),
            *(
                Row(((f"x{i}", 1), (f"x{i - 1}", -2)), 0, None, f"x{i} doubles")
                for i in range(1, 65)
            ),
            Row((("x64", -1),), 1, None, "x64 below zero"),
        ]
        # The sum that shows why: x64 below zero once, x_i's doubling
        # 2**(64 - i) times, whose -2 x_{i-1} the doubling before cancels,
        # and x0 at least zero 2**64 times, adding up to 0 >= 1.
        factors = (2**64, *(2 ** (64 - i) for i in range(1, 65)), 1)
        conflict = Conflict(tuple(rows), 1, factors, len(rows))
        summed: dict[str, int] = {}
        for given, factor in zip(rows, factors, strict=True):
            for name, k in given.terms:
                summed[name] = summed.get(name, 0) + factor * k
        self.assertEqual(set(summed.values()), {0})
        self.assertEqual(conflict.excess, 1)
        self.assert_both_ways(conflict, messages.conflict_of_message)
        message = messages.message_of(conflict)
        self.assertIn(str(2**64), list(message.factors.factors))

    def test_a_factor_of_more_than_4300_digits_is_refused_before_str(self) -> None:
        # In the encoder's words, not `str()`'s, of a conflict alone, a
        # room's and a failure's (a held kind's, whose text doesn't write
        # it); and of 4300 digits, written as `str` writes it.
        past = 10**4300
        refused = (
            "^a conflict's factor 1: more than the 4300 digits that a factor may have$"
        )
        for factor in (past, -past):
            conflict = _conflict((1, factor))
            for write in (
                lambda c=conflict: messages.message_of(c),
                lambda c=conflict: messages.message_of(Room(None, conflict=c)),
                lambda c=conflict: messages.failure_of(ConstraintError("unheld", c)),
            ):
                with self.subTest(factor=factor > 0):
                    with self.assertRaisesRegex(ValueError, refused):
                        write()
        for factor, text in ((past - 1, "9" * 4300), (1 - past, "-" + "9" * 4300)):
            message = messages.message_of(_conflict((1, factor)))
            self.assertEqual(list(message.factors.factors), ["1", text])

    def test_the_way_back_refuses_what_the_records_cant_hold(self) -> None:
        conflict = messages.message_of(_conflict())
        too_few = lowering_pb2.Conflict()
        too_few.CopyFrom(conflict)
        del too_few.factors.factors[1]
        axes = lowering_pb2.Conflict()
        axes.CopyFrom(conflict)
        axes.rows[0].axes[0] = lowering_pb2.ConflictRow.X
        edges = lowering_pb2.Conflict()
        edges.CopyFrom(conflict)
        edges.rows[1].edges[0] = lowering_pb2.ConflictRow.BOTTOM
        unspecified = lowering_pb2.Conflict()
        unspecified.CopyFrom(conflict)
        unspecified.rows[0].axes[1] = lowering_pb2.ConflictRow.AXIS_UNSPECIFIED
        # A factor as `str` writes an integer, and no other way.
        for factor in ("1.5", "+3", "", "01", " 4", "-0"):
            wrong = lowering_pb2.Conflict()
            wrong.CopyFrom(conflict)
            wrong.factors.factors[1] = factor
            said = re.escape(f"{factor!r}, not an integer in decimal")
            with self.subTest(factor=factor):
                with self.assertRaisesRegex(
                    ValueError, rf"^conflict\.factors\.factors\[1\]: {said}$"
                ):
                    messages.conflict_of_message(wrong)
        for message, refused in (
            (too_few, r"^conflict\.factors: 1 for 2 rows, one each$"),
            (axes, r"^conflict\.rows\[0\]\.axes: \['x', ''\], but its terms give"),
            (edges, r"^conflict\.rows\[1\]\.edges: \['bottom', ''\], but its terms"),
            (unspecified, r"^conflict\.rows\[0\]\.axes\[1\]: unspecified$"),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(ValueError, refused):
                    messages.conflict_of_message(message)
        with self.assertRaisesRegex(ValueError, r"^room\.conflict: unset$"):
            messages.room_request_of_message(
                lowering_pb2.RoomRequest(request=lowering_pb2.Request())
            )
        spaced, order = Spaced(("x",), ("y",), 2), Ordered("p", "q", "below")
        drawn = Drawn((), (), 0, kept=(spaced,), orders_found=(order,))
        message = messages.message_of(drawn)
        self.assertEqual(messages.drawn_of_message(message), drawn)
        kept = lowering_pb2.Drawn()
        kept.CopyFrom(message)
        kept.kept.append(statements_messages.message_of(order))
        found = lowering_pb2.Drawn()
        found.CopyFrom(message)
        found.orders_found.append(statements_messages.message_of(spaced))
        no_discovery = lowering_pb2.Drawn()
        no_discovery.CopyFrom(message)
        no_discovery.ClearField("discovery")
        for wrong, refused in (
            (kept, r"^drawn\.kept\[1\]: Ordered, not a spacing, a width or a"),
            (found, r"^drawn\.orders_found\[1\]: Spaced, not an order$"),
            (no_discovery, r"^drawn\.discovery: unset$"),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(ValueError, refused):
                    messages.drawn_of_message(wrong)

    def test_the_limits_go_both_ways_and_a_result_names_them(self) -> None:
        # Each of three values in its own field, each value its own, so that
        # two written or read in each other's fields show; a result's, which
        # every result of the program's names, and one that names none,
        # refused, naming the field.
        limits = Limits(20.0, 200_000, 220.0)
        message = messages.message_of(limits)
        self.assertEqual(
            (message.work, message.conflicts, message.budget), (20.0, 200_000, 220.0)
        )
        self.assertEqual(messages.limits_of_message(message), limits)
        named = lowering_pb2.Result(no_room=True, limits=message)
        self.assertEqual(messages.result_limits(named), limits)
        with self.assertRaisesRegex(ValueError, r"^result\.limits: unset$"):
            messages.result_limits(lowering_pb2.Result(no_room=True))


class MessageEditsTest(unittest.TestCase):
    """The way back refuses message_edits.py's edits of the written room's
    request, room, drawing's result and failure,
    testdata/room_request.txtpb, room.txtpb, drawn.txtpb and failure.txtpb,
    in its words, and takes the others; and the texts that describe a room
    that it takes, its own and an error's led by its conflict, are
    written."""

    def test_the_way_back_refuses_and_takes_the_tables_edits(self) -> None:
        for name, kind, decode, refused, taken in (
            (
                "room_request.txtpb",
                lowering_pb2.RoomRequest,
                messages.room_request_of_message,
                message_edits.room_request_refused(),
                message_edits.room_request_taken(),
            ),
            (
                "room.txtpb",
                lowering_pb2.Room,
                messages.room_of_message,
                message_edits.room_refused(),
                message_edits.room_taken(),
            ),
            (
                "drawn.txtpb",
                lowering_pb2.Drawn,
                messages.drawn_of_message,
                message_edits.drawn_refused(),
                message_edits.drawn_taken(),
            ),
            (
                "failure.txtpb",
                lowering_pb2.Failure,
                messages.error_of_message,
                message_edits.failure_refused(),
                message_edits.failure_taken(),
            ),
        ):
            text = (TESTDATA / name).read_text()
            for edit, words in refused:
                with self.subTest(name, refused=words):
                    message = text_format.Parse(text, kind())
                    edit(message)
                    with self.assertRaisesRegex(ValueError, re.escape(words)):
                        decode(message)
            for what, edit in taken:
                with self.subTest(name, taken=what):
                    message = text_format.Parse(text, kind())
                    edit(message)
                    decode(message)


class _Other(LayoutError):
    """A LayoutError of a class that the lowering doesn't raise."""


def _work_limit(pass_: int, **fields: Any) -> lowering_pb2.WorkLimit:
    """A work limit's message of ``fields``, in the pass numbered ``pass_``,
    whose field's name, `pass`, is a keyword of Python's."""
    message = lowering_pb2.WorkLimit(**fields)
    setattr(message, "pass", pass_)
    return message


def _fields(error: Exception) -> tuple[object, ...]:
    """What ``error`` holds of its own, by its class, beside its text."""
    if isinstance(error, ConstraintError):
        return (
            error.kind,
            error.conflict,
            error.reason,
            error.lead,
            error.notes,
            error.orders,
            error.crossings,
        )
    if isinstance(error, Unanchored):
        return (error.names, error.points)
    if isinstance(error, BoxDependent):
        return (error.names,)
    if isinstance(error, Unproven):
        return (error.lacking, error.lacks, error.others)
    if isinstance(error, WorkLimit):
        return (error.pass_, error.what, error.limit, error.spent, error.open_)
    return ()


class FailureMessagesTest(unittest.TestCase):
    def assert_raised_again(self, error: Exception) -> lowering_pb2.Failure:
        """``error``'s message, which raises again an exception of its class
        with its fields and its text, whose message is the same, through its
        bytes too."""
        message = messages.failure_of(error)
        wire = lowering_pb2.Failure.FromString(message.SerializeToString())
        again = messages.error_of_message(wire)
        self.assertIs(type(again), type(error))
        self.assertEqual(_fields(again), _fields(error))
        self.assertEqual(str(again), str(error))
        self.assertEqual(messages.failure_of(again), message)
        return message

    def test_a_failed_lowerings_conflict_is_raised_again(self) -> None:
        layout, native = _placed()
        request = lowered.request_of(
            layout.snapshot(), GRAPH, PINS, objects_of(native), widen=False
        )
        with self.assertRaises(ConstraintError) as raised:
            lowered.first(request)
        error = raised.exception
        assert error.conflict is not None and error.crossings is not None
        message = self.assert_raised_again(error)
        again = messages.error_of_message(message)
        assert isinstance(again, ConstraintError)
        self.assertEqual(again.conflict, error.conflict)
        self.assertEqual(again.orders, error.orders)
        self.assertEqual(again.crossings, error.crossings)
        self.assertEqual(
            (again.kind, again.reason, again.lead, again.notes),
            (None, "", "conflict", ()),
        )
        self.assertFalse(message.conflict.HasField("held"))
        self.assertTrue(message.conflict.HasField("crossings"))

    def test_a_refusal_of_the_lowerings_is_raised_again(self) -> None:
        layout, native = _placed()
        pins = {"w0": PINS["w0"]}
        request = lowered.request_of(
            layout.snapshot(), GRAPH, pins, objects_of(native), widen=False
        )
        with self.assertRaises(LayoutError) as raised:
            lowered.first(request)
        self.assertIs(type(raised.exception), LayoutError)
        message = self.assert_raised_again(raised.exception)
        self.assertEqual(
            message.refused,
            lowering_pb2.Refused(
                kind=lowering_pb2.Refused.REQUEST, text="w1: unknown terminal w1"
            ),
        )

    def test_a_conflicts_every_kind_and_lead_is_raised_again(self) -> None:
        conflict = _conflict()
        order = SpatialOrder("left_to_right", ("p", "q"), "completed: p left of q")
        crossing = Crossing("w", "m2", Band("matched", "upper", 0, 500, "f"))
        for kind, held in (
            ("unheld", lowering_pb2.ConstraintFailure.UNHELD),
            ("reflection_grid", lowering_pb2.ConstraintFailure.REFLECTION_GRID),
            ("own_image", lowering_pb2.ConstraintFailure.OWN_IMAGE),
            ("off_grid", lowering_pb2.ConstraintFailure.OFF_GRID),
            ("not_where", lowering_pb2.ConstraintFailure.NOT_WHERE),
            ("run_cycle", lowering_pb2.ConstraintFailure.RUN_CYCLE),
        ):
            with self.subTest(kind=kind):
                error = ConstraintError(kind, reason="a and b about two")
                message = self.assert_raised_again(error)
                self.assertEqual(message.conflict.held, held)
                self.assertFalse(message.conflict.HasField("conflict"))
                self.assertFalse(message.conflict.HasField("crossings"))
        for lead, number in (
            ("rows", lowering_pb2.ConstraintFailure.ROWS),
            ("frames", lowering_pb2.ConstraintFailure.FRAMES),
        ):
            with self.subTest(lead=lead):
                error = ConstraintError(None, conflict, lead=lead, notes=("a note",))
                error.orders = (order,)
                error.crossings = frozenset({crossing})
                message = self.assert_raised_again(error)
                self.assertEqual(message.conflict.lead, number)
                self.assertEqual(list(message.conflict.notes), ["a note"])
                self.assertEqual(len(message.conflict.crossings.crossings), 1)
        # No crossings, which a set and empty message says, apart from none
        # found (None), unset.
        error = ConstraintError.of(conflict)
        error.crossings = frozenset()
        message = self.assert_raised_again(error)
        self.assertTrue(message.conflict.HasField("crossings"))
        again = messages.error_of_message(message)
        assert isinstance(again, ConstraintError)
        self.assertEqual(again.crossings, frozenset())

    def test_the_failures_that_hold_records_are_raised_again(self) -> None:
        corner = Corner("u", "v", "m1", "n", 200, "space", 230)
        unfilled = Unfilled("a", "n", "b", "n", "m2", 200, 280, True, 150, 280)
        message = self.assert_raised_again(
            Unanchored(["end.C27.load+2.x", "$row.y", "$centre.c.y", "y"])
        )
        self.assertEqual(
            message.unanchored,
            lowering_pb2.Unanchored(
                names=["$centre.c.y", "$row.y", "end.C27.load+2.x", "y"],
                points=[
                    lowering_pb2.Point(
                        point="$centre.c", axis=lowering_pb2.ConflictRow.Y
                    ),
                    lowering_pb2.Point(
                        point="$row.y", axis=lowering_pb2.ConflictRow.AXIS_NONE
                    ),
                    lowering_pb2.Point(
                        point="end.C27.load+2", axis=lowering_pb2.ConflictRow.X
                    ),
                    lowering_pb2.Point(
                        point="y", axis=lowering_pb2.ConflictRow.AXIS_NONE
                    ),
                ],
            ),
        )
        message = self.assert_raised_again(BoxDependent(["b", "a"]))
        self.assertEqual(list(message.box_dependent.names), ["b", "a"])
        lacks = (
            Lack("h", "m1", "g", "m1", second_fill="$native_fill:g:0"),
            Lack("h", "m1", "existing geometry", "m1"),
        )
        for lacking in (
            corner,
            replace(corner, kind="width"),
            unfilled,
            replace(unfilled, fill=False, across=None),
            *(
                Unseparated("h", "m1", "n", "g", "m1", "n", by, 400, statement)
                for by, statement in (
                    ("", ""),
                    ("top_plate", ""),
                    ("bottom_plate", ""),
                    ("spacing", "spaced(['h'], ['g'])"),
                    ("array", ""),
                )
            ),
            Unseparated("h", "m1", "n", "g", "m2", "n", one_net=True),
        ):
            for others in (0, 1, 3):
                with self.subTest(lacking=lacking, others=others):
                    message = self.assert_raised_again(Unproven(lacking, lacks, others))
                    self.assertEqual(message.unproven.others, others)
        message = messages.failure_of(Unproven(unfilled, lacks))
        self.assertEqual(message.unproven.unfilled.across, 150)
        self.assertEqual(
            message.unproven.lacks[0],
            lowering_pb2.Lack(
                first="h",
                first_layer="m1",
                second="g",
                second_layer="m1",
                second_fill="$native_fill:g:0",
            ),
        )
        message = messages.failure_of(Unproven(replace(unfilled, across=None), lacks))
        self.assertFalse(message.unproven.unfilled.HasField("across"))

    def test_a_work_limit_is_raised_again_of_its_record(self) -> None:
        # A solve's work limit, its conflict limit and the budget, each at a
        # value of its own, in a pass of its own, and what the calls spent, a
        # solve's two calls before a minimum's three: each its message, every
        # field of the record in its own (the limit in its field of the oneof,
        # `out_of_budget` the budget's alone), and raised again of its class,
        # OutOfBudget for the budget, with the same record and words. The
        # work limit and the budget are both floats, so that one written in
        # the other's field shows; a pass written as another, or a class
        # picked by anything but the limit, shows too.
        spent = (Spent("solve", 2, 2.5), Spent("minimum", 3, 0.75))
        written = [
            lowering_pb2.Spent(call=lowering_pb2.Spent.SOLVE, calls=2, units=2.5),
            lowering_pb2.Spent(call=lowering_pb2.Spent.MINIMUM, calls=3, units=0.75),
        ]
        for error, limit in (
            (
                WorkLimit("decide", "the tie-break for a", Limit("work", 20.0), spent),
                _work_limit(
                    lowering_pb2.DECIDE,
                    what="the tie-break for a",
                    work=20.0,
                    spent=written,
                ),
            ),
            (
                WorkLimit(
                    "draw", "the minimum of b - a", Limit("conflicts", 5000), spent
                ),
                _work_limit(
                    lowering_pb2.DRAW,
                    what="the minimum of b - a",
                    conflicts=5000,
                    spent=written,
                ),
            ),
            (
                OutOfBudget("room", "", Limit("budget", 220.0), spent),
                _work_limit(
                    lowering_pb2.ROOM, out_of_budget=True, budget=220.0, spent=written
                ),
            ),
            (
                OutOfBudget("single_cut", "", Limit("budget", 110.0), ()),
                _work_limit(lowering_pb2.SINGLE_CUT, out_of_budget=True, budget=110.0),
            ),
        ):
            with self.subTest(error=str(error)):
                self.assertEqual(
                    self.assert_raised_again(error),
                    lowering_pb2.Failure(work_limit=limit),
                )

    def test_a_work_limit_holds_what_its_pass_left_open(self) -> None:
        # The decide pass's solve at its work limit, its pass having left
        # open a value of its own in each field, two groups of pairs given
        # out of the most pairs' order, which the record keeps, and two pairs
        # of two items each: its message holds each in its field, and it is
        # raised again with the same record and words, so that a field read
        # from another's, or groups or items sorted again, shows. The budget
        # run out in a pass that left nothing open holds an open record, set
        # and empty, which is raised again set, not None, as a work limit
        # that something other than a pass's solve met is.
        spent = (Spent("solve", 1, 10.0),)
        open_ = OpenChoices(
            rooms=("vq", "vp"),
            heuristic_rooms=1,
            order_kinds=(
                OrderKinds("segment", "rail", 1, 2),
                OrderKinds("segment", "metal", 2, 5),
            ),
            pairs=(OpenPair(("wire", "r.mid"), 2), OpenPair(("wire", "m.left"), 3)),
            row_gaps=2,
            frame_gaps=3,
            pad_sides=4,
            frame_sides=5,
            same_metal=6,
            latch_up_steps=7,
        )
        error = WorkLimit(
            "decide", "the fewest single cuts", Limit("work", 10.0), spent, open_
        )
        message = self.assert_raised_again(error)
        self.assertEqual(
            message.work_limit.open,
            lowering_pb2.OpenChoices(
                rooms=["vq", "vp"],
                heuristic_rooms=1,
                order_kinds=[
                    lowering_pb2.OrderKinds(
                        first="segment", second="rail", pairs=1, relations=2
                    ),
                    lowering_pb2.OrderKinds(
                        first="segment", second="metal", pairs=2, relations=5
                    ),
                ],
                pairs=[
                    lowering_pb2.OpenPair(items=["wire", "r.mid"], relations=2),
                    lowering_pb2.OpenPair(items=["wire", "m.left"], relations=3),
                ],
                row_gaps=2,
                frame_gaps=3,
                pad_sides=4,
                frame_sides=5,
                same_metal=6,
                latch_up_steps=7,
            ),
        )
        nothing = OutOfBudget("draw", "", Limit("budget", 110.0), spent, OpenChoices())
        message = self.assert_raised_again(nothing)
        self.assertTrue(message.work_limit.HasField("open"))
        again = messages.error_of_message(message)
        assert isinstance(again, OutOfBudget)
        self.assertEqual(again.open_, OpenChoices())
        unnamed = self.assert_raised_again(
            OutOfBudget("room", "", Limit("budget", 110.0), spent)
        )
        self.assertFalse(unnamed.work_limit.HasField("open"))

    def test_a_work_limit_is_raised_again_whatever_the_decimal_context(
        self,
    ) -> None:
        # A draw pass's work limit of 123.456789 units, nine figures, decoded
        # in a thread whose decimal context holds six and traps an inexact
        # result: a WorkLimit, its limit as written, and its words naming it
        # in full, where words computed in the thread's context would say
        # 123.457, or raise decimal.Inexact out of the decoding.
        message = lowering_pb2.Failure(
            work_limit=_work_limit(
                lowering_pb2.DRAW, what="the tie-break for a", work=123.456789
            )
        )
        with decimal.localcontext() as context:
            context.prec = 6
            context.traps[decimal.Inexact] = True
            error = messages.error_of_message(message)
        assert isinstance(error, WorkLimit)
        self.assertEqual(error.limit, Limit("work", 123.456789))
        self.assertIn("its work limit, 123.456789 of CP-SAT's", str(error))

    def test_a_work_limit_is_of_its_limits_class(self) -> None:
        # The budget's is an OutOfBudget, a WorkLimit of its own kind, and a
        # solve's limit a WorkLimit of no other: `of` picks the class by the
        # limit, and each class refuses the other's limit, so that no error
        # holds a record that its class gainsays.
        budget = Limit("budget", 110.0)
        for limit in (budget, Limit("work", 10.0), Limit("conflicts", 100_000)):
            with self.subTest(limit=limit):
                error = WorkLimit.of("decide", "", limit, ())
                self.assertIs(
                    type(error), OutOfBudget if limit is budget else WorkLimit
                )
                other = WorkLimit if limit is budget else OutOfBudget
                with self.assertRaisesRegex(TypeError, f"^a {other.__name__} of a"):
                    other("decide", "", limit, ())

    def test_an_unproven_pair_ruled_out_is_raised_again(self) -> None:
        # The first lack's objects, h and g, a pair whose every relation
        # the differences ruled out: h left of g, by g.x - h.x >= 4 steps
        # and h.x - g.x >= -2, which add up to 0 >= 2 steps, 10 nm; its
        # lack marked so, the other not. Raised again with its pair and its
        # marks, and its text, which says the rows rather than asking for
        # an order; one without the pair asks for one, its lacks unmarked.
        conflict = Conflict(
            (
                Row((("g.x", 1), ("h.x", -1)), 4, None, "h left of g", ("h", "g")),
                Row((("h.x", 1), ("g.x", -1)), -2, None, "g at most 10 nm right"),
            ),
            5,
            (1, 1),
            7,
        )
        ruled = RuledOut(
            ("h", "g"),
            (
                Ruled(
                    SpatialOrder("left_to_right", ("h", "g"), layers=("m1",), own=True),
                    conflict,
                ),
            ),
        )
        lacks = (
            Lack("h", "m1", "g", "m1", ruled_out=True),
            Lack("h", "m1", "f", "m1"),
        )
        lacking = Unseparated("h", "m1", "n", "g", "m1", "k")
        message = self.assert_raised_again(Unproven(lacking, lacks, 1, ruled))
        self.assertEqual([k.ruled_out for k in message.unproven.lacks], [True, False])
        again = messages.error_of_message(message)
        assert isinstance(again, Unproven)
        self.assertEqual(again.ruled_out, ruled)
        self.assertEqual(
            str(again),
            "h (m1, n) and g (m1, k) lack a proven separation; no order can keep "
            "them apart: every relation contradicts the differences:\n"
            "  h left of g on m1: these 2 can't all hold, as they add up to 0 >= "
            "0.01 um:\n"
            "    h left of g: g.x >= h.x + 0.02 um\n"
            "    g at most 10 nm right: h.x >= g.x - 0.01 um\n"
            "Change what these rows state, or the explicit path. No detour was "
            "chosen. (1 more pair lacks one too)",
        )
        message = self.assert_raised_again(Unproven(lacking, lacks[1:]))
        self.assertFalse(message.unproven.HasField("ruled_out"))
        self.assertIn("add a spatial order", str(messages.error_of_message(message)))

    def test_the_failures_that_stay_text_are_raised_again(self) -> None:
        for error, failure in (
            (
                UnspecifiedGeometry("v0: no separation"),
                lowering_pb2.Failure(
                    refused=lowering_pb2.Refused(
                        kind=lowering_pb2.Refused.GEOMETRY, text="v0: no separation"
                    )
                ),
            ),
            (
                Fault("the metric solver failed: x: a fault of the solver"),
                lowering_pb2.Failure(
                    refused=lowering_pb2.Refused(
                        kind=lowering_pb2.Refused.FAULT,
                        text="the metric solver failed: x: a fault of the solver",
                    )
                ),
            ),
            (
                CellError("rows is finished and can't change"),
                lowering_pb2.Failure(
                    invalid=lowering_pb2.Invalid(
                        kind=lowering_pb2.Invalid.CELL_ERROR,
                        text="rows is finished and can't change",
                    )
                ),
            ),
            (
                TechError("no layer m9"),
                lowering_pb2.Failure(
                    invalid=lowering_pb2.Invalid(
                        kind=lowering_pb2.Invalid.TECH_ERROR, text="no layer m9"
                    )
                ),
            ),
        ):
            with self.subTest(error=error):
                self.assertEqual(self.assert_raised_again(error), failure)

    def test_what_isnt_the_lowerings_failure_is_refused(self) -> None:
        conflict = _conflict()
        room = Room((RowGap("upper", "lower", 160, 475, False),))
        for error, refused in (
            (
                AssertionError("a bug"),
                r"^not a failure of the lowering's: AssertionError$",
            ),
            (KeyError("x"), r"^not a failure of the lowering's: KeyError$"),
            (
                ValueError("too many values to unpack"),
                r"^not a failure of the lowering's: ValueError$",
            ),
            (_Other("x"), r"^not a failure of the lowering's: _Other$"),
            (ConstraintError.of(conflict, room), r"^a ConstraintError with a room"),
            (
                ConstraintError.of(conflict).located(lambda name: name),
                r"^a ConstraintError with a room or what names its routing objects",
            ),
        ):
            with self.subTest(error=error):
                with self.assertRaisesRegex(TypeError, refused):
                    messages.failure_of(error)

    def test_the_way_back_refuses_what_the_failures_cant_hold(self) -> None:
        conflict = messages.failure_of(ConstraintError("unheld"))
        unspecified = lowering_pb2.Failure()
        unspecified.CopyFrom(conflict)
        unspecified.conflict.held = lowering_pb2.ConstraintFailure.HELD_UNSPECIFIED
        neither = lowering_pb2.Failure()
        neither.CopyFrom(conflict)
        neither.conflict.ClearField("held")
        lead = lowering_pb2.Failure()
        lead.CopyFrom(conflict)
        lead.conflict.lead = lowering_pb2.ConstraintFailure.LEAD_UNSPECIFIED
        points = messages.failure_of(Unanchored(["a.x", "b.y"]))
        points.unanchored.points[1].axis = lowering_pb2.ConflictRow.X
        fewer = messages.failure_of(Unanchored(["a.x", "b.y"]))
        del fewer.unanchored.points[0]
        corner = messages.failure_of(
            Unproven(Corner("u", "v", "m1", "n", 200, "space", 230), ())
        )
        corner.unproven.corner.kind = lowering_pb2.Corner.KIND_UNSPECIFIED
        by = messages.failure_of(
            Unproven(Unseparated("h", "m1", "n", "g", "m1", "n"), ())
        )
        by.unproven.unseparated.by = lowering_pb2.Unseparated.BY_UNSPECIFIED
        lacking = lowering_pb2.Failure()
        lacking.CopyFrom(by)
        lacking.unproven.ClearField("unseparated")
        refused = messages.failure_of(LayoutError("x"))
        refused.refused.kind = lowering_pb2.Refused.KIND_UNSPECIFIED
        invalid = messages.failure_of(CellError("x"))
        invalid.invalid.kind = lowering_pb2.Invalid.KIND_UNSPECIFIED
        for message, said in (
            (lowering_pb2.Failure(), r"^failure: its failure is unset$"),
            (unspecified, r"^failure\.conflict\.held: unspecified$"),
            (neither, r"^failure\.conflict: neither held nor conflict is set$"),
            (lead, r"^failure\.conflict\.lead: unspecified$"),
            (
                points,
                r"^failure\.unanchored\.points: \[\('a', 'x'\), \('b', 'x'\)\], "
                r"but its names give \[\('a', 'x'\), \('b', 'y'\)\]$",
            ),
            (fewer, r"^failure\.unanchored\.points: \[\('b', 'y'\)\], but its names"),
            (corner, r"^failure\.unproven\.corner\.kind: unspecified$"),
            (by, r"^failure\.unproven\.unseparated\.by: unspecified$"),
            (
                lacking,
                r"^failure\.unproven: its lacking \(corner, unfilled or unseparated\) "
                r"is unset$",
            ),
            (refused, r"^failure\.refused\.kind: unspecified$"),
            (invalid, r"^failure\.invalid\.kind: unspecified$"),
        ):
            with self.subTest(said=said):
                with self.assertRaisesRegex(ValueError, said):
                    messages.error_of_message(message)

    def test_the_texts_of_a_room_taken_are_written(self) -> None:
        text = (TESTDATA / "room.txtpb").read_text()
        for what, edit in message_edits.room_taken():
            with self.subTest(taken=what):
                message = text_format.Parse(text, lowering_pb2.Room())
                edit(message)
                room = messages.room_of_message(message)
                room.describe()
                str(ConstraintError.of(_conflict(), room).whatever_the_gaps())

    def test_a_text_is_refused_where_writing_it_fails_and_taken_where_not(
        self,
    ) -> None:
        # Against the text as written before the way back refused it, an
        # option read with `int()` and written from 1 with `str()`
        # (`_written_before`), and an excess in um with `/`: each of the
        # tables' refusals of a text fails to be written so but for the
        # deliberate exception, an option that `int()` reads but the lowering
        # never writes, which is written; and each failure and room that
        # they take is written so.
        self.assertEqual(sys.get_int_max_str_digits(), 4300)
        failure_text = (TESTDATA / "failure.txtpb").read_text()
        room_text = (TESTDATA / "room.txtpb").read_text()

        def failure(edit: Callable[[lowering_pb2.Failure], object]) -> None:
            message = text_format.Parse(failure_text, lowering_pb2.Failure())
            edit(message)
            messages.error_of_message(message)

        def room(edit: Callable[[lowering_pb2.Room], object]) -> None:
            message = text_format.Parse(room_text, lowering_pb2.Room())
            edit(message)
            found = messages.room_of_message(message)
            found.describe()
            str(ConstraintError.of(_conflict(), found).whatever_the_gaps())

        refusals: list[tuple[Callable[[], None], str]] = [
            *(
                (functools.partial(failure, edit), words)
                for edit, words in message_edits.failure_refused()
            ),
            *(
                (functools.partial(room, edit), words)
                for edit, words in message_edits.room_refused()
            ),
        ]
        texts = [(write, words) for write, words in refusals if "error's text" in words]
        self.assertGreaterEqual(len(texts), 17)
        with mock.patch.object(metric, "_option", _written_before):
            for write, words in texts:
                with self.subTest(refused=words[:120]):
                    with mock.patch.object(messages, "_check_text"):
                        if any(f"{n!r}," in words for n in _UNWRITTEN):
                            write()
                            continue
                        with self.assertRaises(
                            (ValueError, IndexError, OverflowError)
                        ) as raised:
                            write()
                        # Its writing's, not the decoding's.
                        self.assertNotRegex(str(raised.exception), r"^(failure|room)\.")
            for what, edit in message_edits.failure_taken():
                with self.subTest(taken=what):
                    failure(edit)
            for what, edit in message_edits.room_taken():
                with self.subTest(taken=what):
                    room(edit)


def _written_before(name: str) -> str:
    """A choice's binary's option from 1, as its text wrote it before the
    way back refused what it can't write: `int()` of its last part, then
    `str()`, each under CPython's default limit."""
    return str(int(name.rsplit(".", 1)[1]) + 1)


# The options that `int()` reads but the lowering never writes, which the
# way back refuses though their text is written, by decision
# (decisions/routing.md, "The lowering's requests and its results
# ... are messages ...").
_UNWRITTEN = ("$choice.v.+1", "$choice.v. 1", "$choice.v.1_0", "$choice.v.\u0661")

if __name__ == "__main__":
    unittest.main()
