"""Tests the lowering's two requests (`lowered.first`, `lowered.drawing`;
decisions/routing.md, "The lowering is a pure function from data to
data, ..."): where the solve moves the native rows, the first request
returns its decision as values (`Decision`), which, built again field by
field from those values, with the rows placed at its gaps by
`Snapshot.widened`, draws the cell that `lower`, the caller's side, draws;
the drawing request reads nothing of the first's in process but its
request; and the drawing request, with the first and its decision, goes
through its message and back (messages.py) and draws the same, and so does
each edit of its message that the records could hold otherwise and that
the lowering reads as it is, a decision's members that name the graph's
vias however they fall among its choices among them; one that names no
via is refused. The
decisions carry each field filled, between them: the cuts chosen and the
single-cut pass's choices, targets and stated vias, the gaps between
frames and the crossings of a matched band under equal coverage; a
drawing shares nothing that can change with its caller.
Where the solve leaves the rows where they stand, the first request draws.
The rows that a request holds are the lowering's own (`lowered.rows_of`):
what the lowering reads of the placement's, field by field, as values that
hold nothing of the placement's, their objects records with the role and
the net that the graph's order read from their names before (`Object`),
and the records of the blocks that rows of cells place, which reach the
request's message as the placement gave them (rows/matched_fixture.py).
A request names the order completion's rule, which the caller's side
fills (`lowered.RULE`). And what a lowering reports of its open choices
(`DrawnGraph.choices`), stated back by the statements that lowering.md
gives for each kind (pins.py's `pinning`), the gaps pinned, draws the same
shapes, on fixtures of rows and of frames, rooms of one cut layer and of
two: pinned equals derived of the report itself. The same on Ledare's cases
on Stick, a completion's orders, the arrays' rule's selection and what the
discovery found among them, are the cases' requests_test's
(ledare/layout/stick/cases), which shares this test's checks
(request_checks.py)."""

from __future__ import annotations

import copy
import dataclasses
import threading
import unittest
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from contextvars import Context, copy_context
from typing import Any
from unittest import mock

from ledare import units
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    Snapshot,
    auto,
    single_cuts,
)
from ledare.layout.routing import graph as core
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import DrawnGraph, objects_of
from ledare.layout.routing.lowering import (
    lowering_pb2,
    messages,
    request_checks,
)
from ledare.layout.routing.lowering.metric import ConstraintError, Room
from ledare.layout.routing.lowering.request import Drawing, Request, RoomRequest
from ledare.layout.routing.lowering.request_checks import (
    Lowering,
    on,
    stated_back,
)
from ledare.layout.routing.lowering.results import (
    Decision,
    Drawn,
)
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.rows import matched_fixture
from ledare.layout.statements import TwoCuts
from ledare.layout.stick.cases import case_drawing
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import moderate_match
from ledare.schematic.schematic import Block, Netlist, ground, inout

# x's m2 track w, 4 um wide, between two pins beyond the rows, which an
# order holds between the upper row and the lower: the rows' gap, auto,
# widens for it.
ROWS = core.Graph(
    (core.Pin("w0", "w0"), core.Pin("w1", "w1")),
    (core.Segment("w", "m2", "w0", "w1", "right"),),
    orders=(SpatialOrder("top_to_bottom", ("row.upper", "w", "row.lower")),),
    widths=(core.Width("wide", ("x",), 4000, ("m2",)),),
)
ROWS_PINS = {
    "w0": Shape("m2", Rect(-12000, -8000, -8000, 12000), "x"),
    "w1": Shape("m2", Rect(8000, -8000, 12000, 12000), "x"),
}

# x's m2 column w, 4 um wide, between two pins below and above the frames,
# which an order holds between the left frame's row and the right's: the
# frames' gap, auto, widens for it.
FRAMES = core.Graph(
    (core.Pin("w0", "w0"), core.Pin("w1", "w1")),
    (core.Segment("w", "m2", "w0", "w1", "up"),),
    orders=(SpatialOrder("left_to_right", ("row.left", "w", "row.right")),),
    widths=(core.Width("wide", ("x",), 4000, ("m2",)),),
)
FRAMES_PINS = {
    "w0": Shape("m2", Rect(-8000, -12000, 20000, -8000), "x"),
    "w1": Shape("m2", Rect(-8000, 16000, 20000, 20000), "x"),
}


# ROWS with x's m2 track from vias at its ends, its pins m1: v, which a
# statement keeps one cut, and u, whose cuts the solve chooses.
VIAS = core.Graph(
    (
        core.Pin("w0", "w0"),
        core.Pin("w1", "w1"),
        core.Via("v", "m1", "m2", at="w0"),
        core.Via("u", "m1", "m2", at="w1"),
    ),
    (core.Segment("w", "m2", "v", "u", "right"),),
    orders=ROWS.orders,
    widths=ROWS.widths,
)
VIAS_PINS = {name: Shape("m1", pin.rect, "x") for name, pin in ROWS_PINS.items()}

# VIAS with its track on m3, its vias' stacks of two cuts each, via1 and
# via2, whose choices' options take both.
STACKED = core.Graph(
    (
        core.Pin("w0", "w0"),
        core.Pin("w1", "w1"),
        core.Via("v", "m1", "m3", at="w0"),
        core.Via("u", "m1", "m3", at="w1"),
    ),
    (core.Segment("w", "m3", "v", "u", "right"),),
    orders=ROWS.orders,
    widths=(core.Width("wide", ("x",), 4000, ("m3",)),),
)


def _block(pdk: pdks.Pdk) -> Block:
    """M1 and M2, each a diode of two fingers."""
    device = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", device, d="y", g="y", s="vss", b="vss")
    return netlist.build("requests", [inout("x"), inout("y"), ground("vss")])


def _rows(gap: int | None = None) -> tuple[Layout, NativeRows]:
    """M1 above M2 and vss's tap on gf180mcuD, M1's gap to M2 pinned at
    ``gap`` nm, or auto where None."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(_block(pdk), pdk)
    native = layout.place_declarations(
        case_drawing.declarations(
            case_drawing.transistors("upper", "M1", sd="down"),
            case_drawing.transistors("lower", "M2", sd="up"),
            case_drawing.taps("vss", "vss"),
            gaps=[case_drawing.least() if gap is None else gap, 0],
        )
    )
    return layout, native


def _frames() -> tuple[Layout, NativeRows]:
    """M1 and its tap in a frame left of M2 and its, on gf180mcuD, the gap
    between the frames auto."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(_block(pdk), pdk)
    native = layout.place_declarations(
        case_drawing.frames(
            case_drawing.frame(
                "one",
                case_drawing.transistors("left", "M1", sd="down"),
                case_drawing.taps("lt", "vss"),
            ),
            case_drawing.frame(
                "two",
                case_drawing.transistors("right", "M2", sd="down"),
                case_drawing.taps("rt", "vss"),
            ),
            gaps=[case_drawing.least()],
            align="top",
        )
    )
    return layout, native


def _capacitors() -> NativeRows:
    """A MIM capacitor's row above a diode's and vss's tap on gf180mcuD:
    rows whose capacitor's plates have spaces of their own
    (`object_spaces`)."""
    pdk = pdks.load("gf180mcuD")
    netlist = Netlist()
    mim = pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
    netlist.add("C1", mim, a="x", b="vss")
    device = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    block = netlist.build("capacitor", [inout("x"), ground("vss")])
    layout = Layout(block, pdk)
    return layout.place_declarations(
        case_drawing.declarations(
            case_drawing.capacitors("cc", "C1", contacts="left"),
            case_drawing.transistors("diode", "M1", sd="down"),
            case_drawing.taps("vss", "vss"),
        )
    )


def _matched() -> tuple[Layout, NativeRows]:
    """M1 and M2, a matched pair from the moderate preset up, diodes of two
    fingers each, in one row, above vss's tap, above M3, a diode of one
    finger, on gf180mcuD, the pair's gap to the tap auto."""
    pdk = pdks.load("gf180mcuD")
    core_class = pdk.device_class("core")
    pair = core_class.nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", pair, d="a", g="a", s="vss", b="vss")
    netlist.add("M2", pair, d="b", g="b", s="vss", b="vss")
    one = core_class.nmos(w=units.um(2), l=units.um(1))
    netlist.add("M3", one, d="x", g="x", s="vss", b="vss")
    netlist.add_intents(*moderate_match(("M1", "M2")))
    ports = [inout("a"), inout("b"), inout("x"), ground("vss")]
    layout = Layout(netlist.build("matched", ports), pdk)
    native = layout.place_declarations(
        case_drawing.declarations(
            case_drawing.transistors("pair", "M1", "M2", sd="down"),
            case_drawing.taps("vss", "vss"),
            case_drawing.transistors("lower", "M3", sd="up"),
            gaps=[case_drawing.least(), 1000],
        )
    )
    return layout, native


def _equal(native: NativeRows) -> tuple[core.Graph, dict[str, Shape]]:
    """Two m3 columns of x across the pair's gates under the same metal by
    equal coverage, their ends windows within the pair's row, a's x fixed
    over M1's first gate and b's free across M2's, so that both cross the
    band (same_metal_test's EqualTest); and x's m2 track, 4 um wide, which
    an order holds between the pair's row and the tap's, which widens."""
    pair = next(r for r in native.rows if r.declaration.name == "pair").envelope
    below, above = (pair.y0, pair.y0 + 280), (pair.y1 - 300, pair.y1)
    pins = {
        "pa": Shape("m3", Rect(-2500, below[0], -2220, below[1]), "x"),
        "qa": Shape("m3", Rect(-2500, above[0], -2220, above[1]), "x"),
        "pb": Shape("m3", Rect(0, below[0], 3000, below[1]), "x"),
        "qb": Shape("m3", Rect(0, above[0], 3000, above[1]), "x"),
        "w0": Shape("m2", Rect(-12000, -8000, -8000, 16000), "x"),
        "w1": Shape("m2", Rect(8000, -8000, 12000, 16000), "x"),
    }
    graph = core.Graph(
        tuple(core.Pin(name, name) for name in pins),
        (
            core.Segment("a", "m3", "pa", "qa", "up"),
            core.Segment("b", "m3", "pb", "qb", "up"),
            core.Segment("w", "m2", "w0", "w1", "right"),
        ),
        orders=(SpatialOrder("top_to_bottom", ("row.pair", "w", "row.vss")),),
        widths=(core.Width("wide", ("x",), 4000, ("m2",)),),
        same_metals=(core.SameMetal("off", ("M1", "M2"), "equal"),),
    )
    return graph, pins


def _drawing_message(given: Lowering) -> lowering_pb2.Drawing:
    """``given``'s drawing request as its message: its first request, the
    decision that this returns, and the rows placed at its gaps."""
    request = lowered.request_of(given.snapshot, given.graph, given.pins, given.objects)
    decision = lowered.first(request)
    assert isinstance(decision, Decision)
    placed = given.snapshot.widened(decision.gaps, decision.apart)
    assert placed.native_rows is not None
    return messages.message_of(
        Drawing(
            request,
            decision,
            lowered.rows_of(placed.native_rows),
            tuple(placed.shapes),
            placed.extent,
        )
    )


def _edited(
    written: lowering_pb2.Drawing, edit: Callable[[Any], object]
) -> lowering_pb2.Drawing:
    """A copy of ``written``, edited."""
    message = lowering_pb2.Drawing()
    message.CopyFrom(written)
    edit(message)
    return message


class RequestsTest(request_checks.DecisionChecks):
    def test_what_the_messages_take_is_drawn(self) -> None:
        # The edits of a drawing request's message that its records could
        # hold otherwise and that the lowering reads as they are
        # (messages.py), on STACKED's on the rows: each decoded, encoded
        # back to the same message, and drawn by the drawing request.
        layout, native = _rows()
        written = _drawing_message(on(layout, native, STACKED, VIAS_PINS))
        two = [
            i
            for i, c in enumerate(written.decision.choices)
            if len(c.options[0].ways) == 2
        ]
        self.assertTrue(two, "a choice whose options take two cuts")
        self.assertEqual(
            [[m.via for m in c.members] for c in written.decision.choices],
            [["v"], ["u"]],
        )
        rows = written.first.placed.native_rows
        self.assertTrue(rows.objects and rows.reaches and len(rows.stated) == 2)

        def both(edit: Callable[[Any], object]) -> Callable[[Any], object]:
            """``edit`` of the first request's rows and the drawing's."""
            return lambda m: [
                edit(r) for r in (m.first.placed.native_rows, m.native_rows)
            ]

        def reordered(m: Any) -> None:
            # Another option, the first's cuts in the other order.
            options = m.decision.choices[two[0]].options
            ways = [(w.cut, w.way) for w in options[0].ways]
            options.add().ways.extend(
                lowering_pb2.CutWay(cut=c, way=w) for c, w in reversed(ways)
            )

        def stepped(r: Any) -> None:
            # A row whose limit steps once, to its first reach, named none.
            step = r.stepped.add(row="gone").steps.add(limit=r.reaches[0].most)
            step.reach.CopyFrom(r.reaches[0])

        def differing(m: Any) -> None:
            # The first option's second cut another way than its first.
            ways = m.decision.choices[two[0]].options[0].ways
            ways[1].way = 2 if ways[0].way == 1 else 1

        def twice(m: Any) -> None:
            # The first choice's member twice.
            members = m.decision.choices[0].members
            members.add().CopyFrom(members[0])

        def in_two(m: Any) -> None:
            # The first choice's member the second's too.
            m.decision.choices[1].members.add().CopyFrom(
                m.decision.choices[0].members[0]
            )

        for name, edit in (
            ("an option's cuts in another order", reordered),
            ("ways that differ at an option's cuts", differing),
            (
                "a chosen option of no choice",
                lambda m: m.decision.chosen.add(choice="w", option=7),
            ),
            (
                "a pair of one via",
                lambda m: m.decision.clusters.pairs.add(layer="via9", vias=["w"]),
            ),
            (
                "a via held apart from no holder's cuts",
                lambda m: m.decision.clusters.before.add(via="w", layer="via9"),
            ),
            ("no gap stated", both(lambda r: r.ClearField("stated"))),
            (
                "an object's row that names none",
                both(lambda r: setattr(r.objects[0], "row", "gone")),
            ),
            ("a step's row that names none", both(stepped)),
            (
                "a row's frame where no frames stand",
                both(lambda r: [setattr(x, "frame", "f") for x in r.rows]),
            ),
            (
                "an alignment where no frames stand",
                both(lambda r: r.align.rows.rows.append("gone")),
            ),
            # A decision's members that name the graph's vias, however they
            # fall among its choices, as the drawing checks its members.
            ("a member twice in its choice", twice),
            ("a via of two choices", in_two),
            (
                "a choice of no member",
                lambda m: m.decision.choices[0].ClearField("members"),
            ),
            (
                "a via of no choice",
                lambda m: setattr(m.decision.choices[0].members[0], "via", "u"),
            ),
        ):
            with self.subTest(name):
                message = _edited(written, edit)
                decoded = messages.drawing_of_message(message)
                self.assertEqual(messages.message_of(decoded), message)
                self.assertIsInstance(lowered.drawing(decoded), Drawn)
        # The drawing request pins the rows, so that it reads neither the
        # steps nor the stated gaps: those two edits through the first
        # request too, which reads each. A step whose row names none limits
        # nothing, so the first request decides or draws; with no gap
        # stated, every gap is pinned as placed, where the track doesn't fit.
        for name, edit in (
            ("a step's row that names none", both(stepped)),
            ("no gap stated", both(lambda r: r.ClearField("stated"))),
        ):
            with self.subTest(name, request="first"):
                first = messages.drawing_of_message(_edited(written, edit)).first
                if name == "no gap stated":
                    with self.assertRaisesRegex(ConstraintError, "as placed, pinned"):
                        lowered.first(first)
                else:
                    self.assertIsInstance(lowered.first(first), (Decision, Drawn))

    def test_a_member_that_names_no_via_is_refused(self) -> None:
        # A decision's choice whose member names no via of the graph, but no
        # node, a pin or a segment, which the draw pass read as a via's, a
        # KeyError, on STACKED's on the rows.
        layout, native = _rows()
        written = _drawing_message(on(layout, native, STACKED, VIAS_PINS))
        first = written.decision.choices[0].name
        for member in ("absent", "w0", "w"):
            with self.subTest(member=member):
                message = _edited(
                    written,
                    lambda m, member=member: setattr(
                        m.decision.choices[0].members[0], "via", member
                    ),
                )
                decoded = messages.drawing_of_message(message)
                with self.assertRaises(LayoutError) as raised:
                    lowered.drawing(decoded)
                self.assertEqual(
                    str(raised.exception),
                    f"{decoded.first.circuit.name}: the decision's choice {first!r} "
                    f"has member {member!r}, which names no via of the graph",
                )

    def test_a_decision_built_again_draws_the_rows_cell(self) -> None:
        layout, native = _rows()
        decision = self.assert_drawn_by_the_decision(
            on(layout, native, ROWS, ROWS_PINS)
        )
        upper, lower = native.rows[:2]
        self.assertGreater(decision.gaps[0], upper.envelope.y0 - lower.envelope.y1)

    def test_a_decision_built_again_draws_the_frames_cell(self) -> None:
        layout, native = _frames()
        decision = self.assert_drawn_by_the_decision(
            on(layout, native, FRAMES, FRAMES_PINS)
        )
        left, right = native.frames
        placed = right.envelope.x0 - left.envelope.x1
        self.assertGreater(decision.apart[0], placed)
        # The decision names the rows and the frames whose offsets the solve
        # decides, by the client's names: every row but the first frame's
        # bottom one, lt, which stays where it stands, as does the first
        # frame; and frame two across by as much as the gap between the
        # frames widens, the first frame standing where it stood.
        self.assertEqual(
            [r.declaration.name for r in native.rows], ["left", "lt", "right", "rt"]
        )
        self.assertEqual(list(decision.row_offsets), ["left", "right", "rt"])
        self.assertEqual(
            dict(decision.frame_offsets),
            {"two": right.offset + decision.apart[0] - placed},
        )

    def test_a_decision_with_stated_vias_draws_the_rows_cell(self) -> None:
        # VIAS on the rows, v stated to keep one cut: the decision's stated
        # vias, and v's choice of one cut among its choices.
        layout, native = _rows()
        layout.state(single_cuts("x", at="v", why="a test of the stated vias"))
        decision = self.assert_drawn_by_the_decision(
            on(layout, native, VIAS, VIAS_PINS)
        )
        self.assertEqual(decision.stated, frozenset({"v"}))
        self.assertIn("v", {c.name for c in decision.choices})

    def test_a_decision_with_crossings_draws_the_pairs_cell(self) -> None:
        # Equal coverage over the matched pair, both columns crossing its
        # band: the decision's crossings, which the draw pass holds.
        layout, native = _matched()
        graph, pins = _equal(native)
        decision = self.assert_drawn_by_the_decision(on(layout, native, graph, pins))
        self.assertEqual({c.owner for c in decision.crossings}, {"a", "b"})

    def test_rows_that_the_solve_leaves_are_drawn_by_the_first_request(self) -> None:
        # The rows pinned where the track fits: no decision, and the first
        # request draws what `lower` draws.
        layout, native = _rows()
        decision = lowered.first(
            lowered.request_of(layout.snapshot(), ROWS, ROWS_PINS, objects_of(native))
        )
        assert isinstance(decision, Decision)
        at, placed = _rows(decision.gaps[0])
        snapshot = at.snapshot()
        lowering = (snapshot, ROWS, ROWS_PINS, objects_of(placed))
        drawn = lowered.first(lowered.request_of(*lowering))
        assert isinstance(drawn, Drawn)
        self.assertEqual(
            lowered._drawn_graph(drawn, snapshot), lowered.lower(*lowering)
        )


class StatedBackTest(request_checks.StatedBackChecks):
    """What a first request's lowering reports of its open choices
    (`DrawnGraph.choices`), stated back into it (`_stated_back`), draws the
    same shapes at the same points, and reports each choice as stated: the
    property that lets a client pin what the solve chose, as the
    derived-gaps tests hold of the layouts' records (decisions/
    routing.md, "The lowering's input, the IR and the statements,
    ..."). A report that named a gap of the rows as the first request
    placed them, a room's other way, or an order's other relation would pin
    other shapes."""

    def test_the_rows_gap_and_each_ways_rooms_stated_back_draw_the_same(
        self,
    ) -> None:
        # VIAS on the rows: the gap between upper and lower, auto, which the
        # solve widens for x's wide track, reported where the drawing
        # request stood the rows, not where the first request placed them;
        # and u's and v's rooms of one cut layer, each a choice of the
        # solve's, reported by the default mode (auto). STACKED's rooms take
        # both of their stacks' cut layers.
        for name, graph in (("vias", VIAS), ("stacked", STACKED)):
            with self.subTest(name):
                layout, native = _rows()
                upper, lower = native.rows[:2]
                placed = upper.envelope.y0 - lower.envelope.y1
                derived, _ = self.assert_stated_back(
                    on(layout, native, graph, VIAS_PINS)
                )
                (widened, pinned) = derived.choices.gaps
                self.assertEqual((widened.stated, pinned.stated), (auto, 0))
                self.assertGreater(widened.nm, placed)
                self.assertEqual(
                    {r.choice: r.mode for r in derived.choices.rooms},
                    {"u": "auto", "v": "auto"},
                )
                cuts = {"via1"} if graph is VIAS else {"via1", "via2"}
                self.assertEqual(
                    {v.via: v.cuts for r in derived.choices.rooms for v in r.vias},
                    {"u": cuts, "v": cuts},
                )

    def test_a_stated_room_is_reported_stated_and_left_as_it_is(self) -> None:
        # VIAS with v's one cut stated: v's room stated, u's the solve's,
        # each reported so, and u's alone stated back.
        layout, native = _rows()
        layout.state(single_cuts("x", at="v", why="a test of the stated vias"))
        derived, _ = self.assert_stated_back(on(layout, native, VIAS, VIAS_PINS))
        self.assertEqual(
            {r.choice: (r.way, r.mode) for r in derived.choices.rooms},
            {"u": ("y", "auto"), "v": ("one", "stated")},
        )

    def test_a_via_that_two_choices_name_is_reported_in_the_room_that_drew_it(
        self,
    ) -> None:
        # VIAS's drawing request, its decision's choice v kept and v added
        # to the later choice u, v's option x and u's y: the footprints read
        # a via of two choices by the later, so both draw y, each via's way
        # its room's; and the report gives the one room that drew them, u's,
        # which stated back draws the same shapes. The choices' own
        # memberships would report v's room at x too, which no via drew,
        # whose statement contradicts u's.
        layout, native = _rows()
        given = on(layout, native, VIAS, VIAS_PINS)
        written = _drawing_message(given)
        decision = written.decision
        (u,) = (c for c in decision.choices if c.name == "u")
        u.members.add(via="v", cuts=["via1"])
        # Each by its place among its every way: x, y and one cut.
        options = {"v": 0, "u": 1}
        for chosen in decision.chosen:
            chosen.option = options[chosen.choice]
        drawing = messages.drawing_of_message(written)
        drawn = lowered.drawing(drawing)
        assert isinstance(drawn, Drawn)
        self.assertEqual(drawn.choices.ways(), {"u": "y", "v": "y"})
        self.assertEqual(
            [
                (r.choice, tuple(v.via for v in r.vias), r.way)
                for r in drawn.choices.rooms
            ],
            [("u", ("u", "v"), "y")],
        )
        again = stated_back(given, drawn.choices)
        stated = lowered.lower(again.snapshot, again.graph, again.pins, again.objects)
        self.assertEqual(stated.points, drawn.points)
        self.assertEqual(stated.shapes, drawn.shapes)

    def test_a_room_that_a_drawing_request_narrows_to_one_way_is_pinned(
        self,
    ) -> None:
        # VIAS's drawing request, its first request stating nothing, its
        # decision's choice u offered two cuts along x alone, taken so,
        # where the open solve takes y: the drawing reports u's room at x,
        # of one way by its mode, which no statement gives (`stated`
        # False). Stated back, `pinning` states it, and the lowering draws
        # the same points and shapes, u's stated now. A pinning that took a
        # room of one way for the layout's own would leave u to the solve,
        # which takes y, its cuts other rectangles. The decision is the
        # first request's with u stated so, whose point, which the drawing
        # draws, is its decide pass's with u at x; its first request is
        # then the layout's, which states nothing.
        layout, native = _rows()
        given = on(layout, native, VIAS, VIAS_PINS)
        derived = lowered.lower(given.snapshot, given.graph, given.pins, given.objects)
        self.assertEqual(derived.choices.ways()["u"], "y")
        (taken,) = (r for r in derived.choices.rooms if r.choice == "u")
        at_x = TwoCuts(at=tuple(v.via for v in taken.vias), along="x")
        written = _drawing_message(
            dataclasses.replace(given, snapshot=given.snapshot.state(at_x))
        )
        written.first.CopyFrom(
            messages.message_of(
                lowered.request_of(
                    given.snapshot, given.graph, given.pins, given.objects
                )
            )
        )
        decision = written.decision
        (u,) = (c for c in decision.choices if c.name == "u")
        self.assertEqual(
            [[w.way for w in o.ways] for o in u.options],
            [[lowering_pb2.CutChoice.X] * len(u.options[0].ways)],
        )
        # By its place among its every way: x, y and one cut.
        (chosen,) = (c for c in decision.chosen if c.choice == "u")
        self.assertEqual(chosen.option, 0)
        drawn = lowered.drawing(messages.drawing_of_message(written))
        assert isinstance(drawn, Drawn)
        (room,) = (r for r in drawn.choices.rooms if r.choice == "u")
        self.assertEqual((room.way, room.mode, room.stated), ("x", "stated", False))
        again = stated_back(given, drawn.choices)
        stated = lowered.lower(again.snapshot, again.graph, again.pins, again.objects)
        self.assertEqual(stated.points, drawn.points)
        self.assertEqual(stated.shapes, drawn.shapes)
        (room,) = (r for r in stated.choices.rooms if r.choice == "u")
        self.assertEqual((room.way, room.stated), ("x", True))

    def test_the_frames_gaps_stated_back_draw_the_same(self) -> None:
        # FRAMES: the gap between the two frames, auto, which the solve
        # widens for x's wide column, and each frame's gap between its row
        # and its tap, reported by their frames.
        layout, native = _frames()
        left, right = native.frames
        derived, _ = self.assert_stated_back(on(layout, native, FRAMES, FRAMES_PINS))
        (between,) = derived.choices.frame_gaps
        self.assertEqual((between.left, between.right), ("one", "two"))
        self.assertGreater(between.nm, right.envelope.x0 - left.envelope.x1)
        self.assertEqual(
            [(g.upper, g.lower, g.frame) for g in derived.choices.gaps],
            [("left", "lt", "one"), ("right", "rt", "two")],
        )

    def test_the_matched_rows_gaps_stated_back_draw_the_same(self) -> None:
        # The matched pair's columns under equal coverage, whose pins stand
        # within the pair's row and move with it: the gap that the solve
        # widens and the one that the layout pins, 1000 nm.
        layout, native = _matched()
        graph, pins = _equal(native)
        derived, _ = self.assert_stated_back(
            on(layout, native, graph, pins), lambda placed: _equal(placed)[1]
        )
        self.assertEqual([g.stated for g in derived.choices.gaps], [auto, 1000])


class PathsTest(request_checks.ProgramChecks):
    """The program's paths, on readable constructions, through its public
    messages alone: the :lower target, run as a process of its own."""

    def test_alignment_tail_and_inner_frame_entries_preserve_the_drawn_column(
        self,
    ) -> None:
        # The column is 4000 nm wide, with a layerless bound on each side.
        # Its two clearances are exactly the drawn m2 space; frame
        # alignment entries after the frames, and non-end entries in a
        # frame's row list, do not change those physical bounds.
        layout, native = _frames()
        given = on(layout, native, FRAMES, FRAMES_PINS)
        objects = {
            n: dataclasses.replace(o, layers=()) for n, o in objects_of(native).items()
        }
        request = lowered.request_of(given.snapshot, given.graph, given.pins, objects)
        decision = self.program("first", request)
        assert isinstance(decision, Decision)
        placed = given.snapshot.widened(decision.gaps, decision.apart)
        assert placed.native_rows is not None
        written = messages.message_of(
            Drawing(
                request,
                decision,
                lowered.rows_of(placed.native_rows),
                tuple(placed.shapes),
                placed.extent,
            )
        )
        space = layout.tech.drawn_space("m2")
        for edit in ("alignment tail", "inner entry"):
            message = copy.deepcopy(written)
            for rows in (message.first.placed.native_rows, message.native_rows):
                if edit == "alignment tail":
                    rows.ClearField("align")
                    rows.align.rows.rows.extend(("lt", "rt", "gone"))
                else:
                    rows.frames[0].rows.insert(1, "gone")
            decoded = messages.drawing_of_message(message)
            self.assertEqual(messages.message_of(decoded), message)
            self.assertIsInstance(
                self.program("first", decoded.first), (Decision, Drawn)
            )
            found = self.program("drawing", decoded)
            assert isinstance(found, Drawn)
            (column,) = [
                shape.rect
                for owner, shape in found.shapes
                if owner == "w" and shape.layer == "m2"
            ]
            left = next(
                r for r in placed.native_rows.rows if r.declaration.name == "left"
            )
            right = next(
                r for r in placed.native_rows.rows if r.declaration.name == "right"
            )
            self.assertEqual(column.width, 4000)
            self.assertEqual(
                (column.x0 - left.envelope.x1, right.envelope.x0 - column.x1),
                (space, space),
            )

    def test_stated_vias_and_a_pinned_first_drawing(self) -> None:
        # v's room is stated to be one cut's; u's tall pin makes y its
        # line, so two along y avoid line ends before wire length counts.
        layout, native = _rows()
        layout.state(single_cuts("x", at="v", why="exercise a stated room"))
        decision, drawn = self.decided(on(layout, native, VIAS, VIAS_PINS))
        # chosen indexes the decide pass's every-way list: x, y, one,
        # even where a statement leaves a single-cut choice one option.
        self.assertEqual(
            (decision.stated, dict(decision.chosen)),
            (frozenset({"v"}), {"v": 2, "u": 1}),
        )
        # Pinning the decided gap changes no choice: the first request
        # now draws, on the same rows, with the same rooms and metal.
        pinned, rows = _rows(decision.gaps[0])
        pinned.state(single_cuts("x", at="v", why="exercise a stated room"))
        first = self.program(
            "first",
            lowered.request_of(pinned.snapshot(), VIAS, VIAS_PINS, objects_of(rows)),
        )
        assert isinstance(first, Drawn)
        self.assertEqual(
            (first.shapes, first.choices.ways()), (drawn.shapes, drawn.choices.ways())
        )

    def test_frames_decide_the_room_for_one_column(self) -> None:
        # A 4 um column between layerless row bounds needs its drawn m2
        # space on both sides. The span objective leaves exactly that gap;
        # each frame moves whole, and the draw pass keeps the column wide.
        layout, native = _frames()
        given = dataclasses.replace(
            on(layout, native, FRAMES, FRAMES_PINS),
            objects={
                n: dataclasses.replace(o, layers=())
                for n, o in objects_of(native).items()
            },
        )
        decision, drawn = self.decided(given)
        self.assertEqual(decision.apart, (4000 + 2 * layout.tech.drawn_space("m2"),))
        self.assertEqual([s.rect.width for n, s in drawn.shapes if n == "w"], [4000])

    def test_a_matched_bands_crossings_survive_the_drawing_request(self) -> None:
        # Both columns span the pair's gates in y. Equal coverage moves b
        # along x; neither becomes a keep-off when the rows move for w.
        layout, native = _matched()
        graph, pins = _equal(native)
        decision, drawn = self.decided(on(layout, native, graph, pins))
        self.assertEqual(
            {(c.owner, c.layer, c.band.row, c.band.frame) for c in decision.crossings},
            {("a", "m3", "$row.pair", "$zero"), ("b", "m3", "$row.pair", "$zero")},
        )
        # pa's 280 nm window fixes column a at its centre, which stays
        # there after the rows move for w.
        at = {n: (x, y) for n, x, y in drawn.points}
        self.assertEqual(at["pa"][0], -2360)

    def test_the_reversed_rule_reverses_a_readable_pair_of_tracks(self) -> None:
        # Two horizontal m2 tracks have the same x windows: neither fits
        # left of the other. Their wire lengths tie; the first by-line
        # relation wins. Reversing the offered relations puts b above a.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(_block(pdk), pdk)
        graph = core.Graph(
            tuple(core.Pin(n, n) for n in ("a0", "a1", "b0", "b1")),
            (
                core.Segment("a", "m2", "a0", "a1", "right"),
                core.Segment("b", "m2", "b0", "b1", "right"),
            ),
        )
        pins = {
            f"{wire}{end}": Shape("m2", Rect(x, 0, x + 280, 4000), net)
            for wire, net in (("a", "x"), ("b", "y"))
            for end, x in ((0, 0), (1, 2000))
        }
        request = lowered.request_of(layout.snapshot(), graph, pins, {})
        for rule, low, high in (("rule", "b", "a"), ("reversed", "a", "b")):
            with self.subTest(rule=rule):
                drawn = self.program(
                    "first", dataclasses.replace(request, completion=rule)
                )
                assert isinstance(drawn, Drawn)
                self.assertEqual(
                    [(o.direction, o.items) for o in drawn.orders],
                    [("bottom_to_top", (low, high))],
                )

    def test_a_row_offset_named_y_is_no_y_coordinate_to_the_room(self) -> None:
        # The rows' order holds y above lower, but the authored order
        # demands lower above y. Only row offsets conflict, no coordinate
        # across rows: there is no room to recommend, whatever their name.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(_block(pdk), pdk)
        native = layout.place_declarations(
            case_drawing.declarations(
                case_drawing.transistors("y", "M1", sd="down"),
                case_drawing.transistors("lower", "M2", sd="up"),
                case_drawing.taps("vss", "vss"),
                gaps=[case_drawing.least(), case_drawing.least()],
            )
        )
        graph = dataclasses.replace(
            ROWS,
            orders=(
                SpatialOrder("top_to_bottom", ("row.lower", "row.y"), name="crossed"),
            ),
        )
        request = lowered.request_of(
            layout.snapshot(), graph, ROWS_PINS, objects_of(native)
        )
        with self.assertRaises(ConstraintError) as raised:
            self.program("first", request)
        error = raised.exception
        assert error.conflict is not None and error.crossings is not None
        self.assertEqual(
            {frozenset(r.terms) for r in error.conflict.rows},
            {
                frozenset({("$row.y", 1), ("$row.lower", -1)}),
                frozenset({("$row.lower", 1), ("$row.y", -1)}),
            },
        )
        # Adding the two rows cancels both offsets and asks for a
        # positive separation: widening cannot turn the rows round.
        self.assertGreater(sum(r.lower for r in error.conflict.rows), 0)
        self.assertEqual({axis for r in error.conflict.rows for axis in r.axes}, {""})
        self.assertIsNone(
            self.program(
                "room",
                RoomRequest(request, error.conflict, error.orders, error.crossings),
            )
        )

    def test_the_needed_room_keeps_pinned_gaps_and_none_without_rows(self) -> None:
        # A 4 um track between layerless row bounds needs its m2 space on
        # either side. The envelopes extend beyond those bounds, already
        # leaving part of that space. The failed request's room frees the
        # pinned gap;
        # needed_room keeps it pinned, so returns a conflict instead.
        layout, native = _rows(0)
        objects = {
            n: dataclasses.replace(o, layers=()) for n, o in objects_of(native).items()
        }
        request = lowered.request_of(
            layout.snapshot(), ROWS, ROWS_PINS, objects, widen=False
        )
        with self.assertRaises(ConstraintError) as raised:
            self.program("first", request)
        error = raised.exception
        assert error.conflict is not None and error.crossings is not None
        room = self.program(
            "room", RoomRequest(request, error.conflict, error.orders, error.crossings)
        )
        assert isinstance(room, Room) and room.gaps is not None
        upper, lower, bottom = native.rows
        extra = (
            objects["row.upper"].rect.y0
            - upper.envelope.y0
            + lower.envelope.y1
            - objects["row.lower"].rect.y1
        )
        self.assertEqual(
            [(g.upper, g.lower, g.least) for g in room.gaps],
            [
                ("upper", "lower", 4000 + 2 * layout.tech.drawn_space("m2") - extra),
                ("lower", "vss", lower.envelope.y0 - bottom.envelope.y1),
            ],
        )
        needed = self.program("needed_room", request)
        assert isinstance(needed, Room) and needed.conflict is not None
        self.assertIsNone(needed.gaps)
        # This conflict is the track's y between the two pinned offsets,
        # not a failure of an unrelated coordinate or of the bottom gap.
        self.assertEqual(
            {n for r in needed.conflict.rows for n, _ in r.terms},
            {"w0.y", "$row.upper", "$row.lower"},
        )
        bare = Layout(layout.schematic, pdk=layout.pdk)
        self.assertIsNone(
            self.program(
                "needed_room",
                lowered.request_of(
                    bare.snapshot(), core.Graph(ROWS.nodes, ROWS.segments), ROWS_PINS
                ),
            )
        )


class RowsOfTest(request_checks.RowsOfChecks):
    """The lowering's rows (`lowered.rows_of`) on a stack of rows, on frames
    side by side and on a capacitor's row; on Ledare's cases, the cases'
    requests_test's (ledare/layout/stick/cases)."""

    def natives(self) -> dict[str, NativeRows]:
        return {
            "rows": _rows()[1],
            "frames": _frames()[1],
            "capacitors": _capacitors(),
            "matched": matched_fixture.placed(Tech(pdks.load("gf180mcuD"))),
        }


class RecordsTest(unittest.TestCase):
    """The records of the blocks that rows of cells place (rows/matched.rs)
    through the lowering's request: `lowered.rows_of` takes them, and the
    request's message carries them as the placement's result gave them, and
    back."""

    def test_the_request_carries_the_placements_records(self) -> None:
        # host's three groups and three cells' channels, in a request whose
        # rows are the matched placement's: its message's rows hold them as
        # the placement's own message does, field for field, and they come
        # back from it as the lowering's rows took them.
        native = matched_fixture.placed(Tech(pdks.load("gf180mcuD")))
        assert native.placed is not None
        given = native.placed.rows
        self.assertEqual(len(given.matched_groups), 3)
        self.assertEqual(len(given.placed_channels), 3)
        layout, rows = _rows()
        request = lowered.request_of(
            layout.snapshot(), ROWS, ROWS_PINS, objects_of(rows)
        )
        request = dataclasses.replace(
            request,
            placed=dataclasses.replace(
                request.placed, native_rows=lowered.rows_of(native)
            ),
        )
        written = messages.message_of(request).placed.native_rows
        self.assertEqual(list(written.matched_groups), list(given.matched_groups))
        self.assertEqual(list(written.placed_channels), list(given.placed_channels))
        back = messages.request_of_message(messages.message_of(request))
        assert back.placed.native_rows is not None
        self.assertEqual(back.placed.native_rows.matched_groups, native.matched_groups)
        self.assertEqual(
            back.placed.native_rows.placed_channels, native.placed_channels
        )


class EncodingTest(unittest.TestCase):
    """Reuse belongs to one unhooked lowering, with public entries intact."""

    given: Lowering
    first_result: lowering_pb2.Result
    drawing_result: lowering_pb2.Result
    direct: Drawing
    placed: Snapshot
    expected: tuple[bytes, bytes]

    @classmethod
    def setUpClass(cls) -> None:
        layout, native = _rows()
        cls.given = on(layout, native, ROWS, ROWS_PINS)
        request = lowered.request_of(
            cls.given.snapshot, cls.given.graph, cls.given.pins, cls.given.objects
        )
        first = lowering_pb2.LoweringRequest(first=messages.message_of(request))
        cls.first_result = lowered.result_of(first)
        decision = messages.decision_of_message(cls.first_result.decision)
        placed = cls.given.snapshot.widened(decision.gaps, decision.apart)
        cls.placed = placed
        assert placed.native_rows is not None
        cls.direct = Drawing(
            request,
            decision,
            lowered.rows_of(placed.native_rows),
            tuple(placed.shapes),
            placed.extent,
        )
        drawing = lowering_pb2.LoweringRequest(drawing=messages.message_of(cls.direct))
        cls.drawing_result = lowered.result_of(drawing)
        assert cls.drawing_result.WhichOneof("result") == "drawn"
        cls.expected = (first.SerializeToString(), drawing.SerializeToString())

    def setUp(self) -> None:
        self.handed: list[lowering_pb2.LoweringRequest] = []

    def reply(self, request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
        self.handed.append(
            lowering_pb2.LoweringRequest.FromString(request.SerializeToString())
        )
        result = (
            self.first_result
            if request.WhichOneof("request") == "first"
            else self.drawing_result
        )
        return lowering_pb2.Result.FromString(result.SerializeToString())

    def lower(
        self, run: lowered.Run | None = None, given: Lowering | None = None
    ) -> DrawnGraph:
        given = self.given if given is None else given
        return lowered.lower_with(
            given.snapshot,
            given.graph,
            given.pins,
            given.objects,
            run=self.reply if run is None else run,
        )

    def encodes(self, call: Callable[[], object]) -> int:
        with mock.patch.object(
            messages, "_request_message", wraps=messages._request_message
        ) as encode:
            call()
        return encode.call_count

    def test_one_first_encoding_preserves_both_complete_payloads(self) -> None:
        self.assertEqual(self.encodes(self.lower), 1)
        self.assertEqual(
            tuple(m.SerializeToString() for m in self.handed), self.expected
        )

    def test_public_direct_entries_and_conversions_are_fresh(self) -> None:
        def direct() -> None:
            for _ in range(2):
                lowered.first(self.direct.first, self.reply)
                lowered.drawing(self.direct, self.reply)
                messages.message_of(self.direct)

        self.assertEqual(self.encodes(direct), 6)
        self.assertEqual(
            tuple(m.SerializeToString() for m in self.handed), self.expected * 2
        )
        request = dataclasses.replace(
            self.direct.first, pins={"bad": Shape("m1", Rect(0, 0, 1, 100), "x\ud800")}
        )
        with self.assertRaisesRegex(LayoutError, "pins.*bad.*net"):
            lowered.drawing(dataclasses.replace(self.direct, first=request), self.reply)

    def test_public_recording_hooks_keep_the_fresh_path_and_call_order(self) -> None:
        with (
            mock.patch.object(lowered, "first", wraps=lowered.first) as first,
            mock.patch.object(lowered, "drawing", wraps=lowered.drawing) as drawing,
        ):
            self.assertEqual(self.encodes(self.lower), 2)
        first.assert_called_once()
        drawing.assert_called_once()
        self.assertIs(drawing.call_args.args[0].first, first.call_args.args[0])
        self.assertEqual(
            tuple(m.SerializeToString() for m in self.handed), self.expected
        )

    def test_a_hook_can_mutate_the_owned_request_after_first(self) -> None:
        first = lowered.first

        def hooked(
            request: Request, run: lowered.Run | None = None
        ) -> Drawn | Decision:
            found = first(request, run)
            request.rules.Clear()
            request.circuit.module.Clear()
            # A hook may even replace a frozen field outside its public API.
            object.__setattr__(request, "widen", not request.widen)
            return found

        with mock.patch.object(lowered, "first", hooked):
            self.assertEqual(self.encodes(self.lower), 2)
        before, after = self.handed
        self.assertTrue(before.first.rules.ByteSize())
        self.assertFalse(after.drawing.first.rules.ByteSize())
        self.assertFalse(after.drawing.first.circuit.module.ByteSize())
        self.assertNotEqual(before.first.widen, after.drawing.first.widen)

    def test_a_substituted_first_and_a_skipped_first_encode_fall_back(self) -> None:
        first = lowered.first

        def substituted(
            request: Request, run: lowered.Run | None = None
        ) -> Drawn | Decision:
            return first(dataclasses.replace(request, widen=not request.widen), run)

        with mock.patch.object(lowered, "first", substituted):
            self.assertEqual(self.encodes(self.lower), 2)
        self.assertNotEqual(
            self.handed[0].first.widen, self.handed[1].drawing.first.widen
        )
        self.handed.clear()
        with mock.patch.object(lowered, "first", return_value=self.direct.decision):
            self.assertEqual(self.encodes(self.lower), 1)
        self.assertEqual([m.WhichOneof("request") for m in self.handed], ["drawing"])

    def test_a_request_builder_hook_keeps_its_exposed_request_fresh(self) -> None:
        builder = lowered.request_of
        for restores_itself in (False, True):
            with self.subTest(restores_itself=restores_itself):
                exposed: list[Request] = []

                def build(*args: Any, **kwargs: Any) -> Request:
                    request = builder(*args, **kwargs)
                    exposed.append(request)
                    if restores_itself:
                        patch.stop()
                    return request

                def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
                    result = self.reply(request)
                    if request.WhichOneof("request") == "first":
                        exposed[0].rules.Clear()
                    return result

                self.handed.clear()
                patch = mock.patch.object(lowered, "request_of", build)
                patch.start()
                try:
                    self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
                finally:
                    patch.stop()
                self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())

    def test_a_public_encoder_hook_keeps_its_exposed_request_fresh(self) -> None:
        encode = messages.message_of
        exposed: list[Request] = []

        def encoding(value: Any) -> Any:
            if isinstance(value, Request):
                exposed.append(value)
            return encode(value)

        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            result = self.reply(request)
            if request.WhichOneof("request") == "first":
                exposed[0].rules.Clear()
            return result

        with mock.patch.object(messages, "message_of", encoding):
            self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
        self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())

    def test_runner_mutation_cannot_poison_the_retained_message(self) -> None:
        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            result = self.reply(request)
            if request.WhichOneof("request") == "first":
                request.first.Clear()
            return result

        self.assertEqual(self.encodes(lambda: self.lower(run)), 1)
        self.assertEqual(
            tuple(m.SerializeToString() for m in self.handed), self.expected
        )

    def test_a_late_drawing_hook_disables_reuse_even_if_it_restores_itself(
        self,
    ) -> None:
        drawing = lowered.drawing
        factory = lowered._drawing_of
        widened = Snapshot.widened
        for installed_at in ("runner", "placement", "construction"):
            for restores_itself in (False, True):
                with self.subTest(at=installed_at, restores_itself=restores_itself):
                    calls: list[Drawing] = []

                    def hooked(
                        request: Drawing, run: lowered.Run | None = None
                    ) -> Drawn:
                        calls.append(request)
                        if restores_itself:
                            patch.stop()
                        request.first.rules.Clear()
                        return drawing(request, run)

                    patch = mock.patch.object(lowered, "drawing", hooked)

                    def run(
                        request: lowering_pb2.LoweringRequest,
                    ) -> lowering_pb2.Result:
                        result = self.reply(request)
                        if (
                            installed_at == "runner"
                            and request.WhichOneof("request") == "first"
                        ):
                            patch.start()
                        return result

                    def place(
                        snapshot: Snapshot, *args: Any, **kwargs: Any
                    ) -> Snapshot:
                        placed = widened(snapshot, *args, **kwargs)
                        if installed_at == "placement":
                            patch.start()
                        return placed

                    def construct(
                        request: Request, decision: Decision, snapshot: Snapshot
                    ) -> Drawing:
                        result = factory(request, decision, snapshot)
                        if installed_at == "construction":
                            patch.start()
                        return result

                    self.handed.clear()
                    try:
                        with (
                            mock.patch.object(Snapshot, "widened", place),
                            mock.patch.object(lowered, "_drawing_of", construct),
                        ):
                            self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
                    finally:
                        patch.stop()
                    self.assertEqual(len(calls), 1)
                    self.assertTrue(self.handed[0].first.rules.ByteSize())
                    self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())

    def test_drawing_construction_cannot_restore_discarded_reuse(self) -> None:
        drawing = lowered.drawing
        factory = lowered._drawing_of

        def hooked(request: Drawing, run: lowered.Run | None = None) -> Drawn:
            return drawing(request, run)

        patch = mock.patch.object(lowered, "drawing", hooked)

        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            result = self.reply(request)
            if request.WhichOneof("request") == "first":
                patch.start()
            return result

        def construct(
            request: Request, decision: Decision, snapshot: Snapshot
        ) -> Drawing:
            # An entry replaced after first already disables reuse, even if
            # construction restores it before the drawing dispatch checks it.
            patch.stop()
            request.rules.Clear()
            return factory(request, decision, snapshot)

        try:
            with mock.patch.object(lowered, "_drawing_of", construct):
                self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
        finally:
            patch.stop()
        self.assertTrue(self.handed[0].first.rules.ByteSize())
        self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())

    def test_a_self_restoring_first_hook_keeps_later_mutations_fresh(self) -> None:
        first = lowered.first

        def hooked(
            request: Request, run: lowered.Run | None = None
        ) -> Drawn | Decision:
            patch.stop()
            found = first(request, run)
            request.rules.Clear()
            return found

        patch = mock.patch.object(lowered, "first", hooked)
        with patch:
            self.assertEqual(self.encodes(self.lower), 2)
        self.assertTrue(self.handed[0].first.rules.ByteSize())
        self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())
        self.assertEqual(self.encodes(self.lower), 1)

    def test_nested_calls_and_errors_do_not_restore_invalidated_reuse(self) -> None:
        drawing = lowered.drawing
        for fails in (False, True):
            with self.subTest(fails=fails):

                def hooked(request: Drawing, run: lowered.Run | None = None) -> Drawn:
                    patch.stop()
                    # The nested unhooked call may reuse its own encoding, but
                    # must restore the outer call's disabled scope on return.
                    self.lower()
                    request.first.rules.Clear()
                    if fails:
                        raise RuntimeError("hook stopped")
                    return drawing(request, run)

                patch = mock.patch.object(lowered, "drawing", hooked)

                def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
                    result = self.reply(request)
                    if request.WhichOneof("request") == "first":
                        patch.start()
                    return result

                def lower() -> None:
                    if fails:
                        with self.assertRaisesRegex(RuntimeError, "hook stopped"):
                            self.lower(run)
                    else:
                        self.lower(run)

                self.handed.clear()
                try:
                    self.assertEqual(self.encodes(lower), 2 if fails else 3)
                finally:
                    patch.stop()
                if not fails:
                    self.assertFalse(self.handed[-1].drawing.first.rules.ByteSize())
                self.assertIsNone(lowered._ENCODING.get())
                self.assertEqual(self.encodes(self.lower), 1)
                self.assertEqual(
                    self.encodes(lambda: lowered.drawing(self.direct, self.reply)), 1
                )

    def test_a_copied_context_cannot_restore_discarded_reuse(self) -> None:
        drawing = lowered.drawing
        copied: list[Context] = []

        def hooked(request: Drawing, run: lowered.Run | None = None) -> Drawn:
            patch.stop()
            request.first.rules.Clear()
            # This copy predates invalidation. It must see the same disabled
            # transaction even after the public entry has been restored.
            return copied[0].run(drawing, request, run)

        patch = mock.patch.object(lowered, "drawing", hooked)

        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            result = self.reply(request)
            if request.WhichOneof("request") == "first":
                copied.append(copy_context())
                patch.start()
            return result

        try:
            self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
        finally:
            patch.stop()
        self.assertTrue(self.handed[0].first.rules.ByteSize())
        self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())
        self.assertEqual(self.encodes(self.lower), 1)

    def test_every_new_drawing_field_is_still_validated(self) -> None:
        # A shape by its net, which isn't UTF-8, as no `Rect` holds an edge
        # past 64 bits; and the extent none refuses, as it is a `Rect`.
        bad = Shape("m1", Rect(0, 0, 100, 100), "x\ud800")
        edits: tuple[tuple[str, Callable[[Drawing], Drawing]], ...] = (
            (
                "decision.row_offsets",
                lambda d: dataclasses.replace(
                    d,
                    decision=dataclasses.replace(
                        d.decision, row_offsets={"upper": 2**63}
                    ),
                ),
            ),
            (
                "native_rows.least",
                lambda d: dataclasses.replace(
                    d, native_rows=dataclasses.replace(d.native_rows, least=(2**63,))
                ),
            ),
            (
                "shapes",
                lambda d: dataclasses.replace(d, shapes=(bad,)),
            ),
        )
        factory = lowered._drawing_of
        for field, edit in edits:
            with self.subTest(field=field):

                def changed(
                    request: Request, decision: Decision, snapshot: Snapshot
                ) -> Drawing:
                    return edit(factory(request, decision, snapshot))

                with (
                    mock.patch.object(lowered, "_drawing_of", changed),
                    mock.patch.object(
                        messages, "_request_message", wraps=messages._request_message
                    ) as encode,
                ):
                    with self.assertRaisesRegex(LayoutError, "drawing." + field):
                        self.lower()
                self.assertEqual(encode.call_count, 1)

    def test_separate_and_failed_calls_leave_direct_drawing_fresh(self) -> None:
        self.assertEqual(self.encodes(lambda: (self.lower(), self.lower())), 2)
        for kind in ("first", "drawing"):

            def fails(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
                if request.WhichOneof("request") == kind:
                    raise RuntimeError("runner stopped")
                return self.reply(request)

            with self.assertRaisesRegex(RuntimeError, "runner stopped"):
                self.lower(fails)
            self.assertEqual(
                self.encodes(lambda: lowered.drawing(self.direct, self.reply)), 1
            )
            self.assertEqual(self.encodes(self.lower), 1)

    def test_nested_lowering_restores_the_outer_encoding(self) -> None:
        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            if request.WhichOneof("request") == "first":
                self.lower()
            return self.reply(request)

        self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
        self.assertEqual(
            [m.WhichOneof("request") for m in self.handed],
            ["first", "drawing", "first", "drawing"],
        )

    def test_concurrent_lowerings_keep_their_own_complete_first(self) -> None:
        barrier = threading.Barrier(2)

        def one(width: int) -> tuple[bytes, bytes]:
            held: list[lowering_pb2.LoweringRequest] = []
            given = dataclasses.replace(
                self.given,
                graph=dataclasses.replace(
                    ROWS, widths=(dataclasses.replace(ROWS.widths[0], nm=width),)
                ),
            )

            def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
                held.append(
                    lowering_pb2.LoweringRequest.FromString(request.SerializeToString())
                )
                if request.WhichOneof("request") == "first":
                    barrier.wait(timeout=10)
                return self.reply(request)

            self.lower(run, given)
            first, drawing = held
            return (
                first.first.SerializeToString(),
                drawing.drawing.first.SerializeToString(),
            )

        def both() -> None:
            # Place native rows before starting threads; this checks context
            # isolation with Python work on one CPU, not parallel native solves.
            with (
                mock.patch.object(Snapshot, "widened", return_value=self.placed),
                ThreadPoolExecutor(max_workers=2) as pool,
            ):
                a, b = tuple(pool.map(one, (4000, 5000)))
            self.assertEqual(a[0], a[1])
            self.assertEqual(b[0], b[1])
            self.assertNotEqual(a[0], b[0])

        self.assertEqual(self.encodes(both), 2)


if __name__ == "__main__":
    unittest.main()
