"""Tests the lowering's two requests (`passes.first`, `passes.drawing`;
decisions/authored_routing.md, "The lowering is a pure function from data to
data, ..."): where the solve moves the native rows, the first request
returns its decision as values (`Decision`), which, built again field by
field from those values, with the rows placed at its gaps by
`Snapshot.widened`, draws the cell that `lower`, the caller's side, draws;
the drawing request reads nothing of the first's in process but its
request. The decisions carry each field filled, between them: the cuts
chosen and the single-cut pass's choices, targets and stated vias, the
orders that a picture's completion took (`own`), the gaps between frames,
the arrays' rule's selection and the crossings of a matched band under
equal coverage. Where the solve leaves the rows where they stand, the first
request draws. The rows that a request holds are the lowering's own
(`lowered.rows_of`): what the lowering reads of the placement's, field by
field, as values that hold nothing of the placement's, their objects records
with the role and the net that the graph's order read from their names
before (`Object`). Each pass gives the lowering whether it completes the
orders that the graph leaves open: the first request's single-cut and
decide passes complete them, and the room's single-cut pass holds the
stated orders as they do, but builds its constraints before it would
complete any; the draw pass, the crossings' discovery and the constraints
built again for the room complete none."""

from __future__ import annotations

import copy
import dataclasses
import inspect
import unittest
from collections.abc import Callable, Mapping, Sequence
from types import MappingProxyType
from typing import Any
from unittest import mock

from ic.ledare import units
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Layout,
    NativeRows,
    Routed,
    Snapshot,
    auto,
    frame,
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
    open_orders,
    passes,
)
from ic.ledare.layout.routing.lowering.metric import Conflict
from ic.ledare.layout.routing.lowering.request import Drawing, RoomRequest
from ic.ledare.layout.routing.lowering.results import (
    Clusters,
    Decision,
    Drawn,
    Joined,
    Lack,
)
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import fixture_goldens
from ic.ledare.layout.rows.placed import Gap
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
    alike: Sequence[Sequence[int]] = ()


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


def _rebuilt(decision: Decision) -> Decision:
    """``decision`` built again field by field from its values, deep
    copied, sharing no mutable object with it."""
    clusters = decision.clusters
    return Decision(
        chosen=dict(decision.chosen),
        offsets=dict(decision.offsets),
        gaps=tuple(decision.gaps),
        orders=copy.deepcopy(decision.orders),
        apart=tuple(decision.apart),
        clusters=Clusters(
            pairs=copy.deepcopy(clusters.pairs),
            gaps={layer: tuple(gaps) for layer, gaps in clusters.gaps.items()},
            tight=copy.deepcopy(clusters.tight),
            before={
                held: copy.deepcopy(before) for held, before in clusters.before.items()
            },
        ),
        crossings=copy.deepcopy(decision.crossings),
        choices=copy.deepcopy(decision.choices),
        targets={via: frozenset(cuts) for via, cuts in decision.targets.items()},
        stated=frozenset(decision.stated),
    )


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
        draws through the drawing request what `lower` draws."""
        arguments = (
            given.snapshot,
            given.graph,
            given.pins,
            given.objects,
        )
        request = lowered.request_of(*arguments, alike=given.alike)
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
        drawn = lowered._drawn_graph(passes.drawing(drawing), placed)
        by_lower = lowered.lower(*arguments, alike=given.alike)
        self.assertEqual(drawn, by_lower)
        self.assertEqual(_routed(drawn), _routed(by_lower))
        self.assertEqual(drawn.routed.snapshot.shapes, by_lower.routed.snapshot.shapes)
        self.assertIs(drawn.native, placed.native_rows)
        return decision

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
            tech: Tech, joined: Joined, lack: Lack
        ) -> tuple[SpatialOrder, ...]:
            seen.append(joined)
            return offered(tech, joined, lack)

        request = lowered.request_of(
            given.snapshot, given.graph, given.pins, given.objects, alike=given.alike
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
        # the gaps between the frames, each filled.
        decision = self.assert_drawn_by_the_decision(
            _picture("frames", "top gaps=auto", "gf180mcuD")
        )
        for field in ("chosen", "choices", "targets", "orders", "apart"):
            with self.subTest(field=field):
                self.assertTrue(getattr(decision, field))
        self.assertTrue(any(o.own for o in decision.orders))
        self.assertTrue(decision.clusters.gaps)

    def test_a_pictures_decision_with_the_arrays_selection_draws_its_cell(
        self,
    ) -> None:
        # The widths fixture "square" on gf180mcuD: the pairs of vias that
        # the arrays' rule holds apart, and those held tight, filled.
        decision = self.assert_drawn_by_the_decision(
            _picture("widths", "square", "gf180mcuD")
        )
        clusters = decision.clusters
        for field in ("pairs", "gaps", "tight"):
            with self.subTest(field=field):
                self.assertTrue(getattr(clusters, field))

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
        self.assertEqual({owner for owner, _, _ in decision.crossings}, {"a", "b"})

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


class _Stop(Exception):
    """Stops a pass where it lowers (`_passes`)."""


def _pass(called: Mapping[str, Any]) -> str:
    """The pass that a call of `assembly.lower` with the arguments
    ``called`` is: the single-cut pass (``dry``), the decide pass
    (``free_gaps``), the draw pass (``drawing``), or the constraints built
    alone (``build_only``), "built", which the room reads."""
    if called["drawing"]:
        return "draw"
    kind = "single-cut" if called["dry"] else "decide" if called["free_gaps"] else ""
    if called["build_only"]:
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
        # The room's single-cut pass holds the stated orders as the first
        # request's does, but raises Built before it would complete any.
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
            ("the room", lambda: passes.room_of(room), [("single-cut, built", True)]),
            (
                "the room of frames side by side",
                lambda: passes.room_of(frames_room),
                [("single-cut, built", True), ("built", False)],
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
