"""Tests the room's request and the lowering's results as messages
(lowering.proto, messages.py) both ways: what some picture fixtures' first
requests and drawings drew (`Drawn`), on both PDKs, goes to its message and
back to an equal record and the same message; a failed lowering's room's
request and its room, a room with no gaps and its conflict, the rooms that
couldn't be determined, and a conflict with and without its factors, too;
and a conflict with every field away from its default, and one whose
certificate's factors pass 64 bits, which the solve gives; and the way back
refuses, naming the field, a conflict's factors that aren't one for each
row or a factor that isn't an integer in decimal, a row's axes or edges
that aren't what its terms give, a room's request without its conflict, and
a drawing's kept statement or order of another kind."""

from __future__ import annotations

import re
import unittest
from collections.abc import Callable
from typing import Any
from unittest import mock

from ic.ledare import units
from ic.ledare.layout import cell_pb2, statements_messages
from ic.ledare.layout.cell import NamedCut, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.graph import AccessBound
from ic.ledare.layout.routing.lowered import objects_of
from ic.ledare.layout.routing.lowering import lowering_pb2, messages, passes
from ic.ledare.layout.routing.lowering.failures import Undetermined
from ic.ledare.layout.routing.lowering.metric import (
    Conflict,
    ConstraintError,
    FrameGap,
    IntegerMetric,
    Room,
    Row,
    RowGap,
)
from ic.ledare.layout.routing.lowering.request import RoomRequest
from ic.ledare.layout.routing.lowering.results import Discovery, Drawn, Found
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import fixture_goldens
from ic.ledare.layout.statements import Ordered, SameMetal, Spaced, Widened
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Netlist, ground, inout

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
    """What each request of the lowering that ``drawn`` asks drew."""
    found: list[Drawn] = []
    first, drawing = passes.first, passes.drawing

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
        mock.patch.object(passes, "first", firsts),
        mock.patch.object(passes, "drawing", drawings),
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
        # them: the wires at the cell's edge, the cuts kept and chosen of
        # each way, the vias that statements name and the cuts that they
        # drew, and the discovery's groups.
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
            cuts_chosen=(("u", "x"), ("v", "one"), ("w", "y")),
            orders_chosen=(Ordered("p", "q", "left of", ("m2",)),),
            vias_found=frozenset({"v", "u"}),
            named_cuts=(NamedCut("v", cut),),
            orders_found=(Ordered("q", "p", "above"),),
            discovery=Discovery((("u", "v"),), (Found(candidates=((), ())),)),
        )
        self.assert_both_ways(drawn, messages.drawn_of_message)
        message = messages.message_of(drawn)
        self.assertEqual(list(message.vias_found), ["u", "v"])
        self.assertEqual(message.shapes[0].shape.source, cell_pb2.Shape.GENERATED)

    def test_a_failed_lowerings_room_request_and_room_go_both_ways(self) -> None:
        layout, native = _placed()
        request = lowered.request_of(
            layout.snapshot(), GRAPH, PINS, objects_of(native), widen=False
        )
        with self.assertRaises(ConstraintError) as raised:
            passes.first(request)
        error = raised.exception
        assert error.conflict is not None and error.crossings is not None
        room = RoomRequest(request, error.conflict, error.orders, error.crossings)
        self.assert_both_ways(room, messages.room_request_of_message)
        found = passes.room_of(room)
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
        names = tuple(f"x{i}" for i in range(65))
        rows = [
            Row((("x0", 1),), 0, None, "x0 at least zero"),
            *(
                Row(((f"x{i}", 1), (f"x{i - 1}", -2)), 0, None, f"x{i} doubles")
                for i in range(1, 65)
            ),
            Row((("x64", -1),), 1, None, "x64 below zero"),
        ]
        conflict = IntegerMetric(names, rows).conflict()
        assert conflict.factors is not None
        self.assertEqual(max(conflict.factors), 2**64)
        self.assert_both_ways(conflict, messages.conflict_of_message)
        message = messages.message_of(conflict)
        self.assertIn(str(2**64), list(message.factors.factors))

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
        drawn = Drawn((), (), 0, kept=(spaced,), orders_chosen=(order,))
        message = messages.message_of(drawn)
        self.assertEqual(messages.drawn_of_message(message), drawn)
        kept = lowering_pb2.Drawn()
        kept.CopyFrom(message)
        kept.kept.append(statements_messages.message_of(order))
        chosen = lowering_pb2.Drawn()
        chosen.CopyFrom(message)
        chosen.orders_chosen.append(statements_messages.message_of(spaced))
        no_discovery = lowering_pb2.Drawn()
        no_discovery.CopyFrom(message)
        no_discovery.ClearField("discovery")
        for wrong, refused in (
            (kept, r"^drawn\.kept\[1\]: Ordered, not a spacing, a width or a"),
            (chosen, r"^drawn\.orders_chosen\[1\]: Spaced, not an order$"),
            (no_discovery, r"^drawn\.discovery: unset$"),
        ):
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(ValueError, refused):
                    messages.drawn_of_message(wrong)


if __name__ == "__main__":
    unittest.main()
