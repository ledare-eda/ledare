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
single-cut pass's choices, targets and stated vias, the orders that a
picture's completion took (`own`), the gaps between frames, the arrays'
rule's selection and the crossings of a matched band under equal coverage. What a lowering's discovery found (`Discovery`) is what
its passes found, in order, through a decision and through a first request
that draws, and a drawing's shares nothing that can change with its caller.
Where the solve leaves the rows where they stand, the first request draws.
The rows that a request holds are the lowering's own (`lowered.rows_of`):
what the lowering reads of the placement's, field by field, as values that
hold nothing of the placement's, their objects records with the role and
the net that the graph's order read from their names before (`Object`).
A request names the order completion's rule, which the caller's side
fills (`lowered.RULE`). And what a lowering reports of its open choices
(`DrawnGraph.choices`), stated back by the statements that lowering.md
gives for each kind (pins.py's `pinning`), the gaps pinned, draws the same
shapes, on fixtures of rows and of frames, rooms of one cut layer and of
two, and pictures' orders and decisions: pinned equals derived of the
report itself."""

from __future__ import annotations

import copy
import dataclasses
import itertools
import os
import subprocess
import threading
import unittest
from collections.abc import Callable, Mapping
from concurrent.futures import ThreadPoolExecutor
from contextvars import Context, copy_context
from types import MappingProxyType
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ledare import units
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Frame,
    Layout,
    LayoutError,
    NativeRows,
    Routed,
    Snapshot,
    auto,
    frame,
    no_end_pads,
    order,
    row,
    side,
    single_cuts,
    tap,
)
from ledare.layout.routing import graph as core
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import DrawnGraph, objects_of
from ledare.layout.routing.lowering import (
    Object,
    lowering_pb2,
    messages,
)
from ledare.layout.routing.lowering.metric import ConstraintError, Room
from ledare.layout.routing.lowering.request import Drawing, Request, RoomRequest
from ledare.layout.routing.lowering.results import (
    Candidates,
    Choices,
    Clusters,
    Decision,
    Discovery,
    Drawn,
    Found,
    SideTaken,
)
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.routing.pictures import fixture_goldens
from ledare.layout.routing.pins import pinning
from ledare.layout.rows.placed import Gap
from ledare.layout.statements import Ordered, TwoCuts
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


def _rows(gap: Gap = auto) -> tuple[Layout, NativeRows]:
    """M1 above M2 and vss's tap on gf180mcuD, M1's gap to M2 ``gap``."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(_block(pdk), pdk)
    native = layout.place_rows(
        row("M1", name="upper", sd="down"),
        row("M2", name="lower", sd="up"),
        tap("vss", name="vss"),
        gaps=[gap, 0],
    )
    return layout, native


def _frames() -> tuple[Layout, NativeRows]:
    """M1 and its tap in a frame left of M2 and its, on gf180mcuD, the gap
    between the frames auto."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(_block(pdk), pdk)
    native = layout.place_frames(
        frame("one", row("M1", name="left", sd="down"), tap("vss", name="lt")),
        frame("two", row("M2", name="right", sd="down"), tap("vss", name="rt")),
        gaps=[auto],
        align="top",
    )
    return layout, native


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
    native = layout.place_rows(
        row("M1 M2", name="pair", sd="down"),
        tap("vss", name="vss"),
        row("M3", name="lower", sd="up"),
        gaps=[auto, 1000],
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


@dataclasses.dataclass(frozen=True)
class _Lowering:
    """A lowering's arguments, as `lower` takes them."""

    snapshot: Snapshot
    graph: core.Graph
    pins: Mapping[str, Shape]
    objects: Mapping[str, Object] | None = None


def _on(
    layout: Layout, native: NativeRows, graph: core.Graph, pins: Mapping[str, Shape]
) -> _Lowering:
    """``graph`` lowered on ``layout``'s rows ``native`` at ``pins``."""
    return _Lowering(layout.snapshot(), graph, pins, objects_of(native))


def _picture(family: str, name: str, pdk: str) -> _Lowering:
    """What `draw` lowers of the picture fixture ``name`` of ``family`` on
    ``pdk`` (fixture_goldens.py)."""
    (fixture,) = (f for f in fixture_goldens.fixtures(family) if f.name == name)
    calls: list[_Lowering] = []
    lower = lowered.lower

    def lowering(*args: Any, **kwargs: Any) -> DrawnGraph:
        calls.append(_Lowering(*args, **kwargs))
        return lower(*args, **kwargs)

    with mock.patch("ledare.layout.routing.pictures.expansion.lower", lowering):
        fixture.drawn(pdk)
    (call,) = calls
    return call


# The reason of a statement of single cuts that pins rooms of one cut that
# the solve took (`_stated_back`).
_TAKEN = "the solve's choice"


def _stated_back(
    given: _Lowering,
    choices: Choices,
    pins_of: Callable[[NativeRows], Mapping[str, Shape]] | None = None,
) -> _Lowering:
    """``given`` with ``choices``, what a lowering of it reported, stated
    back by the statements that lowering.md gives for each kind ("The
    lowering's choices and their statements"), as `pinning` makes them, a
    client's library apart from the lowering: each gap between the native
    rows, and between frames side by side, pinned at its nm, the rows placed
    again there as `place_rows` and `place_frames` place them, with the pins
    that ``pins_of`` gives of the rows placed so, where None the rows' own
    as they place them and the others as they stand, and their objects;
    each room that no statement gave, `two_cuts` at its vias along its way,
    or at one cut `single_cuts` at its vias, on their nets; each open order
    that no statement gave, `order`, as reported; and each side that the
    solve chose, `side` (pins.py's `pinning`)."""
    pinned = pinning(choices, why=_TAKEN)
    snapshot, pins, objects = given.snapshot, given.pins, given.objects
    native = snapshot.native_rows
    if native is not None:
        if native.frames:
            declared = {r.declaration.name: r.declaration for r in native.rows}
            frames = [
                Frame(
                    f.name,
                    tuple(declared[name] for name in f.rows),
                    pinned.gaps.get(f.name, ()),
                )
                for f in native.frames
            ]
            assert native.align is not None
            placed = snapshot.again.placed_at(
                frames=frames,
                gaps=pinned.frame_gaps,
                align=native.align,
                rail_widths=native.rail_widths,
            )
        else:
            placed = snapshot.again.placed_at(
                rows=[r.declaration for r in native.rows],
                gaps=pinned.gaps.get("", ()),
                rail_widths=native.rail_widths,
            )
        snapshot = snapshot._moved(placed)
        if pins_of is None:
            pins = {n: placed.pins.get(n, shape) for n, shape in pins.items()}
        else:
            pins = pins_of(placed)
        objects = objects_of(placed)
    return _Lowering(snapshot.state(*pinned.statements), given.graph, pins, objects)


def _clusters_again(clusters: Clusters) -> Clusters:
    """``clusters`` built again field by field from its values, deep
    copied, its mappings plain dicts."""
    return Clusters(
        pairs=copy.deepcopy(clusters.pairs),
        gaps={layer: tuple(gaps) for layer, gaps in clusters.gaps.items()},
        tight=copy.deepcopy(clusters.tight),
        before={
            held: copy.deepcopy(before) for held, before in clusters.before.items()
        },
    )


def _rebuilt(decision: Decision) -> Decision:
    """``decision`` built again field by field from its values, deep
    copied, sharing no mutable object with it."""
    found = decision.discovery
    return Decision(
        chosen=dict(decision.chosen),
        row_offsets=dict(decision.row_offsets),
        frame_offsets=dict(decision.frame_offsets),
        gaps=tuple(decision.gaps),
        orders=copy.deepcopy(decision.orders),
        apart=tuple(decision.apart),
        clusters=_clusters_again(decision.clusters),
        crossings=copy.deepcopy(decision.crossings),
        choices=copy.deepcopy(decision.choices),
        targets={via: frozenset(cuts) for via, cuts in decision.targets.items()},
        stated=frozenset(decision.stated),
        discovery=Discovery(
            groups=tuple(tuple(group) for group in found.groups),
            passes=tuple(
                Found(
                    clusters=None
                    if f.clusters is None
                    else _clusters_again(f.clusters),
                    candidates=copy.deepcopy(f.candidates),
                    pass_=f.pass_,
                )
                for f in found.passes
            ),
        ),
        work=copy.deepcopy(decision.work),
        levels=copy.deepcopy(decision.levels),
        bounds=copy.deepcopy(decision.bounds),
        sides=copy.deepcopy(decision.sides),
        point=dict(decision.point),
    )


def _drawing_message(given: _Lowering) -> lowering_pb2.Drawing:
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


def _routed(drawn: DrawnGraph) -> dict[str, object]:
    """What ``drawn`` would apply to the layout but its snapshot."""
    return {
        f.name: getattr(drawn.routed, f.name)
        for f in dataclasses.fields(Routed)
        if f.name != "snapshot"
    }


class RequestsTest(unittest.TestCase):
    def assert_drawn_by_the_decision(self, given: _Lowering) -> Decision:
        """``given``'s first request returns a decision, which built again
        draws through the drawing request what `lower` draws, the drawing
        request sent through its message and back."""
        arguments = (
            given.snapshot,
            given.graph,
            given.pins,
            given.objects,
        )
        request = lowered.request_of(*arguments)
        decision = lowered.first(request)
        assert isinstance(decision, Decision)
        again = _rebuilt(decision)
        self.assertEqual(again, decision)
        placed = given.snapshot.widened(again.gaps, again.apart)
        assert placed.native_rows is not None
        drawing = Drawing(
            request,
            again,
            lowered.rows_of(placed.native_rows),
            tuple(placed.shapes),
            placed.extent,
        )
        # The drawing request, with the request and the decision, through
        # their messages and back (messages.py): it draws the cell.
        through = messages.drawing_of_message(messages.message_of(drawing))
        self.assertEqual(through, drawing)
        self.assertEqual(messages.message_of(through), messages.message_of(drawing))
        drawn = lowered._drawn_graph(lowered.drawing(through), placed)
        by_lower = lowered.lower(*arguments)
        self.assertEqual(drawn, by_lower)
        self.assertEqual(_routed(drawn), _routed(by_lower))
        self.assertEqual(drawn.routed.snapshot.shapes, by_lower.routed.snapshot.shapes)
        self.assertIs(drawn.native, placed.native_rows)
        return decision

    def test_what_the_messages_take_is_drawn(self) -> None:
        # The edits of a drawing request's message that its records could
        # hold otherwise and that the lowering reads as they are
        # (messages.py), on STACKED's on the rows: each decoded, encoded
        # back to the same message, and drawn by the drawing request.
        layout, native = _rows()
        written = _drawing_message(_on(layout, native, STACKED, VIAS_PINS))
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
        written = _drawing_message(_on(layout, native, STACKED, VIAS_PINS))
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

    def test_the_completion_takes_the_rule_that_the_request_names(self) -> None:
        # The landings fixture TRACK on gf180mcuD, whose completion offers
        # relations: the caller's side names the IR's rule in its request
        # (`lowered.RULE`), or the rule reversed where a test patches it, as
        # the soundness test does, and the program lowers the request under
        # it. That the completion offers the relations in the rule's order
        # is PathsTest's `test_the_reversed_rule_reverses_a_readable_pair_of_tracks`.
        given = _picture("landings", "track", "gf180mcuD")
        arguments = (given.snapshot, given.graph, given.pins, given.objects)
        for rule in ("rule", "reversed"):
            with self.subTest(rule=rule):
                with mock.patch.object(lowered, "RULE", rule):
                    request = lowered.request_of(*arguments)
                self.assertEqual(request.completion, rule)
                self.assertIsInstance(lowered.first(request), (Drawn, Decision))

    def test_a_decision_built_again_draws_the_rows_cell(self) -> None:
        layout, native = _rows()
        decision = self.assert_drawn_by_the_decision(
            _on(layout, native, ROWS, ROWS_PINS)
        )
        upper, lower = native.rows[:2]
        self.assertGreater(decision.gaps[0], upper.envelope.y0 - lower.envelope.y1)

    def test_a_decision_built_again_draws_the_frames_cell(self) -> None:
        layout, native = _frames()
        decision = self.assert_drawn_by_the_decision(
            _on(layout, native, FRAMES, FRAMES_PINS)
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

    def test_a_pictures_decision_with_completed_orders_draws_its_cell(self) -> None:
        # The frames fixture TOP with auto gaps on gf180mcuD: the cuts
        # chosen of the single-cut pass's choices and targets, the orders
        # that the picture's completion took, its own, the arrays' gaps and
        # the gaps between the frames, each filled; and what the discovery
        # found, the groups and the orders' candidates of both passes.
        decision = self.assert_drawn_by_the_decision(
            _picture("frames", "top gaps=auto", "gf180mcuD")
        )
        for field in ("chosen", "choices", "targets", "orders", "apart"):
            with self.subTest(field=field):
                self.assertTrue(getattr(decision, field))
        self.assertTrue(any(o.own for o in decision.orders))
        self.assertTrue(decision.clusters.gaps)
        found = decision.discovery
        self.assertTrue(found.groups)
        self.assertEqual([f.candidates is not None for f in found.passes], [True, True])

    def test_a_pictures_decision_with_the_arrays_selection_draws_its_cell(
        self,
    ) -> None:
        # The widths fixture "square" on gf180mcuD: the pairs of vias that
        # the arrays' rule holds apart, and those held tight, filled. What
        # the discovery found: the single-cut pass's orders' candidates, then
        # the decide pass's selection and candidates; the selection holds
        # the four landings' vias apart pairwise on via2, each held tight on
        # via1 and via2, with those two layers' gaps.
        decision = self.assert_drawn_by_the_decision(
            _picture("widths", "square", "gf180mcuD")
        )
        clusters = decision.clusters
        for field in ("pairs", "gaps", "tight"):
            with self.subTest(field=field):
                self.assertTrue(getattr(clusters, field))
        found = decision.discovery.passes
        self.assertEqual(
            [(f.clusters is not None, f.candidates is not None) for f in found],
            [(False, True), (True, True)],
        )
        landings = ("vss.landing", "vss.landing.2", "vss2.landing", "vss2.landing.2")
        layers = ("via1", "via2")
        self.assertEqual(
            found[1].clusters,
            Clusters(
                pairs=frozenset(
                    ("via2", frozenset(pair))
                    for pair in itertools.combinations(landings, 2)
                ),
                gaps={layer: (360, 405) for layer in layers},
                tight=frozenset((v, layer) for v in landings for layer in layers),
            ),
        )

    def test_a_lowerings_discovery_is_what_its_passes_found(self) -> None:
        # The widths fixture "neighbours" on gf180mcuD, which its first
        # request decides, as that decision and `lower` hold it: the
        # single-cut pass's groups, the gate's via
        # alone and the collector's sixteen vias together, in the order
        # found; each pass's orders' candidates as found, before the solve
        # sorts them into the graph's order, which moves the last pair
        # second: none forced, and four pairs of objects with four relations
        # each, the same in both passes, the last of the landing's with the
        # collector's bus naming the bus's end that faces it; and the decide
        # pass's selection, the two landings held apart on via2 and tight on
        # via1, with those two layers' gaps. The rooms of the end pads,
        # which add candidates of their own, are released: the test's
        # subject is the report (decisions/routing.md, "The
        # lowering keeps the room of the end pad ...").
        given = _picture("widths", "neighbours", "gf180mcuD")
        released = no_end_pads(why="the test's subject is the discovery's report")
        given = dataclasses.replace(given, snapshot=given.snapshot.state(released))
        arguments = (given.snapshot, given.graph, given.pins, given.objects)
        request = lowered.request_of(*arguments)
        first = lowered.first(request)
        assert isinstance(first, Decision)
        drawn = lowered.lower(*arguments)
        via, landing = "switch.g.gate.collect.via0", "vss.landing"
        collector = tuple(sorted(f"switch.out.sd.collect.via{i}" for i in range(16)))

        def relations(
            a: str, b: str, layers: tuple[str, ...], facing: str = ""
        ) -> tuple[SpatialOrder, ...]:
            """The four relations that the completion offers between ``a``
            and ``b`` on ``layers``, in its order: b below a, a below b, a
            left of b and b left of a, the last naming ``facing`` in b's
            place where it is given."""
            return tuple(
                SpatialOrder(
                    direction,
                    items,
                    name=f"completed: {items[0]} {word} {items[1]}",
                    layers=layers,
                    own=True,
                )
                for direction, word, items in (
                    ("bottom_to_top", "below", (b, a)),
                    ("bottom_to_top", "below", (a, b)),
                    ("left_to_right", "left of", (a, b)),
                    ("left_to_right", "left of", (facing or b, a)),
                )
            )

        candidates = Candidates(
            (),
            (
                relations(via, "switch.vss.sd.strap.9", ("m1",)),
                relations(landing, "vss2.landing", ("via2", "m2")),
                relations(
                    landing,
                    "switch.out.sd.collect.bus0",
                    ("m2",),
                    facing="switch.out.sd.collect.bus14",
                ),
                relations(via, "native.switch.vss.sd.25", ("m1",)),
            ),
        )
        selection = Clusters(
            pairs=frozenset({("via2", frozenset({landing, "vss2.landing"}))}),
            gaps={layer: (360, 405) for layer in ("via1", "via2")},
            tight=frozenset({(landing, "via1"), ("vss2.landing", "via1")}),
        )
        expected = Discovery(
            groups=((via,), collector),
            passes=(
                Found(candidates=candidates, pass_="single_cut"),
                Found(clusters=selection, candidates=candidates, pass_="decide"),
            ),
        )
        self.assertEqual(first.discovery, expected)
        self.assertEqual(drawn.discovery, expected)

    def test_a_first_request_that_draws_reports_both_passes(self) -> None:
        # The widths fixture "stacked_pads" on gf180mcuD, which its first
        # request draws: what the discovery found, the single-cut pass's
        # orders' candidates, then the decide pass's selection, its one pair
        # of vias held apart on via2, and candidates.
        given = _picture("widths", "stacked_pads", "gf180mcuD")
        request = lowered.request_of(
            given.snapshot, given.graph, given.pins, given.objects
        )
        drawn = lowered.first(request)
        assert isinstance(drawn, Drawn)
        found = drawn.discovery.passes
        self.assertEqual(
            [(f.clusters is not None, f.candidates is not None) for f in found],
            [(False, True), (True, True)],
        )
        selection = found[1].clusters
        assert selection is not None
        self.assertEqual(
            selection.pairs,
            frozenset(
                {("via2", frozenset({"switch.out.sd.collect.via15", "vss.landing"}))}
            ),
        )

    def test_a_decision_with_stated_vias_draws_the_rows_cell(self) -> None:
        # VIAS on the rows, v stated to keep one cut: the decision's stated
        # vias, and v's choice of one cut among its choices.
        layout, native = _rows()
        layout.state(single_cuts("x", at="v", why="a test of the stated vias"))
        decision = self.assert_drawn_by_the_decision(
            _on(layout, native, VIAS, VIAS_PINS)
        )
        self.assertEqual(decision.stated, frozenset({"v"}))
        self.assertIn("v", {c.name for c in decision.choices})

    def test_a_decision_with_crossings_draws_the_pairs_cell(self) -> None:
        # Equal coverage over the matched pair, both columns crossing its
        # band: the decision's crossings, which the draw pass holds.
        layout, native = _matched()
        graph, pins = _equal(native)
        decision = self.assert_drawn_by_the_decision(_on(layout, native, graph, pins))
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


class StatedBackTest(unittest.TestCase):
    """What a first request's lowering reports of its open choices
    (`DrawnGraph.choices`), stated back into it (`_stated_back`), draws the
    same shapes at the same points, and reports each choice as stated: the
    property that lets a client pin what the solve chose, as the
    derived-gaps tests hold of the layouts' records (decisions/
    routing.md, "The lowering's input, the IR and the statements,
    ..."). A report that named a gap of the rows as the first request
    placed them, a room's other way, or an order's other relation would pin
    other shapes."""

    def assert_stated_back(
        self,
        given: _Lowering,
        pins_of: Callable[[NativeRows], Mapping[str, Shape]] | None = None,
    ) -> tuple[DrawnGraph, DrawnGraph]:
        """``given``'s lowering and its report stated back: the same points
        and shapes; each gap pinned at its nm; each room at its way, every
        one stated; the same orders, each open one stated; and no side left
        to the solve, each stated, which leaves its pads no side to choose.
        It gives the two drawings, derived and stated."""
        derived = lowered.lower(given.snapshot, given.graph, given.pins, given.objects)
        again = _stated_back(given, derived.choices, pins_of)
        stated = lowered.lower(again.snapshot, again.graph, again.pins, again.objects)
        self.assertEqual(stated.points, derived.points)
        self.assertEqual(stated.shapes, derived.shapes)
        taken, pinned = derived.choices, stated.choices
        self.assertEqual(
            [(g.upper, g.lower, g.frame, g.nm, g.stated) for g in pinned.gaps],
            [(g.upper, g.lower, g.frame, g.nm, g.nm) for g in taken.gaps],
        )
        self.assertEqual(
            [(g.left, g.right, g.nm, g.stated) for g in pinned.frame_gaps],
            [(g.left, g.right, g.nm, g.nm) for g in taken.frame_gaps],
        )

        def ways(choices: Choices) -> dict[str, str]:
            return {v.via: r.way for r in choices.rooms for v in r.vias}

        self.assertEqual(ways(pinned), ways(taken))
        self.assertEqual({r.mode for r in pinned.rooms} - {"stated"}, set())
        self.assertEqual(
            [o.order for o in pinned.orders], [o.order for o in taken.orders]
        )
        self.assertEqual(
            [o.stated for o in pinned.orders],
            [o.stated or o.open for o in taken.orders],
        )
        self.assertEqual(pinned.sides, ())
        return derived, stated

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
                    _on(layout, native, graph, VIAS_PINS)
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
        derived, _ = self.assert_stated_back(_on(layout, native, VIAS, VIAS_PINS))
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
        given = _on(layout, native, VIAS, VIAS_PINS)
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
        again = _stated_back(given, drawn.choices)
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
        given = _on(layout, native, VIAS, VIAS_PINS)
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
        again = _stated_back(given, drawn.choices)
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
        derived, _ = self.assert_stated_back(_on(layout, native, FRAMES, FRAMES_PINS))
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
            _on(layout, native, graph, pins), lambda placed: _equal(placed)[1]
        )
        self.assertEqual([g.stated for g in derived.choices.gaps], [auto, 1000])

    def test_a_pictures_orders_rooms_and_gaps_stated_back_draw_the_same(
        self,
    ) -> None:
        # The frames fixture TOP with auto gaps on gf180mcuD, whose first
        # request decides: every order that its completion took, open, and
        # every room, the solve's; and the widths fixture "neighbours", its
        # four pairs of four relations each.
        for family, name in (("frames", "top gaps=auto"), ("widths", "neighbours")):
            with self.subTest(f"{family} {name}"):
                derived, _ = self.assert_stated_back(
                    _picture(family, name, "gf180mcuD")
                )
                self.assertTrue(derived.choices.orders)
                self.assertTrue(all(o.open for o in derived.choices.orders))

    def test_a_pads_side_is_reported_by_its_key_and_its_statement_holds_it(
        self,
    ) -> None:
        # The dummy switches fixture STEPPED on sky130A: the collecting via
        # row.y.sd.collect.via1's pads and the access via
        # row.a.sd.access.via's come near each other on m1 and on via1, a
        # choice of the decide pass's solve between two sides or more on
        # each, which the drawing holds, reported once from each via on
        # each layer, the collecting via's left of the access via's and so
        # the access via's right of it; the drawn m1 pads stand so, m1's
        # space apart at least. Stated back with the rest of the report, the
        # cell is the same, and no side is left open (`assert_stated_back`).
        # Stated the other way on m1, the collecting via right of, the
        # statement holds whatever the solve would choose: the drawn pads
        # stand so, or, where they can't, the request fails on a conflict
        # that names it. A lowering that read the statement nowhere would
        # draw the pads as before.
        given = _picture("dummy_switches", "stepped", "sky130A")
        derived, _ = self.assert_stated_back(given)
        collect, access = "row.y.sd.collect.via1", "row.a.sd.access.via"
        self.assertEqual(
            [s for s in derived.choices.sides if {s.via, s.other} == {collect, access}],
            [
                SideTaken(collect, "m1", access, "left of"),
                SideTaken(collect, "via1", access, "left of"),
                SideTaken(access, "m1", collect, "right of"),
                SideTaken(access, "via1", collect, "right of"),
            ],
        )
        space = given.snapshot.tech.space("m1")

        def pads(drawn: DrawnGraph, via: str) -> list[Rect]:
            return [s.rect for o, s in drawn.shapes if o == via and s.layer == "m1"]

        def apart(drawn: DrawnGraph, left: str, right: str) -> bool:
            return all(
                r.x0 - left_pad.x1 >= space
                for left_pad in pads(drawn, left)
                for r in pads(drawn, right)
            )

        self.assertTrue(apart(derived, collect, access))
        right = side(collect, access, "right of", layer="m1")
        again = dataclasses.replace(given, snapshot=given.snapshot.state(right))
        try:
            moved = lowered.lower(
                again.snapshot, again.graph, again.pins, again.objects
            )
        except ConstraintError as error:
            self.assertIn(str(right), str(error))
        else:
            self.assertTrue(apart(moved, access, collect))

    def test_a_key_of_two_open_pairs_is_reported_once(self) -> None:
        # The widths fixture SQUARE on gf180mcuD: the via2 pad of the
        # collecting via switch.out.sd.collect.via15 comes near two of the
        # landing vss.landing.2's shapes, one key of two pairs, each a
        # choice of the decide pass's solve among two sides or more: the
        # report gives the key once, with the side that all its pads stand
        # on of all the item's shapes, which the way back requires of a key;
        # stated back, the cell is the same (`assert_stated_back`).
        derived, _ = self.assert_stated_back(_picture("widths", "square", "gf180mcuD"))
        keys = [(s.via, s.layer, s.other) for s in derived.choices.sides]
        self.assertEqual(len(keys), len(set(keys)))
        self.assertIn(("switch.out.sd.collect.via15", "via2", "vss.landing.2"), keys)

    def test_a_one_cut_rooms_group_stated_back_is_split_and_its_cuts_accepted(
        self,
    ) -> None:
        # The landings fixture TRACK on sky130A: the upper row's three
        # collecting vias, a group of the solve's, take one cut each. Stated
        # back, `single_cuts` at the three draws the same shapes, but not
        # the same report: each via is a choice of its own, of the group
        # that it forms without the statement (`free`), and its connections
        # by one cut are the block's, which the objective's level leaves
        # out, 3 to 0, as the cell's records and the sign-off's rating of
        # them change (lowering.md, "The lowering's choices and their
        # statements").
        derived, stated = self.assert_stated_back(
            _picture("landings", "track", "sky130A")
        )
        group = "upper.tail.sd.collect.via0"
        vias = tuple(f"upper.tail.sd.collect.via{i}" for i in range(3))
        (one,) = (r for r in derived.choices.rooms if r.way == "one")
        self.assertEqual(
            (one.choice, tuple(v.via for v in one.vias), one.free),
            (group, vias, group),
        )
        split = [r for r in stated.choices.rooms if r.way == "one"]
        self.assertEqual(
            [(r.choice, r.free, r.mode) for r in split],
            [(via, group, "stated") for via in vias],
        )
        self.assertEqual(
            (
                derived.objective.connections_by_one_cut,
                stated.objective.connections_by_one_cut,
            ),
            (3, 0),
        )


class PathsTest(unittest.TestCase):
    """The program's paths, on readable constructions, through its public
    messages alone: the :lower target, run as a process of its own."""

    def program(
        self, entry: str, request: Request | Drawing | RoomRequest
    ) -> Decision | Drawn | Room | None:
        """Ask the program, decoding its result or raising its failure."""
        files = runfiles.Create()
        assert files is not None
        program = files.Rlocation("_main/ledare/layout/routing/lowering/lower")
        assert program is not None
        message = lowering_pb2.LoweringRequest()
        getattr(message, entry).CopyFrom(messages.message_of(request))
        ran = subprocess.run(
            [program, "-", "-"],
            input=message.SerializeToString(),
            capture_output=True,
            env={**os.environ, **files.EnvVars()},
            timeout=60,
            check=False,
        )
        if ran.returncode:
            raise AssertionError(
                f"lower exited {ran.returncode}: {ran.stderr.decode()}"
            )
        result = lowering_pb2.Result.FromString(ran.stdout)
        match result.WhichOneof("result"):
            case "decision":
                return messages.decision_of_message(result.decision)
            case "drawn":
                return messages.drawn_of_message(result.drawn)
            case "room":
                return messages.room_of_message(result.room)
            case "no_room":
                return None
            case "failure":
                raise messages.error_of_message(result.failure)
            case other:
                raise AssertionError(f"lower returned {other}")

    def decided(self, given: _Lowering) -> tuple[Decision, Drawn]:
        """Decide, place the rows at those gaps, then ask for the drawing."""
        request = lowered.request_of(
            given.snapshot, given.graph, given.pins, given.objects
        )
        decision = self.program("first", request)
        assert isinstance(decision, Decision)
        placed = given.snapshot.widened(decision.gaps, decision.apart)
        assert placed.native_rows is not None
        drawn = self.program(
            "drawing",
            Drawing(
                request,
                decision,
                lowered.rows_of(placed.native_rows),
                tuple(placed.shapes),
                placed.extent,
            ),
        )
        assert isinstance(drawn, Drawn)
        return decision, drawn

    def test_alignment_tail_and_inner_frame_entries_preserve_the_drawn_column(
        self,
    ) -> None:
        # The column is 4000 nm wide, with a layerless bound on each side.
        # Its two clearances are exactly the drawn m2 space; frame
        # alignment entries after the frames, and non-end entries in a
        # frame's row list, do not change those physical bounds.
        layout, native = _frames()
        given = _on(layout, native, FRAMES, FRAMES_PINS)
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
        decision, drawn = self.decided(_on(layout, native, VIAS, VIAS_PINS))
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
            _on(layout, native, FRAMES, FRAMES_PINS),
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
        decision, drawn = self.decided(_on(layout, native, graph, pins))
        self.assertEqual(
            {(c.owner, c.layer, c.band.row, c.band.frame) for c in decision.crossings},
            {("a", "m3", "$row.pair", "$zero"), ("b", "m3", "$row.pair", "$zero")},
        )
        # pa's 280 nm window fixes column a at its centre, which stays
        # there after the rows move for w.
        at = {n: (x, y) for n, x, y in drawn.points}
        self.assertEqual(at["pa"][0], -2360)

    def test_four_small_arrays_report_the_selection_that_parts_them(self) -> None:
        # SQUARE_SMALL has two columns landing on two rails: four 2 x 2
        # arrays, together the 16 cuts that via2's selector counts. Each
        # pair must part; each small array is tight on both cut layers.
        decision, drawn = self.decided(_picture("widths", "square_small", "gf180mcuD"))
        vias = ("vss.landing", "vss.landing.2", "vss2.landing", "vss2.landing.2")
        self.assertEqual(
            [f.clusters for f in decision.discovery.passes],
            [
                None,
                Clusters(
                    pairs=frozenset(
                        ("via2", frozenset(p)) for p in itertools.combinations(vias, 2)
                    ),
                    # V*.2b's 360 nm space; the 400 nm joining reach plus the
                    # 5 nm grid step prevents the deck joining tight arrays.
                    gaps={layer: (360, 405) for layer in ("via1", "via2")},
                    tight=frozenset(
                        (v, layer) for v in vias for layer in ("via1", "via2")
                    ),
                ),
            ],
        )
        self.assertEqual(drawn.discovery, decision.discovery)

    def test_a_stated_paired_array_order_survives_replay_once_and_keeps_its_gap(
        self,
    ) -> None:
        # Four 2 x 2 via2 blocks can make 16 cuts together. Their 260-nm
        # internal space is below 360, so a selected pair needs reach+grid
        # =400+5=405. State one relation in the layout, replacing the
        # picture's orders of this pair. The completion separates via2
        # cuts and the m2/m3 landing pads; m1 is held inside the tap rail.
        # State that same scope so replay needs only one relation.
        given = _picture("widths", "square_small", "gf180mcuD")
        pair = ("vss.landing", "vss.landing.2")
        given = dataclasses.replace(
            given,
            graph=dataclasses.replace(
                given.graph,
                orders=tuple(
                    o for o in given.graph.orders if set(o.items) != set(pair)
                ),
            ),
            snapshot=dataclasses.replace(
                given.snapshot,
                stated=(
                    *(
                        s
                        for s in given.snapshot.stated
                        if not isinstance(s, Ordered)
                        or {s.first, s.second} != set(pair)
                    ),
                    order(pair[0], pair[1], "left of", layers=("via2", "m2", "m3")),
                ),
            ),
        )
        self.assertEqual(
            sum(
                isinstance(s, Ordered) and {s.first, s.second} == set(pair)
                for s in given.snapshot.stated
            ),
            1,
        )
        decision, drawn = self.decided(given)
        for orders in (decision.orders, drawn.orders):
            self.assertEqual(
                [(o.direction, o.items) for o in orders if set(o.items) == set(pair)],
                [("left_to_right", pair)],
                repr(orders),
            )
        by_owner = {
            owner: [
                shape.rect
                for name, shape in drawn.shapes
                if name == owner and shape.layer == "via2"
            ]
            for owner in pair
        }
        # Each selected small block retains its 2*2 cuts; the left block's
        # rightmost edge is at least 405 before the right block's left edge.
        self.assertEqual([len(by_owner[o]) for o in pair], [2 * 2, 2 * 2])
        self.assertGreaterEqual(
            min(r.x0 for r in by_owner[pair[1]]) - max(r.x1 for r in by_owner[pair[0]]),
            405,
        )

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
        native = layout.place_rows(
            row("M1", name="y", sd="down"),
            row("M2", name="lower", sd="up"),
            tap("vss", name="vss"),
            gaps=[auto, auto],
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


def _parsed(native: NativeRows, name: str) -> tuple[str | None, str]:
    """The role and the net of the placement's object ``name`` as the
    graph's order parsed them from the name before the records
    (graph_order.rs's `places`): a row's bound, ``row.``; a box of one net's
    metal, ``metal.``, its net the name's last part; a rail or a contact's
    support, ``native.``, a rail's name ending in ``.rail``, its net its
    pin's."""
    if name.startswith("row."):
        return "bound", ""
    if name.startswith("metal."):
        return "metal", name.rsplit(".", 1)[1]
    if name.startswith("native."):
        pin = native.pins.get(name.removeprefix("native."))
        role = "rail" if name.endswith(".rail") else "support"
        return role, pin.net if pin is not None else ""
    return None, ""


def _held(value: object, path: str = "rows") -> list[str]:
    """Where ``value`` holds something that could change after the fact:
    every part of it a tuple, a frozenset, a read-only mapping, a frozen
    dataclass or a scalar, else its path."""
    if value is None or isinstance(value, (str, int, float, bool)):
        return []
    if isinstance(value, (tuple, frozenset)):
        return [w for i, v in enumerate(value) for w in _held(v, f"{path}[{i}]")]
    if isinstance(value, MappingProxyType):
        return [
            w
            for k, v in value.items()
            for w in (*_held(k, f"{path} key"), *_held(v, f"{path}[{k!r}]"))
        ]
    if dataclasses.is_dataclass(value) and not isinstance(value, type):
        if not getattr(value, "__dataclass_params__").frozen:
            return [path]
        return [
            w
            for f in dataclasses.fields(value)
            for w in _held(getattr(value, f.name), f"{path}.{f.name}")
        ]
    return [f"{path}: {type(value).__name__}"]


class RowsOfTest(unittest.TestCase):
    """The lowering's rows (`lowered.rows_of`) on a stack of rows, on frames
    side by side, and on the frames, arrays, resistors and capacitors
    picture fixtures."""

    def natives(self) -> dict[str, NativeRows]:
        natives = {"rows": _rows()[1], "frames": _frames()[1]}
        for name, family, fixture in (
            ("top", "frames", "top gaps=auto"),
            ("square", "widths", "square"),
            ("resistors", "resistors", "pair"),
            ("capacitors", "capacitors", "over"),
        ):
            native = _picture(family, fixture, "gf180mcuD").snapshot.native_rows
            assert native is not None
            natives[name] = native
        return natives

    def test_the_rows_say_what_the_placement_says(self) -> None:
        # Every field that the lowering reads, as the placement holds it,
        # and what both say of the gaps and the frames.
        for name, native in self.natives().items():
            with self.subTest(fixture=name):
                rows = lowered.rows_of(native)
                self.assertEqual(
                    [
                        (r.name, r.offset, r.envelope, r.frame, r.clearance)
                        for r in rows.rows
                    ],
                    [
                        (r.declaration.name, r.offset, r.envelope, r.frame, r.clearance)
                        for r in native.rows
                    ],
                )
                for row, given in zip(rows.rows, native.rows, strict=True):
                    for contact, placed in zip(
                        (*row.contacts, row.rail),
                        (*given.contacts, given.rail),
                        strict=True,
                    ):
                        self.assertEqual(
                            None
                            if contact is None
                            else (
                                contact.name,
                                contact.shape,
                                contact.region,
                                contact.kind,
                                contact.up,
                                contact.matched,
                                contact.obstacle,
                            ),
                            None
                            if placed is None
                            else (
                                placed.name,
                                placed.shape,
                                placed.region,
                                placed.kind,
                                placed.up,
                                placed.matched,
                                placed.obstacle,
                            ),
                        )
                    self.assertEqual(row.obstacle, given.obstacle)
                self.assertEqual(
                    [
                        (f.name, f.rows, f.offset, f.envelope, f.extent, f.shapes)
                        for f in rows.frames
                    ],
                    [
                        (f.name, f.rows, f.offset, f.envelope, f.extent, f.shapes)
                        for f in native.frames
                    ],
                )
                for field in (
                    "pins",
                    "anchors",
                    "owners",
                    "edges",
                    "reaches",
                    "stepped",
                    "least",
                    "stated",
                    "frame_gaps",
                    "align",
                    "shapes",
                    "matched",
                    "free",
                    "frames_free",
                    "any_free",
                    "aligned",
                    "adjacent",
                ):
                    with self.subTest(field=field):
                        self.assertEqual(getattr(rows, field), getattr(native, field))

    def test_the_objects_are_records_with_the_roles_of_their_names(self) -> None:
        # Each of the placement's objects as a record: its bound, layers,
        # spaces of its own and row as the placement's maps give them, and
        # the role and the net that the graph's order read from its name
        # before the records (`_parsed`), so that no object's key moves. No
        # fixture has a net whose name holds a dot, the one case where the
        # two differ, as the next test shows.
        roles: set[str | None] = set()
        for name, native in self.natives().items():
            with self.subTest(fixture=name):
                objects = lowered.rows_of(native).objects
                self.assertEqual(list(objects), list(native.objects))
                for key, o in objects.items():
                    self.assertEqual(
                        (o.rect, o.layers, o.spaces, o.row, o.role, o.net),
                        (
                            native.objects[key],
                            tuple(native.object_layers.get(key, ())),
                            native.object_spaces.get(key, {}),
                            native.anchors[key],
                            *_parsed(native, key),
                        ),
                        key,
                    )
                    roles.add(o.role)
        # Every role, and none that the parse left out.
        self.assertEqual(roles, {"bound", "rail", "metal", "support"})

    def test_the_rows_hold_nothing_of_the_placements(self) -> None:
        # Every part of the rows is frozen, and no mapping is the
        # placement's: clearing the placement's, each made a plain dict,
        # changes none of the rows', the objects' layers and spaces of their
        # own, which their records hold, among them.
        cleared = (
            "pins",
            "objects",
            "object_layers",
            "object_spaces",
            "anchors",
            "owners",
            "edges",
        )
        held = ("pins", "objects", "anchors", "owners", "edges")
        filled: set[str] = set()
        for name, native in self.natives().items():
            with self.subTest(fixture=name):
                self.assertEqual(_held(lowered.rows_of(native)), [])
                given = dataclasses.replace(
                    native, **{f: dict(getattr(native, f)) for f in cleared}
                )
                filled |= {f for f in cleared if getattr(given, f)}
                rows = lowered.rows_of(given)
                before = {f: dict(getattr(rows, f)) for f in held}
                for f in cleared:
                    mapping = getattr(given, f)
                    assert isinstance(mapping, dict)
                    mapping.clear()
                self.assertEqual({f: dict(getattr(rows, f)) for f in held}, before)
        # Each mapping has something to clear in some fixture.
        self.assertEqual(filled, set(cleared))


class EncodingTest(unittest.TestCase):
    """Reuse belongs to one unhooked lowering, with public entries intact."""

    given: _Lowering
    first_result: lowering_pb2.Result
    drawing_result: lowering_pb2.Result
    direct: Drawing
    placed: Snapshot
    expected: tuple[bytes, bytes]

    @classmethod
    def setUpClass(cls) -> None:
        layout, native = _rows()
        cls.given = _on(layout, native, ROWS, ROWS_PINS)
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
        self, run: lowered.Run | None = None, given: _Lowering | None = None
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
            self.direct.first, pins={"bad": Shape("m1", Rect(0, 0, 2**63, 100), "x")}
        )
        with self.assertRaisesRegex(LayoutError, "pins.*bad.*rect.x1"):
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
        far = Rect(0, 0, 2**63, 100)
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
                lambda d: dataclasses.replace(d, shapes=(Shape("m1", far, "x"),)),
            ),
            ("extent", lambda d: dataclasses.replace(d, extent=far)),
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
