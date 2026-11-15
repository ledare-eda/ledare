"""Write what the Python's lowering gives of first and drawing requests,
stopped where the Rust of the port stops, a matched device's first cut,
whose metal its drawing encloses it by (`contact_cuts`' `_on_line`, step
8b), which the crate `passes`' tests hold the Rust's to (passes_tests.rs's
`each_decided_or_drawn_case_is_the_pythons`): the curated corpus's first and
drawing requests, and those of a few of the lowering's tests, each made as
the test makes it, run in this process with the lowering's requests recorded
(recording.py), as the recorder of the full recording runs them. The tests'
are those whose decide or draw pass reaches what the corpus's don't: the
pads that a room brings near other shapes and their sides, a via of a single
cut beside an array's, the fills beside a run, cuts drawn before the routing
beside an array's, a matched device's first cut, whose metal keeps out of
a shield's gap, and a decide pass that draws with the orders that it
completes. And requests built by hand from the corpus's:
its square first request with an order of two of the vias that the arrays'
rule pairs, on their cut layer, stated, so that the layout holds it and the
decide pass doesn't state it again with the arrays' gaps (`_held`); first
requests whose descriptor gives a cut layer an array's reach whose sums
pass 64 bits, as the Python's int computes them, refused where a
difference or the discovery holds them (`_wide`); the square first request
with a cut whose via's pads the rules would take past 64 bits, and with an
array of cuts drawn before whose closing passes the raster's squares, each
refused before the rules' `_core` or the raster takes it (`_cut_edits`);
and the corpus's drawing
request with its decision's choices' members edited, refused where one
names no via of the graph and taken where a via is a member twice, of two
choices or of none (`_members`); and the corpus's matched-band first
request with its gates edited where the keep-off refuses them, each with
an edit that it takes, either side of the refusal's boundary (`_kept_off`);
and a test's first request whose cuts' spaces give a pitch of 0, below 0 and
above, refused where the pitch isn't positive, where the Python divided by
0 or never returned, and the corpus's rows-pinned first request with a
pitch below 0, which draws, as no via's room holds a place (`_pitches`);
and the corpus's requests that draw edited where the drawing checks its
exports and its cell, and with two matched gates of 2^63 nm^2 under equal
coverage, which draws (`_drawn`); and a wire between two pins, as drawn
and with a gate of nearly the whole plane under equal coverage, whose area
under m1 the drawn wire takes past the 128 bits in which the rules measure
it, refused in the drawing's check, and one that it doesn't, a net that
the module hasn't and a spacing that the drawing keeps; and two vias in
parallel on a square of m1 under one of m2, whose cuts the drawing fills
each on its side of the line between them (`_wires`).

Each case is a line: its name, the request's kind, the request as its
message's bytes in hex, then what the Python gives: "not_yet" where it
stops, its result as its message's bytes in hex, or "bug:" and the
exception's class; and the count and the SHA-256 of its trace's events, one
after another, each as the Rust program writes it (`_as_the_rust_writes`,
as room_cases.py's).

Usage: decided_cases <out.txt> <corpus entry.binpb>..."""

from __future__ import annotations

import hashlib
import sys
import unittest
from collections.abc import Iterator
from pathlib import Path
from typing import Any

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import statements_pb2
from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.layout.routing import graph_pb2
from ic.ledare.layout.routing.lowering import (
    cuts,
    lower,
    lowering_corpus_pb2,
    lowering_pb2,
    recording,
    trace_pb2,
    tracing,
)
from ic.ledare.layout.statements import clipped

_LOWERING = "ic.ledare.layout.routing.lowering"

# The tests, by their ids, and the places of the requests that they make
# that each case keeps.
TESTS = (
    (
        "lower_test.LowerTest.test_a_first_request_that_draws_and_one_that_decides",
        (0, 3),
    ),
    (
        "notch_test.NotchTest.test_the_fill_closes_the_notches_beside_the_run_between",
        (0,),
    ),
    (
        "requests_test.RequestsTest."
        "test_a_pictures_decision_with_completed_orders_draws_its_cell",
        (0, 1),
    ),
    (
        "arrays_before_test.LoweringTest."
        "test_a_via_ordered_beside_an_array_drawn_before_keeps_its_space",
        (0,),
    ),
    (
        "matched_vias_test.ShieldsTest.test_matched_metal_keeps_out_of_a_shield_s_gap",
        (0,),
    ),
    (
        "own_orders_test.LabelTest."
        "test_a_label_changes_nothing_that_the_lowering_reports",
        (0,),
    ),
)


# The largest int64.
MOST = 2**63 - 1

# The arrays' reach on a cut layer of a corpus's first request, past 64 bits
# with the grid or a cut's size: each case's name, its entry, the layer, the
# reach and a cut drawn before on it, of a net, where one is: the square,
# whose order of vias that the rule pairs states a difference past them,
# with or without a cut drawn before, which the Constraints refuse; and
# vias-stated, whose selection pairs none, its gap a grid step past the
# reach held at 2^63 - 1 nm and refused a nm past (`gaps_held`).
WIDE = (
    ("square-reach", "square", "via2", MOST, None),
    ("square-before", "square", "via2", MOST - 10, ("vss", (0, 0, 260, 260))),
    ("vias-stated-reach-held", "vias-stated", "via1", MOST - 5, None),
    ("vias-stated-reach-past", "vias-stated", "via1", MOST - 4, None),
)


# Edits of a cut of the square first request's descriptor, with cuts drawn
# before on it, of a net: each case's name, the cut, its fields and the cuts'
# corners. via2's cuts 2^62 nm across, whose via's pads `_core.via` would
# take past 64 bits (`graph_footprints._pads_held`), and their space 2^62
# nm, which only a via whose cuts fill regions reads; and via2's arrays'
# reach at 14,902 nm with a 4 x 4 array 520 nm apart drawn before, whose
# closing is 31,624 squares both ways (`array_rule._squares_held`).
CUT_EDITS: tuple[tuple[str, str, dict[str, int], tuple[tuple[int, int], ...]], ...] = (
    ("square-cut-size", "via2", {"size_nm": 2**62}, ()),
    ("square-cut-space", "via2", {"space_nm": 2**62}, ()),
    (
        "square-raster",
        "via2",
        {"array_reach_nm": 14902},
        tuple((520 * i, 520 * j) for i in range(4) for j in range(4)),
    ),
)


def _member_named(name: str) -> Any:
    """An edit of a decision: its first choice's first member's via named
    ``name``."""

    def edit(decision: Any) -> None:
        decision.choices[0].members[0].via = name

    return edit


def _twice(decision: Any) -> None:
    """An edit of a decision: its first choice's first member twice."""
    members = decision.choices[0].members
    members.add().CopyFrom(members[0])


def _in_two(decision: Any) -> None:
    """An edit of a decision: its first choice's first member its second
    choice's too."""
    decision.choices[1].members.add().CopyFrom(decision.choices[0].members[0])


def _none(decision: Any) -> None:
    """An edit of a decision: its first choice of no member."""
    del decision.choices[0].members[:]


# The edits of vias-stated's drawing request's decision, whose choices u
# and v each have their via alone as a member: refused, a member named for
# no node, for a pin and for a segment; taken, a member twice in its
# choice, a via of two choices, a choice of no member, and a member named
# for the other choice's via, which leaves its own of none.
MEMBERS = (
    ("absent", _member_named("absent")),
    ("pin", _member_named("w0")),
    ("segment", _member_named("w")),
    ("twice", _twice),
    ("in-two", _in_two),
    ("none", _none),
    ("other", _member_named("v")),
)


class _NotYet(Exception):
    """Where the Rust of the port stops."""


def _as_the_rust_writes(event: trace_pb2.Event) -> trace_pb2.Event:
    """``event`` as the Rust program writes it: a metric call's failure of
    a conflict, of no kind held, without its message, which the failures'
    formatter renders from its fields (traces.rs; compare.py renders the
    Rust's before it compares)."""
    kind = event.WhichOneof("kind")
    if kind not in ("solve", "minimum", "anchored", "conflict"):
        return event
    call = getattr(event, kind)
    failure = call.failure
    if not (
        call.WhichOneof("result") == "failure"
        and failure.kind == trace_pb2.Failure.CONSTRAINT
        and failure.HasField("conflict")
        and not failure.held
    ):
        return event
    copied = trace_pb2.Event()
    copied.CopyFrom(event)
    getattr(copied, kind).failure.ClearField("message")
    return copied


def _stopped(*args: Any, **kwargs: Any) -> Any:
    raise _NotYet()


def _line(name: str, message: lowering_pb2.LoweringRequest) -> str:
    """The case's line: the request, and what the Python's program gives of
    it, stopped where the Rust stops, with its trace's events: where a
    contact's via's first cut is a matched device's, which `_on_line` puts
    on its one cut's line, once its contact has read the rest of it."""
    saved = cuts._on_line
    setattr(cuts, "_on_line", _stopped)
    events = []
    try:
        with tracing.recording() as traces:
            try:
                result = lower.lowered(message).SerializeToString().hex()
            except _NotYet:
                result = "not_yet"
            except Exception as error:  # noqa: BLE001 - a bug's, kept as one.
                result = f"bug:{type(error).__name__}"
            events = [e for t in traces for e in t.events]
    finally:
        setattr(cuts, "_on_line", saved)
    digest = hashlib.sha256()
    for e in events:
        digest.update(_as_the_rust_writes(e).SerializeToString())
    kind = message.WhichOneof("request")
    return (
        f"{name} {kind} {message.SerializeToString().hex()} {result} "
        f"{len(events)} {digest.hexdigest()}"
    )


def _corpus(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The first and drawing requests of the corpus's entries, each named
    for its entry and its place there."""
    for path in sorted(paths, key=lambda p: Path(p).name):
        entry = lowering_corpus_pb2.CorpusEntry.FromString(Path(path).read_bytes())
        for n, message in enumerate(entry.requests):
            if message.WhichOneof("request") in ("first", "drawing"):
                yield f"{Path(path).stem}.{n}", message


def _held(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The corpus's square first request with vss.landing left of
    vss.landing.2 on via2, two vias whose 2 x 2 cuts the arrays' rule pairs,
    as an order of the graph's that the layout states (`order`), which it
    holds (`held_orders`)."""
    (path,) = (p for p in paths if Path(p).name == "square.binpb")
    entry = lowering_corpus_pb2.CorpusEntry.FromString(Path(path).read_bytes())
    message = lowering_pb2.LoweringRequest()
    message.CopyFrom(entry.requests[0])
    first = message.first
    pair = ["vss.landing", "vss.landing.2"]
    first.graph.orders.add(
        direction=graph_pb2.SpatialOrder.LEFT_TO_RIGHT, items=pair, layers=["via2"]
    )
    stated = first.stated.add().ordered
    stated.first, stated.second = pair
    stated.relation = statements_pb2.Ordered.LEFT_OF
    stated.layers.append("via2")
    yield "square-held.0", message


def _entry(paths: list[str], name: str) -> lowering_corpus_pb2.CorpusEntry:
    """The corpus's entry ``name``."""
    (path,) = (p for p in paths if Path(p).name == f"{name}.binpb")
    return lowering_corpus_pb2.CorpusEntry.FromString(Path(path).read_bytes())


def _wide(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The corpus's first requests with the arrays' reach of `WIDE`."""
    for name, entry, layer, reach, before in WIDE:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(_entry(paths, entry).requests[0])
        (cut,) = (c for c in message.first.rules.layout.cuts if c.name == layer)
        cut.array_reach_nm = reach
        if before is not None:
            net, (x0, y0, x1, y1) = before
            shape = message.first.placed.shapes.add(layer=layer, net=net)
            shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = x0, y0, x1, y1
        yield f"{name}.0", message


def _cut_edits(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The corpus's square first request with the cuts of `CUT_EDITS`, each
    cut drawn before 260 nm square, of vss."""
    for name, layer, fields, corners in CUT_EDITS:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(_entry(paths, "square").requests[0])
        (cut,) = (c for c in message.first.rules.layout.cuts if c.name == layer)
        for field, value in fields.items():
            setattr(cut, field, value)
        for x, y in corners:
            shape = message.first.placed.shapes.add(layer=layer, net="vss")
            shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = (
                x,
                y,
                x + 260,
                y + 260,
            )
        yield f"{name}.0", message


def _members(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The corpus's vias-stated drawing request with its decision's choices'
    members edited by each of `MEMBERS`."""
    written = _entry(paths, "vias-stated").requests[1]
    for name, edit in MEMBERS:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(written)
        edit(message.drawing.decision)
        yield f"vias-stated-{name}.1", message


def _rect_edited(message: Any, old: tuple[int, ...], new: tuple[int, ...]) -> None:
    """Each rectangle of ``message`` that is ``old`` made ``new``: a shape
    drawn before the routing, and the same shape where the native rows
    name it."""
    for field, value in message.ListFields():
        if field.message_type is None:
            continue
        for v in value if field.is_repeated else [value]:
            if v.DESCRIPTOR.name != "Rect":
                _rect_edited(v, old, new)
            elif (v.x0, v.y0, v.x1, v.y1) == old:
                v.x0, v.y0, v.x1, v.y1 = new


def _gate_from(first: Any, x0: int) -> None:
    """``first``, matched-band's first request, with M2's left gate, its
    poly and the diffusion left of it from ``x0`` rather than 260."""
    _rect_edited(first, (260, 3820, 1260, 5670), (x0, 3820, 1260, 5670))
    _rect_edited(first, (260, 4040, 1260, 5040), (x0, 4040, 1260, 5040))
    _rect_edited(first, (-260, 4040, 260, 5040), (-260, 4040, x0, 5040))


def _flat(first: Any, height: int) -> None:
    """``first``, matched-band's first request, with each gate's channel 5
    nm wide and ``height`` tall, and diffusion of its drain's net beside it."""
    for x0, net in ((-2780, "a"), (-1260, "vss"), (260, "b"), (1780, "vss")):
        _rect_edited(
            first, (x0, 4040, x0 + 1000, 5040), (x0, 4500, x0 + 5, 4500 + height)
        )
        shape = first.placed.shapes.add(layer="diff", net=net)
        shape.rect.x0, shape.rect.y0 = x0 + 5, 4040
        shape.rect.x1, shape.rect.y1 = x0 + 1000, 5040


def _unrelated(first: Any, x0: int, y1: int) -> None:
    """``first``, matched-band's first request, with its group asking for
    no unrelated conductors and its statement of the same metal left out,
    and M2's left gate from ``x0`` and up to ``y1``."""
    first.circuit.module.netlist.intents[0].match.geometry.append(
        circuit_pb2.MatchGroup.NO_UNRELATED_CONDUCTORS
    )
    del first.graph.same_metals[:]
    _rect_edited(first, (260, 3820, 1260, 5670), (x0, 3820, 1260, 5670))
    _rect_edited(first, (260, 4040, 1260, 5040), (x0, 4040, 1260, y1))
    _rect_edited(first, (-260, 4040, 260, 5040), (-260, 4040, x0, 5040))


# Edits of matched-band's first request that the keep-off refuses, each
# with one that it takes, on either side of the refusal's boundary: a
# column's place past its first point narrower than the grid, 4 nm, and a
# grid step wide; each member's gates less than a grid square in all, and
# a grid square each; and a group that asks for no unrelated conductors
# whose gate's edge, off the grid, takes its share of MP.10's 1 % off the
# grid, and one on the grid.
KEPT_OFF = (
    ("matched-band-place-narrow", lambda f: _gate_from(f, 284)),
    ("matched-band-place-a-step", lambda f: _gate_from(f, 285)),
    ("matched-band-gates-flat", lambda f: _flat(f, 2)),
    ("matched-band-gates-square", lambda f: _flat(f, 5)),
    ("matched-band-share-off-grid", lambda f: _unrelated(f, 261, 5041)),
    ("matched-band-share-on-grid", lambda f: _unrelated(f, 260, 5040)),
)


def _kept_off(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The corpus's matched-band first request edited by each of
    `KEPT_OFF`."""
    for name, edit in KEPT_OFF:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(_entry(paths, "matched-band").requests[0])
        edit(message.first)
        yield f"{name}.0", message


def _first(message: Any) -> Any:
    """``message``'s first request, or its drawing request's."""
    if message.WhichOneof("request") == "drawing":
        return message.drawing.first
    return message.first


def _export_net(net: str) -> Any:
    """An edit of a request: its first export's net ``net``."""

    def edit(message: Any) -> None:
        _first(message).graph.exports[0].net = net

    return edit


def _exports_of_runs(message: Any) -> None:
    """An edit of a request: each of its exports a run's."""
    for export in _first(message).graph.exports:
        export.run = True


def _finished(message: Any) -> None:
    """An edit of a request: its cell finished."""
    _first(message).placed.frozen = True


def _ordered(message: Any) -> None:
    """An edit of track-sky130A's first request: its two m3 wires' order,
    left to right, stated of the layout too, which the graph holds as it
    did and the drawing finds (`orders_found`)."""
    stated = _first(message).stated.add().ordered
    stated.first, stated.second = "wire.L.upper+1-tail+1", "wire.R.upper+1-tail+1"
    stated.relation = statements_pb2.Ordered.LEFT_OF
    stated.layers.append("m3")


def _export_dropped(message: Any) -> None:
    """An edit of a request: its first export left out, which its wire to
    the cell's edge no longer meets a neighbour's at."""
    del _first(message).graph.exports[0]


# A gate's width and height, which only Python's int and the crate
# `statements`' exact areas measure: 2^63 nm^2 each.
_GATE = (2**32, 2**31)


def _gates(message: Any) -> None:
    """An edit of a first request: two matched MOSFETs, M1 and M2, of one
    finger each, whose channels, 2^32 by 2^31 nm, stand one above the other
    1000 nm apart, far right of its routing, under a statement of the same
    metal by equal coverage, which no metal covers."""
    first = message.first
    netlist = first.circuit.module.netlist
    for net in ("g", "s", "d1", "d2", "b"):
        netlist.nets.append(net)
    for name, drain in (("M1", "d1"), ("M2", "d2")):
        mosfet = netlist.devices.add(name=name).mosfet
        mosfet.d, mosfet.g, mosfet.s, mosfet.b = drain, "g", "s", "b"
        mosfet.fingers = mosfet.multiplier = 1
    group = netlist.intents.add().match
    group.members[:] = ["M1", "M2"]
    group.geometry.append(circuit_pb2.MatchGroup.EQUAL_METAL_COVERAGE)
    first.graph.same_metals.add(
        name="off", members=["M1", "M2"], coverage=graph_pb2.SameMetal.EQUAL
    )
    (w, h), x = _GATE, 10**6
    for k, drain in ((0, "d1"), (1, "d2")):
        y = k * (h + 1000)
        for layer, net, rect in (
            ("diff", "", (x, y, x + w, y + h)),
            ("poly", "g", (x, y - 100, x + w, y + h + 100)),
            ("diff", "s", (x - 200, y, x, y + h)),
            ("diff", drain, (x + w, y, x + w + 200, y + h)),
        ):
            shape = first.placed.shapes.add(layer=layer, net=net)
            shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = rect


# Edits of the corpus's requests that draw, each refused, or drawn, by what
# the drawing checks of the graph and the cell (`realization.drawn_graph`):
# an export of a net that the module has no port of, and of a port of
# another net than its segment's, each refused; each export a run's,
# drawn where each names a segment, as the whole straight run, and refused
# where one names a pin; an export left out, whose wire to the edge then
# meets no neighbour's; the cell finished, a CellError; an order that the
# graph holds stated of the layout too, which the drawing finds; and the
# review's gates of 2^63 nm^2 under equal coverage, drawn.
DRAWN = (
    ("square", 1, "export-port", _export_net("nope")),
    ("square", 1, "export-net", _export_net("g")),
    ("square", 1, "export-runs", _exports_of_runs),
    ("square", 1, "export-dropped", _export_dropped),
    ("track-sky130A", 0, "export-runs", _exports_of_runs),
    ("track-sky130A", 0, "finished", _finished),
    ("track-sky130A", 0, "ordered", _ordered),
    ("track-sky130A", 0, "gates", _gates),
)


def _wire(rules: Any) -> lowering_pb2.LoweringRequest:
    """lower_tests.rs's `wire_request` on ``rules``: a wire up m1 of net x
    between two pins 20 um apart, whose decide pass draws."""
    message = lowering_pb2.LoweringRequest()
    first = message.first
    first.completion = lowering_pb2.Request.RULE
    first.rules.CopyFrom(rules)
    first.circuit.name = first.circuit.module.name = "review"
    first.circuit.module.kind = circuit_pb2.Module.MANUFACTURABLE
    first.circuit.module.ports.add(name="x", direction=circuit_pb2.Port.INOUT)
    first.circuit.module.netlist.nets.append("x")
    h = 10_000
    for rect in ((240, -h, 380, h), (0, -h, 380, -h + 140), (0, h - 140, 380, h)):
        shape = first.placed.shapes.add(layer="m1", net="x")
        shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = rect
    extent = first.placed.extent
    extent.x0, extent.y0, extent.x1, extent.y1 = 0, -h, 380, h
    for name, (y0, y1) in (("p", (-h, -h + 140)), ("q", (h - 140, h))):
        pin = first.pins.add(name=name)
        pin.shape.layer, pin.shape.net = "m1", "x"
        rect = pin.shape.rect
        rect.x0, rect.y0, rect.x1, rect.y1 = 0, y0, 140, y1
        first.graph.nodes.add().pin.CopyFrom(
            graph_pb2.Pin(name=name, source=name, native_area=graph_pb2.Pin.OFF)
        )
    first.graph.segments.add(
        name="wire", layer="m1", start="p", end="q", direction=graph_pb2.Segment.UP
    )
    first.objects.SetInParent()
    return message


# Most of the plane: M1's channel's half-width and its bottom, in nm.
_PLANE = 2**63 - 1000


def _covered(margin: int) -> Any:
    """An edit of the wire request: M1's one finger's channel nearly the
    whole plane, 2^128 nm^2, and m1 of net z drawn before the routing over
    it, clear of the wire by 1 um, so that all m1 drawn before over it, x's
    too, is 2^127 - 1 - ``margin`` nm^2 of it; and M2's finger small at the
    top, half under z's m1; M1 and M2 under a statement of the same metal by
    equal coverage. The drawn wire, 2.76 um^2 of m1 over M1's gate and the
    fills beside it, takes its area under m1 past 2^127 - 1, the 128 bits in
    which the rules measure it, where ``margin`` is less, which the
    drawing's check refuses (`check_kept_off`, `_union_held`), and the
    discovery, which reads what was drawn before, doesn't."""

    def edit(message: Any) -> None:
        first = message.first
        netlist = first.circuit.module.netlist
        netlist.nets.extend(["g", "s", "d1", "d2", "b", "z"])
        for name, drain in (("M1", "d1"), ("M2", "d2")):
            mosfet = netlist.devices.add(name=name).mosfet
            mosfet.d, mosfet.g, mosfet.s, mosfet.b = drain, "g", "s", "b"
            mosfet.fingers = mosfet.multiplier = 1
        group = netlist.intents.add().match
        group.members[:] = ["M1", "M2"]
        group.geometry.append(circuit_pb2.MatchGroup.EQUAL_METAL_COVERAGE)
        first.graph.same_metals.add(
            name="off", members=["M1", "M2"], coverage=graph_pb2.SameMetal.EQUAL
        )
        m = _PLANE
        top = m - 10**7
        y2 = top + 1000
        low, high = -11_000, 11_000
        width = 2 * m
        gate = Rect(-m, -m, m, top)
        drawn = union_area(
            c
            for s in first.placed.shapes
            if s.layer == "m1"
            and (c := clipped(Rect(s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1), gate))
            is not None
        )
        rows, extra = divmod(2**127 - 1 - margin - drawn - width * (low + m), width)
        shapes = [
            ("diff", "", (-m, -m, m, top)),
            ("poly", "g", (-m, -m - 100, m, top + 100)),
            ("diff", "s", (-m - 200, -m, -m, top)),
            ("diff", "d1", (m, -m, m + 200, top)),
            ("diff", "", (0, y2, 1000, y2 + 1000)),
            ("poly", "g", (0, y2 - 100, 1000, y2 + 1100)),
            ("diff", "s", (-200, y2, 0, y2 + 1000)),
            ("diff", "d2", (1000, y2, 1200, y2 + 1000)),
            ("m1", "z", (0, y2, 500, y2 + 1000)),
            ("m1", "z", (-m, -m, m, low)),
            ("m1", "z", (-m, high, m, high + rows)),
            ("m1", "z", (-m, high + rows, -m + extra, high + rows + 1)),
        ]
        for layer, net, rect in shapes:
            shape = first.placed.shapes.add(layer=layer, net=net)
            shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = rect
        extent = first.placed.extent
        extent.x0, extent.y0 = -m - 200, -m - 100
        extent.x1, extent.y1 = m + 200, y2 + 1100

    return edit


def _net_missing(message: Any) -> None:
    """An edit of the wire request: every shape drawn before it, and its
    pins, of a net y that the module hasn't, which the drawing refuses
    where it draws the wire on it (`_check_drawable`)."""
    first = message.first
    for shape in first.placed.shapes:
        shape.net = "y"
    for pin in first.pins:
        pin.shape.net = "y"


def _spacing(message: Any) -> None:
    """An edit of the wire request: m2 of net x drawn before it, 5 um left
    of it, and of a net y, 5 um right of it, and a spacing of x from y, which
    the drawing keeps for `finish`."""
    first = message.first
    first.circuit.module.netlist.nets.append("y")
    for net, x0 in (("x", -5140), ("y", 5000)):
        shape = first.placed.shapes.add(layer="m2", net=net)
        shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = (
            x0,
            -1000,
            x0 + 140,
            1000,
        )
    first.graph.spacings.add(name="xy", a=["x"], b=["y"], times=2)


def _shielded(rect: tuple[int, int, int, int]) -> Any:
    """An edit of the wire request: m3 of a net s drawn before it at
    ``rect``, and s shielded by a net g, which the cuts' check of shields
    reads, where no routing holds s's metal within the decks' 32 bits."""

    def edit(message: Any) -> None:
        first = message.first
        first.circuit.module.netlist.nets.extend(["s", "g"])
        stated = first.stated.add()
        stated.shielded.net, stated.shielded.by = "s", "g"
        shape = first.placed.shapes.add(layer="m3", net="s")
        shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = rect

    return edit


# A rectangle at the right end of 64 bits, whose edges' sum passes them.
_RIGHT_END = (2**63 - 1000, 0, 2**63 - 800, 5000)


def _routing_left_out(message: Any) -> None:
    """An edit of the wire request edited by `_shielded`: nothing but s's
    m3 drawn before it, and no routing."""
    first = message.first
    del first.placed.shapes[:-1]
    first.placed.extent.CopyFrom(first.placed.shapes[0].rect)
    first.ClearField("pins")
    first.graph.Clear()


def _alone(frozen: bool) -> Any:
    """An edit of the wire request: its pin p exported alone, without the
    wire or the pin q's node, in a cell finished where ``frozen``: nothing
    drawn reaches `_check_drawable`, so that `_at_edges`' `_check_open`
    refuses a finished cell."""

    def edit(message: Any) -> None:
        first = message.first
        del first.graph.nodes[1:]
        del first.graph.segments[:]
        first.graph.exports.add(net="x", segment="p")
        first.placed.frozen = frozen

    return edit


# The wire request edited by `_covered`, M1's area under m1 drawn before
# 1 um^2 below 2^127 - 1, refused in the drawing's check, and 100 um^2 below,
# more than the routing's whole area, drawn; its nets one that the module
# hasn't, refused; a spacing that it keeps; s's m3 drawn before it, which
# its shield's check reads, at the right end of 64 bits, wider than them,
# and without the routing, each drawn; and its pin exported alone, drawn,
# and in a finished cell, refused.
COVERED = (
    ("covered-past", _covered(10**6)),
    ("covered-held", _covered(10**8)),
    ("net-missing", _net_missing),
    ("spaced", _spacing),
    ("shield-right-end", _shielded(_RIGHT_END)),
    ("shield-wide", _shielded((-(2**62) - 1000, 0, 2**62 + 1000, 5000))),
    (
        "shield-unrouted",
        lambda message: (_shielded(_RIGHT_END)(message), _routing_left_out(message)),
    ),
    ("export-alone", _alone(False)),
    ("export-alone-finished", _alone(True)),
)


def _piece(rules: Any) -> lowering_pb2.LoweringRequest:
    """On ``rules``: m1 of net a drawn before, 3 um square, two pins of m1
    on its left and right thirds, a via at each up to m2, and from each a
    wire on m2 to a pin of m2 as large as the square over it. Neither via
    is a connection by one cut alone, as both join the same two pieces, so
    each stays one cut in the solve, and the drawing fills each one's side
    of the line between them (`contact_cuts`)."""
    message = lowering_pb2.LoweringRequest()
    first = message.first
    first.completion = lowering_pb2.Request.RULE
    first.rules.CopyFrom(rules)
    first.circuit.name = first.circuit.module.name = "piece"
    first.circuit.module.kind = circuit_pb2.Module.MANUFACTURABLE
    first.circuit.module.ports.add(name="a", direction=circuit_pb2.Port.INOUT)
    first.circuit.module.netlist.nets.append("a")
    size = 3000
    shape = first.placed.shapes.add(layer="m1", net="a")
    shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = 0, 0, size, size
    for name, layer, rect, drawn in (
        ("p1", "m1", (0, 0, size // 3, size), False),
        ("p2", "m1", (size - size // 3, 0, size, size), False),
        ("rp", "m2", (0, 0, size, size), True),
    ):
        if drawn:
            shape = first.placed.shapes.add(layer=layer, net="a")
            shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = rect
        pin = first.pins.add(name=name)
        pin.shape.layer, pin.shape.net = layer, "a"
        pin.shape.rect.x0, pin.shape.rect.y0, pin.shape.rect.x1, pin.shape.rect.y1 = (
            rect
        )
        first.graph.nodes.add().pin.CopyFrom(
            graph_pb2.Pin(name=name, source=name, native_area=graph_pb2.Pin.OFF)
        )
    for via, at in (("v1", "p1"), ("v2", "p2")):
        first.graph.nodes.add().via.CopyFrom(
            graph_pb2.Via(name=via, bottom="m1", top="m2", at=at)
        )
    first.graph.segments.add(
        name="w1", layer="m2", start="v1", end="rp", direction=graph_pb2.Segment.RIGHT
    )
    first.graph.segments.add(
        name="w2", layer="m2", start="v2", end="rp", direction=graph_pb2.Segment.LEFT
    )
    extent = first.placed.extent
    extent.x0, extent.y0, extent.x1, extent.y1 = 0, 0, size, size
    first.objects.SetInParent()
    return message


def _wires(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The wire request on the corpus's track-sky130A's rules, as drawn, and
    edited by each of `COVERED`."""
    rules = _entry(paths, "track-sky130A").requests[0].first.rules
    yield "wire.0", _wire(rules)
    for name, edit in COVERED:
        message = _wire(rules)
        edit(message)
        yield f"wire-{name}.0", message
    yield "piece-sky130A.0", _piece(rules)
    gf180 = _entry(paths, "square").requests[0].first.rules
    assert gf180.name == "gf180mcuD", gf180.name
    yield "piece-gf180mcuD.0", _piece(gf180)


def _drawn(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The corpus's requests edited by each of `DRAWN`."""
    for entry, n, name, edit in DRAWN:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(_entry(paths, entry).requests[n])
        edit(message)
        yield f"{entry}-{name}.{n}", message


def _recorded(test: str) -> list[lowering_pb2.LoweringRequest]:
    """The requests that the lowering's test `test`, by its id, makes."""
    suite = unittest.defaultTestLoader.loadTestsFromName(f"{_LOWERING}.{test}")
    result = unittest.TestResult()
    with recording.recording() as kept:
        suite.run(result)
    assert result.wasSuccessful(), (test, result.errors, result.failures)
    return kept


def _tests() -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The requests that each of `TESTS` makes, at the places that it keeps,
    each named for its test and its place."""
    for test, places in TESTS:
        kept = _recorded(test)
        for n in places:
            yield f"{test.split('.')[0]}.{n}", kept[n]


# The test whose first request reaches `cut_room.places` through
# `contact_cuts` whatever its cuts' spaces, as it chooses no via's two cuts,
# which reads them before (`via_rows.two_cuts`).
SPACED = (
    "segments_test.SegmentsTest."
    "test_connected_via_pads_close_only_subspacing_run_notches"
)

# Edits of every cut's space of a first request, each by the cut's size:
# a pitch of 0, where `cut_room._centred` divided by it, a bare
# ZeroDivisionError; one below 0, where `cut_room._outward` took the same
# place again and again and never returned; and half the size, a positive
# pitch, which draws.
SPACES = (
    ("pitch-0", lambda size: -size),
    ("pitch-below-0", lambda size: -1000),
    ("pitch-half", lambda size: -(size // 2)),
)


def _spaced(message: lowering_pb2.LoweringRequest, space: Any) -> None:
    """``message``, a first request, with each cut's space ``space`` of its
    size."""
    for cut in message.first.rules.layout.cuts:
        cut.space_nm = space(cut.size_nm)


def _pitches(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """`SPACED`'s first request with each of `SPACES`, refused where the
    pitch isn't positive, and the corpus's rows-pinned first request with
    the pitch below 0, which draws, as no cut's room holds a place."""
    written = _recorded(SPACED)[0]
    for name, space in SPACES:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(written)
        _spaced(message, space)
        yield f"segments-{name}.0", message
    message = lowering_pb2.LoweringRequest()
    message.CopyFrom(_entry(paths, "rows-pinned").requests[0])
    _spaced(message, SPACES[1][1])
    yield "rows-pinned-pitch-below-0.0", message


def main(argv: list[str]) -> None:
    out, *corpus = argv
    made = (
        *_corpus(corpus),
        *_held(corpus),
        *_wide(corpus),
        *_cut_edits(corpus),
        *_members(corpus),
        *_kept_off(corpus),
        *_tests(),
        *_pitches(corpus),
        *_drawn(corpus),
        *_wires(corpus),
    )
    lines = [_line(name, m) for name, m in made]
    Path(out).write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main(sys.argv[1:])
