"""Tests the lowering's two requests (`passes.first`, `passes.drawing`;
decisions/authored_routing.md, "The lowering is a pure function from data to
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
Each pass gives the lowering whether it completes the orders that the graph
leaves open: the first request's single-cut and decide passes complete
them, and the room's single-cut pass, built once through its completion to
find how its solve holds the stated orders, is built again before it, with
them so held; the draw pass, the crossings' discovery and the constraints
built again for the room complete none. They complete by the rule that the
request names, which the caller's side fills (`lowered.RULE`)."""

from __future__ import annotations

import copy
import dataclasses
import inspect
import itertools
import os
import subprocess
import unittest
from collections.abc import Callable, Mapping
from types import MappingProxyType
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ic.ledare import units
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Alike,
    Layout,
    LayoutError,
    NativeRows,
    Routed,
    Snapshot,
    alike,
    auto,
    frame,
    order,
    resistors,
    row,
    single_cuts,
    tap,
)
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowered import DrawnGraph, objects_of
from ic.ledare.layout.routing.lowering import (
    Object,
    assembly,
    graph_order,
    graph_rows,
    least_gaps,
    lowering_pb2,
    messages,
    open_orders,
    passes,
    row_places,
)
from ic.ledare.layout.routing.lowering import rows as rows_module
from ic.ledare.layout.routing.lowering.metric import Conflict, ConstraintError, Room
from ic.ledare.layout.routing.lowering.open_orders import Completion
from ic.ledare.layout.routing.lowering.request import Drawing, Request, RoomRequest
from ic.ledare.layout.routing.lowering.results import (
    Clusters,
    Decision,
    Discovery,
    Drawn,
    Found,
    Joined,
    Lack,
)
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import fixture_goldens
from ic.ledare.layout.rows.placed import Gap
from ic.ledare.layout.statements import Ordered
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import moderate_match
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout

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

    with mock.patch("ic.ledare.layout.routing.pictures.expansion.lower", lowering):
        fixture.drawn(pdk)
    (call,) = calls
    return call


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
        offsets=dict(decision.offsets),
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
                )
                for f in found.passes
            ),
        ),
    )


def _drawing_message(given: _Lowering) -> lowering_pb2.Drawing:
    """``given``'s drawing request as its message: its first request, the
    decision that this returns, and the rows placed at its gaps."""
    request = lowered.request_of(given.snapshot, given.graph, given.pins, given.objects)
    decision = passes.first(request)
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
        decision = passes.first(request)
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
        drawn = lowered._drawn_graph(passes.drawing(through), placed)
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
            # fall among its choices (passes._members_checked).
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
                self.assertIsInstance(passes.drawing(decoded), Drawn)
        # The drawing request pins the rows (`free_gaps`), so that it reads
        # neither the steps nor the stated gaps: those two edits through the
        # first request too, which reaches the reader of each.
        for name, edit, reader, reads in (
            (
                "a step's row that names none",
                both(stepped),
                "_stepped_limits",
                lambda args: any(s.row == "gone" for s in args[1].stepped),
            ),
            (
                "no gap stated",
                both(lambda r: r.ClearField("stated")),
                "_stated_gaps",
                lambda args: not args[1].stated and not args[3],
            ),
        ):
            with self.subTest(name, request="first"):
                first = messages.drawing_of_message(_edited(written, edit)).first
                calls: list[tuple[Any, ...]] = []
                read = getattr(row_places, reader)

                def counted(
                    *args: Any,
                    read: Callable[..., Any] = read,
                    calls: list[tuple[Any, ...]] = calls,
                ) -> Any:
                    calls.append(args)
                    return read(*args)

                with mock.patch.object(row_places, reader, counted):
                    try:
                        found: object = passes.first(first)
                    except ConstraintError as error:
                        # With no gap stated, every gap is pinned as placed,
                        # where the track doesn't fit.
                        found = error
                self.assertTrue(any(reads(a) for a in calls), reader)
                if name == "no gap stated":
                    assert isinstance(found, ConstraintError)
                    self.assertIn("as placed, pinned", str(found))
                else:
                    self.assertIsInstance(found, (Decision, Drawn))

    def test_a_member_that_names_no_via_is_refused(self) -> None:
        # A decision's choice whose member names no via of the graph, but no
        # node, a pin or a segment, which the draw pass read as a via's, a
        # KeyError (passes._members_checked), on STACKED's on the rows.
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
                    passes.drawing(decoded)
                self.assertEqual(
                    str(raised.exception),
                    f"{decoded.first.circuit.name}: the decision's choice {first!r} "
                    f"has member {member!r}, which names no via of the graph",
                )

    def test_an_alignment_past_its_frames_is_taken_and_drawn(self) -> None:
        # An alignment by the rows named, one per frame, with one more
        # entry, which rows/placed.rs's `aligned` reads no further than the
        # frames: taken, encoded back to the same message, drawn, and lowered
        # by the first request, which reads the alignment.
        layout, native = _frames()
        written = _drawing_message(_on(layout, native, FRAMES, FRAMES_PINS))

        def named(rows: Any) -> None:
            rows.ClearField("align")
            rows.align.rows.rows.extend(["lt", "rt", "gone"])

        message = _edited(
            written,
            lambda m: [named(r) for r in (m.first.placed.native_rows, m.native_rows)],
        )
        decoded = messages.drawing_of_message(message)
        self.assertEqual(messages.message_of(decoded), message)
        self.assertIsInstance(passes.drawing(decoded), Drawn)
        calls: list[tuple[Any, ...]] = []
        read = rows_module.aligned

        def counted(*args: Any) -> Any:
            calls.append(args)
            return read(*args)

        with mock.patch.object(rows_module, "aligned", counted):
            found = passes.first(decoded.first)
        self.assertIsInstance(found, (Decision, Drawn))
        self.assertIn(("lt", "rt", "gone"), [args[3] for args in calls])

    def test_a_frames_inner_rows_are_taken_and_drawn(self) -> None:
        # A frame's rows between its first and its last, which the lowering
        # reads by each row's frame (graph_rows._frames_edge reads the
        # first and the last alone): one that names none is taken, encoded
        # back to the same message, and drawn.
        layout, native = _frames()
        written = _drawing_message(_on(layout, native, FRAMES, FRAMES_PINS))
        message = _edited(
            written,
            lambda m: [
                rows.frames[0].rows.insert(1, "gone")
                for rows in (m.first.placed.native_rows, m.native_rows)
            ],
        )
        decoded = messages.drawing_of_message(message)
        self.assertEqual(messages.message_of(decoded), message)
        self.assertIsInstance(passes.drawing(decoded), Drawn)

    def test_the_completion_reads_the_graph_s_joins(self) -> None:
        # The relations that the order completion offers are given the vias
        # whose pads the graph's segments and tracks join (`Read.joined`),
        # not the picture's: on the landings fixture TRACK on gf180mcuD, the
        # two landings on the tail's track among them, and the collector's
        # vias that its bus joins, as `graph_rows.joined_of` reads them.
        given = _picture("landings", "track", "gf180mcuD")
        offered = open_orders.order_options
        seen: list[Joined] = []

        def relations(
            tech: Tech, joined: Joined, lack: Lack, *, completion: Completion
        ) -> tuple[SpatialOrder, ...]:
            seen.append(joined)
            return offered(tech, joined, lack, completion=completion)

        request = lowered.request_of(
            given.snapshot, given.graph, given.pins, given.objects
        )
        with mock.patch.object(open_orders, "order_options", relations):
            passes.first(request)
        expected = graph_rows.joined_of(given.graph)
        self.assertEqual(
            expected[frozenset(("landing.L.tail+1", "landing.R.tail+1"))],
            frozenset({"m2"}),
        )
        self.assertTrue(seen)
        for joined in seen:
            self.assertEqual(dict(joined), expected)

    def test_the_completion_takes_the_rule_that_the_request_names(self) -> None:
        # The landings fixture TRACK on gf180mcuD, whose completion offers
        # relations: the caller's side names the IR's rule in its request
        # (`lowered.RULE`), or the rule reversed where a test patches it, as
        # the soundness test does, and every option that the completion
        # offers is by the rule that the request names: the relations that
        # the IR's rule offers the pair, in its order or reversed.
        given = _picture("landings", "track", "gf180mcuD")
        offered = open_orders.order_options
        # Each call's rule, the options that it offered, and the IR's.
        Offered = tuple[SpatialOrder, ...]
        seen: list[tuple[Completion, Offered, Offered]] = []

        def relations(
            tech: Tech, joined: Joined, lack: Lack, *, completion: Completion
        ) -> tuple[SpatialOrder, ...]:
            options = offered(tech, joined, lack, completion=completion)
            seen.append((completion, options, offered(tech, joined, lack)))
            return options

        arguments = (given.snapshot, given.graph, given.pins, given.objects)
        for rule in ("rule", "reversed"):
            with self.subTest(rule=rule):
                with mock.patch.object(lowered, "RULE", rule):
                    request = lowered.request_of(*arguments)
                self.assertEqual(request.completion, rule)
                seen.clear()
                with mock.patch.object(open_orders, "order_options", relations):
                    passes.first(request)
                self.assertTrue(seen)
                for completion, options, ir in seen:
                    self.assertIs(completion, open_orders.RULES[rule])
                    self.assertGreater(len(ir), 1)
                    self.assertEqual(options, ir if rule == "rule" else ir[::-1])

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
        self.assertGreater(decision.apart[0], right.envelope.x0 - left.envelope.x1)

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
        # via1, with those two layers' gaps.
        given = _picture("widths", "neighbours", "gf180mcuD")
        arguments = (given.snapshot, given.graph, given.pins, given.objects)
        request = lowered.request_of(*arguments)
        first = passes.first(request)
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

        candidates = (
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
                Found(candidates=candidates),
                Found(clusters=selection, candidates=candidates),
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
        drawn = passes.first(request)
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

    def test_a_drawings_discovery_shares_nothing_with_its_caller(self) -> None:
        # The widths fixture "square" on gf180mcuD, whose decide pass selects
        # arrays: a decision whose discovery is built of the caller's own
        # mappings draws a discovery that keeps copies of them, so that
        # clearing them after the drawing request changes nothing that it
        # returned; and the decision's discovery, and the drawing's, hold
        # nothing that can change.
        given = _picture("widths", "square", "gf180mcuD")
        request = lowered.request_of(
            given.snapshot, given.graph, given.pins, given.objects
        )
        decision = passes.first(request)
        assert isinstance(decision, Decision)
        (selection,) = [
            f.clusters for f in decision.discovery.passes if f.clusters is not None
        ]
        gaps, before = dict(selection.gaps), dict(selection.before)
        self.assertTrue(gaps)
        mine = dataclasses.replace(selection, gaps=gaps, before=before)
        given_decision = dataclasses.replace(
            decision,
            discovery=Discovery(
                decision.discovery.groups,
                tuple(
                    f if f.clusters is None else dataclasses.replace(f, clusters=mine)
                    for f in decision.discovery.passes
                ),
            ),
        )
        placed = given.snapshot.widened(decision.gaps, decision.apart)
        assert placed.native_rows is not None
        drawing = Drawing(
            request,
            given_decision,
            lowered.rows_of(placed.native_rows),
            tuple(placed.shapes),
            placed.extent,
        )
        drawn = passes.drawing(drawing)
        gaps.clear()
        before.clear()
        self.assertEqual(drawn.discovery, decision.discovery)
        self.assertEqual(_held(decision.discovery, "discovery"), [])
        self.assertEqual(_held(drawn.discovery, "discovery"), [])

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
        decision = passes.first(
            lowered.request_of(layout.snapshot(), ROWS, ROWS_PINS, objects_of(native))
        )
        assert isinstance(decision, Decision)
        at, placed = _rows(decision.gaps[0])
        snapshot = at.snapshot()
        lowering = (snapshot, ROWS, ROWS_PINS, objects_of(placed))
        drawn = passes.first(lowered.request_of(*lowering))
        assert isinstance(drawn, Drawn)
        self.assertEqual(
            lowered._drawn_graph(drawn, snapshot), lowered.lower(*lowering)
        )


class PathsTest(unittest.TestCase):
    """The program's paths, on readable constructions, through its public
    messages alone. These assertions stay when the Python passes go: the
    same :lower target then runs the Rust (lowering_in_rust.md, step 9)."""

    def program(
        self, entry: str, request: Request | Drawing | RoomRequest
    ) -> Decision | Drawn | Room | None:
        """Ask the program, decoding its result or raising its failure."""
        files = runfiles.Create()
        assert files is not None
        program = files.Rlocation("_main/ic/ledare/layout/routing/lowering/lower")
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
            (first.shapes, first.cuts_chosen), (drawn.shapes, drawn.cuts_chosen)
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


class _Stop(Exception):
    """Stops a pass where it lowers (`_passes`)."""


def _pass(called: Mapping[str, Any]) -> str:
    """The pass that a call of `assembly.lower` with the arguments
    ``called`` is: the single-cut pass (``dry``), the decide pass
    (``free_gaps``), the draw pass (``drawing``), or the constraints built
    alone (``build_only``), "built", which the room reads; the room's
    single-cut pass built on through its completion, to find how it holds
    the orders that the layout states (``holding`` None), "completed"."""
    if called["drawing"]:
        return "draw"
    kind = "single-cut" if called["dry"] else "decide" if called["free_gaps"] else ""
    if called["build_only"]:
        if called["completing"] and called["holding"] is None:
            return f"{kind}, completed"
        return f"{kind}, built" if kind else "built"
    return kind


def _passes(run: Callable[[], object], count: int) -> list[tuple[str, bool]]:
    """The first ``count`` passes that ``run`` lowers (`assembly.lower`),
    each with whether it completes the orders that the graph leaves open,
    its ``completing`` as the lowering takes it, its default too: those
    before the last lowered, and the last stopped where it lowers."""
    lower = assembly.lower
    signature = inspect.signature(lower)
    found: list[tuple[str, bool]] = []

    def lowering(*args: Any, **kwargs: Any) -> Any:
        bound = signature.bind(*args, **kwargs)
        bound.apply_defaults()
        found.append((_pass(bound.arguments), bound.arguments["completing"]))
        if len(found) == count:
            raise _Stop
        return lower(*args, **kwargs)

    with mock.patch.object(assembly, "lower", lowering):
        try:
            run()
        except _Stop:
            pass
    return found


class CompletingTest(unittest.TestCase):
    def test_each_pass_completes_as_decided(self) -> None:
        # Which passes complete the orders that the graph leaves open
        # (decisions/authored_routing.md, "A picture's layout completes its
        # orders in the lowering's solve, ..."), by the flag that each gives
        # the lowering, each pass stopped where it lowers, the passes before
        # it lowered: the rows' track on gf180mcuD, the rows' gap auto, and
        # the vias' at a pinned gap where the track fits, whose decide pass
        # leaves the rows where they stand, so that the first request draws.
        # The room's single-cut pass is built once on through its
        # completion, to find how its solve holds the orders that the layout
        # states, and again before it, with them so held (room_of_test.py's
        # `test_the_room_holds_a_stated_order_as_the_draw_pass_holds_it`).
        layout, native = _rows()
        request = lowered.request_of(
            layout.snapshot(), ROWS, ROWS_PINS, objects_of(native)
        )
        at, placed = _rows(10000)
        pinned = lowered.request_of(at.snapshot(), VIAS, VIAS_PINS, objects_of(placed))
        decision = Decision(
            chosen={},
            offsets={},
            gaps=(),
            orders=(),
            apart=(),
            clusters=Clusters(),
            crossings=frozenset(),
            choices=(),
            targets={},
            stated=frozenset(),
        )
        assert request.placed.native_rows is not None
        drawing = Drawing(
            request,
            decision,
            request.placed.native_rows,
            request.placed.shapes,
            request.placed.extent,
        )
        conflict = Conflict((), 5, None, 0)
        room = RoomRequest(request, conflict, (), frozenset())
        frames, beside = _frames()
        frames_room = RoomRequest(
            lowered.request_of(
                frames.snapshot(), FRAMES, FRAMES_PINS, objects_of(beside)
            ),
            conflict,
            FRAMES.orders,
            frozenset(),
        )
        cases: tuple[tuple[str, Callable[[], object], list[tuple[str, bool]]], ...] = (
            (
                "the first request",
                lambda: passes.first(pinned),
                [("single-cut", True), ("decide", True), ("draw", False)],
            ),
            ("the drawing request", lambda: passes.drawing(drawing), [("draw", False)]),
            (
                "the room",
                lambda: passes.room_of(room),
                [("single-cut, completed", True), ("single-cut, built", True)],
            ),
            (
                "the room of frames side by side",
                lambda: passes.room_of(frames_room),
                [
                    ("single-cut, completed", True),
                    ("single-cut, built", True),
                    ("built", False),
                ],
            ),
            (
                "the room needed",
                lambda: passes.needed_room(request),
                [
                    ("single-cut", False),
                    ("decide, built", False),
                    ("built", False),
                ],
            ),
        )
        for name, run, expected in cases:
            with self.subTest(name):
                self.assertEqual(_passes(run, len(expected)), expected)

    def test_the_passes_that_complete_report_their_candidates(self) -> None:
        # The vias' at a pinned gap, which the first request draws: of its
        # passes, those that complete the orders that the graph leaves open,
        # the single-cut and decide passes, report their orders' candidates
        # in its discovery, in order; the draw pass, which completes none,
        # reports nothing.
        at, placed = _rows(10000)
        pinned = lowered.request_of(at.snapshot(), VIAS, VIAS_PINS, objects_of(placed))
        flags = _passes(lambda: passes.first(pinned), 3)
        self.assertEqual([completing for _, completing in flags], [True, True, False])
        drawn = passes.first(pinned)
        assert isinstance(drawn, Drawn)
        self.assertEqual(
            [f.candidates is not None for f in drawn.discovery.passes],
            [completing for _, completing in flags if completing],
        )


def _parsed(native: NativeRows, name: str) -> tuple[str | None, str]:
    """The role and the net of the placement's object ``name`` as the
    graph's order parsed them from the name before the records
    (`graph_order.places`): a row's bound, ``row.``; a box of one net's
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


class AlikeTest(unittest.TestCase):
    def test_the_request_holds_the_gaps_that_the_layout_states_equal(self) -> None:
        # The gaps of a statement of gaps held equal, by their two rows, as
        # the request's rows place them (`Rows.adjacent`), in the order
        # stated; a gap that isn't two adjacent rows of one frame refused.
        layout, native = _rows()
        layout.state(alike(("lower", "vss"), ("upper", "lower"), why="the test"))
        request = lowered.request_of(layout.snapshot(), ROWS, ROWS_PINS)
        self.assertEqual(
            least_gaps.stated_alike(request.placed.native_rows, request.stated),
            ((1, 0),),
        )
        wrong = Alike((("upper", "lower"), ("upper", "vss")), "the test")
        with self.assertRaisesRegex(LayoutError, "upper and vss aren't two adjacent"):
            least_gaps.stated_alike(request.placed.native_rows, (wrong,))
        self.assertEqual(least_gaps.stated_alike(None, (wrong,)), ())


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

    def test_a_box_of_a_dotted_nets_metal_is_keyed_by_its_net(self) -> None:
        # Net names may hold dots (circuit/validate.py). R1 from a.b to z
        # and R2 from z to a.b, in one row: its boxes of a.b's m1 and of
        # z's are one rectangle, which their nets' places in the
        # schematic's nets order. The graph's order keys each by its whole
        # net's place (`graph_order.places`), never by a part of a name
        # after its last dot, here b, which is no net.
        pdk = pdks.load("gf180mcuD")
        unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
        netlist = Netlist()
        netlist.add("R1", unit, a="a.b", b="z", body="vss")
        netlist.add("R2", unit, a="z", b="a.b", body="vss")
        ports = [inout("a.b"), inout("z"), ground("vss")]
        layout = Layout(netlist.build("dotted", ports), pdk)
        native = layout.place_rows(resistors("R1 R2", name="loads"))
        graph = core.Graph((), ())
        request = lowered.request_of(
            layout.snapshot(), graph, native.pins, objects_of(native)
        )
        places = graph_order.places(request, graph, tech=layout.tech)
        dotted, other = places.native["metal.loads.a.b"], places.native["metal.loads.z"]
        self.assertEqual(dotted[:3], other[:3])
        self.assertNotIn("b", places.nets)
        self.assertEqual((dotted[3], other[3]), (places.nets["a.b"], places.nets["z"]))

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


if __name__ == "__main__":
    unittest.main()
