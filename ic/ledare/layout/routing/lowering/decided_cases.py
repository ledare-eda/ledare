"""Write what the Python's lowering gives of first and drawing requests,
which the crate `passes`' tests hold the Rust's to (passes_tests.rs's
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
each on its side of the line between them (`_wires`); the square first
request, the matched-vias test's and a bend between two pins, each with its
descriptor edited either side of where a via's pads or two cuts' region
would be drawn empty or its cuts counted at a pitch of 0 (`_drawable`); a
via's pad at the edge of 64 bits, refused where its shape passes them
(`_edges`); the corpus's square
first request and vias-stated's drawing request with a grid of 0, below 0
and of 1 nm, refused where it isn't positive, the square's below 0 within a
guard, as the Python never returned on it before (`_grids`); and a via up
from m1 to m3, its first request and the room that it needs, whose m3 pad
an enclosure below 0 empties, with m2's least width and without it, the
rules' error first (`_rules_first`); and first requests whose cuts'
arrays' reach is below 0, refused where the closing would grow their cuts
by half of it, and above, the square's drawing request whose reach cancels
its cuts' size, refused, and a nm below it, and first requests whose m2
drawn space the rules compute at the most in 64 bits and a nm past it,
refused (`_reaches`).

Each case is a line: its name, the request's kind, the request as its
message's bytes in hex, then what the Python gives: its result as its
message's bytes in hex, or "bug:" and the
exception's class; and the count and the SHA-256 of its trace's events, one
after another, each as the Rust program writes it (`_as_the_rust_writes`,
as room_cases.py's).

Usage: decided_cases <out.txt> <corpus entry.binpb>..."""

from __future__ import annotations

import hashlib
import signal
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
        "matched_vias_test.SpacesTest."
        "test_the_lowering_hands_the_cuts_its_proof_s_spaces",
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


class _Unanswered(BaseException):
    """A guarded case that gave no answer within its guard (`GUARDED`): not
    an exception that a case's line keeps, so that it fails the build."""


def _line(
    name: str, message: lowering_pb2.LoweringRequest, guard: int | None = None
) -> str:
    """The case's line: the request, and what the Python's program gives of
    it, with its trace's events; within ``guard`` seconds, where given, or
    the build fails."""

    def unanswered(signum: int, frame: object) -> None:
        raise _Unanswered(f"{name}: no answer within {guard} s")

    if guard is not None:
        signal.signal(signal.SIGALRM, unanswered)
        signal.alarm(guard)
    with tracing.recording() as traces:
        try:
            result = lower.lowered(message).SerializeToString().hex()
        except Exception as error:  # noqa: BLE001 - a bug's, kept as one.
            result = f"bug:{type(error).__name__}"
        finally:
            signal.alarm(0)
        events = [e for t in traces for e in t.events]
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


def _shielded_between(net: str) -> Any:
    """An edit of the wire request: m3 of a net s drawn before it, s
    shielded by a net g, g's m3 0.3 um from it on each side, and between s
    and g's on its right a column of m4 of ``net``, which the cuts' check of
    shields reads, as any other net's, or where its name holds a space,
    refuses, where the Python split its words and raised a bare ValueError
    (statements.py's `_with_a_space`)."""

    def edit(message: Any) -> None:
        first = message.first
        first.circuit.module.netlist.nets.extend(["s", "g", net])
        stated = first.stated.add()
        stated.shielded.net, stated.shielded.by = "s", "g"
        x, w = 5000, 300
        shapes = [("m3", "s", (x, 0, x + w, 3000))]
        shapes += [("m3", "g", (gx, -100, gx + w, 3100)) for gx in (x - 600, x + 600)]
        shapes.append(("m4", net, (x + 350, 1000, x + 550, 2500)))
        for layer, of, rect in shapes:
            shape = first.placed.shapes.add(layer=layer, net=of)
            shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = rect

    return edit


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
# and without the routing, each drawn; another net's column between s's
# and its shield, drawn, and of a net named with a space, refused; and its
# pin exported alone, drawn, and in a finished cell, refused.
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
    ("shield-between", _shielded_between("bc")),
    ("shield-between-spaced", _shielded_between("b c")),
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
    named: set[str] = set()
    for test, places in TESTS:
        kept = _recorded(test)
        module, kind = test.split(".")[:2]
        for n in places:
            # Its module's name, and its class's too where another test of
            # the module came first.
            name = f"{module}.{n}"
            if name in named:
                name = f"{module}.{kind}.{n}"
            named.add(name)
            yield name, kept[n]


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


# The matched-vias test whose first request draws a matched device's
# first vias, which the pads' figures read.
MATCHED = "matched_vias_test.ShieldsTest.test_matched_metal_keeps_out_of_a_shield_s_gap"


def _figures(figure: int, layers: tuple[str, ...]) -> Any:
    """An edit of a first request: its descriptor's figure for a matched
    device's cuts by each of ``layers`` ``figure``."""

    def edit(message: Any) -> None:
        limits = message.first.rules.signoff.matched_cuts.limits
        for enclosure in limits.enclosures:
            if enclosure.layer in layers:
                enclosure.enclosure_nm = figure

    return edit


def _cut_field(cut: str, field: str, value: int) -> Any:
    """An edit of a first request: its descriptor's ``cut``'s ``field``
    ``value``."""

    def edit(message: Any) -> None:
        (found,) = (c for c in message.first.rules.layout.cuts if c.name == cut)
        setattr(found, field, value)

    return edit


def _enclosures(cut: str, layer: str, value: int) -> Any:
    """An edit of a first request: its descriptor's enclosure of ``cut`` by
    ``layer``, on its sides and its ends, ``value``."""

    def edit(message: Any) -> None:
        for rule in message.first.rules.layout.rules:
            if rule.layer == layer and rule.other == cut:
                rule.enclosure_nm = rule.end_enclosure_nm = value

    return edit


def _bend(rules: Any, width: int) -> lowering_pb2.LoweringRequest:
    """On ``rules``: a pin p of m2 and a pin q of m3, each ``width`` nm
    square, a via v between them, not at a pin, and wires on m2 from p right
    to v and on m3 from v up to q, a width stating both ``width`` wide, so
    that v's via2 cuts fill a region (`widths.arrays`)."""
    message = lowering_pb2.LoweringRequest()
    first = message.first
    first.completion = lowering_pb2.Request.RULE
    first.rules.CopyFrom(rules)
    first.circuit.name = first.circuit.module.name = "bend"
    first.circuit.module.kind = circuit_pb2.Module.MANUFACTURABLE
    first.circuit.module.ports.add(name="x", direction=circuit_pb2.Port.INOUT)
    first.circuit.module.netlist.nets.append("x")
    far = 3000
    for name, layer, at in (("p", "m2", 0), ("q", "m3", far)):
        rect = (at, at, at + width, at + width)
        shape = first.placed.shapes.add(layer=layer, net="x")
        shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = rect
        pin = first.pins.add(name=name)
        pin.shape.layer, pin.shape.net = layer, "x"
        pin.shape.rect.x0, pin.shape.rect.y0, pin.shape.rect.x1, pin.shape.rect.y1 = (
            rect
        )
        first.graph.nodes.add().pin.CopyFrom(
            graph_pb2.Pin(name=name, source=name, native_area=graph_pb2.Pin.OFF)
        )
    first.graph.nodes.add().via.CopyFrom(graph_pb2.Via(name="v", bottom="m2", top="m3"))
    first.graph.segments.add(
        name="s1", layer="m2", start="p", end="v", direction=graph_pb2.Segment.RIGHT
    )
    first.graph.segments.add(
        name="s2", layer="m3", start="v", end="q", direction=graph_pb2.Segment.UP
    )
    first.graph.widths.add(name="w", nets=["x"], nm=width, layers=["m2", "m3"])
    extent = first.placed.extent
    extent.x0, extent.y0, extent.x1, extent.y1 = 0, 0, far + width, far + width
    first.objects.SetInParent()
    return message


# Edits on each side of where `primitives.via` would draw a pad empty or
# divide by a pitch of 0, and `via_rows.two_cuts` would draw an empty
# region, each refused before: the square first request's via1 cuts 0 nm
# and 5 nm wide, 640 nm and 635 nm apart below 0, whose two cuts' region is
# 0 nm long with their inset and 5 nm, which their pads' inset leaves
# nothing of, and enclosed by m1 by 130 nm below 0, as half the cut, and
# 125 nm; the matched-vias test's figures 130 nm and 125 nm below 0, on
# both conductors and on m2 alone; and the bend's via2 cuts' region, 300
# nm, inset by an end enclosure of 150 nm, which leaves nothing, and of 145
# nm, and in its region of 1,000 nm the cuts 200 nm apart below 0, a pitch
# of 0, and 195 nm.
DRAWABLE = (
    ("square", "cut-size-0", _cut_field("via1", "size_nm", 0)),
    ("square", "cut-size-5", _cut_field("via1", "size_nm", 5)),
    ("square", "two-cuts-empty", _cut_field("via1", "space_nm", -640)),
    ("square", "two-cuts-inset", _cut_field("via1", "space_nm", -635)),
    ("square", "pad-empty", _enclosures("via1", "m1", -130)),
    ("square", "pad-held", _enclosures("via1", "m1", -125)),
    (MATCHED, "figure-empty", _figures(-130, ("m1", "m2"))),
    (MATCHED, "figure-held", _figures(-125, ("m1", "m2"))),
    (MATCHED, "figure-above-empty", _figures(-130, ("m2",))),
    (MATCHED, "figure-above-held", _figures(-125, ("m2",))),
    ("bend-300", "region-empty", _enclosures("via2", "m2", 150)),
    ("bend-300", "region-held", _enclosures("via2", "m2", 145)),
    ("bend-1000", "pitch-0", _cut_field("via2", "space_nm", -200)),
    ("bend-1000", "pitch-5", _cut_field("via2", "space_nm", -195)),
)


def _drawable(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """`DRAWABLE`'s requests: the corpus's square first request, the
    matched-vias test's, and the bend on track-sky130A's rules, each edited."""
    sky130 = _entry(paths, "track-sky130A").requests[0].first.rules
    for source, name, edit in DRAWABLE:
        if source == "square":
            message = lowering_pb2.LoweringRequest()
            message.CopyFrom(_entry(paths, "square").requests[0])
        elif source == MATCHED:
            message = _recorded(MATCHED)[0]
            source = "matched_vias_test"
        else:
            message = _bend(sky130, int(source.split("-")[1]))
        edit(message)
        yield f"{source}-{name}.0", message


def _edge(rules: Any, x: int, dx: int, dy: int) -> lowering_pb2.LoweringRequest:
    """On ``rules``, sky130A's, its m1 enclosing via1 by 0 and its m2 by 85
    nm: two pins of m1 of net x, each a cut of via1 square, centred at
    (``x``, 0) and ``dx`` right and ``dy`` up of it, a via up to m2 at each,
    whose point its pin bounds, and a wire on m2 between them, so that each
    via's m2 pad stands 85 nm past its pin, past 64 bits where the pin
    stands within 85 nm of them."""
    message = lowering_pb2.LoweringRequest()
    first = message.first
    first.completion = lowering_pb2.Request.RULE
    first.rules.CopyFrom(rules)
    for rule in first.rules.layout.rules:
        if rule.other == "via1" and rule.layer in ("m1", "m2"):
            value = 85 if rule.layer == "m2" else 0
            rule.enclosure_nm = rule.end_enclosure_nm = value
    first.circuit.name = first.circuit.module.name = "edge"
    first.circuit.module.kind = circuit_pb2.Module.MANUFACTURABLE
    first.circuit.module.ports.add(name="x", direction=circuit_pb2.Port.INOUT)
    first.circuit.module.netlist.nets.append("x")
    half = 75
    boxes = []
    for name, (cx, cy) in (("p", (x, 0)), ("q", (x + dx, dy))):
        rect = (cx - half, cy - half, cx + half, cy + half)
        boxes.append(rect)
        shape = first.placed.shapes.add(layer="m1", net="x")
        shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = rect
        pin = first.pins.add(name=name)
        pin.shape.layer, pin.shape.net = "m1", "x"
        pin.shape.rect.x0, pin.shape.rect.y0, pin.shape.rect.x1, pin.shape.rect.y1 = (
            rect
        )
        first.graph.nodes.add().pin.CopyFrom(
            graph_pb2.Pin(name=name, source=name, native_area=graph_pb2.Pin.OFF)
        )
        first.graph.nodes.add().via.CopyFrom(
            graph_pb2.Via(name=f"v{name}", bottom="m1", top="m2", at=name)
        )
    extent = first.placed.extent
    extent.x0, extent.y0 = min(b[0] for b in boxes), min(b[1] for b in boxes)
    extent.x1, extent.y1 = max(b[2] for b in boxes), max(b[3] for b in boxes)
    first.graph.segments.add(
        name="wire",
        layer="m2",
        start="vp",
        end="vq",
        direction=graph_pb2.Segment.RIGHT if dx >= abs(dy) else graph_pb2.Segment.UP,
    )
    first.objects.SetInParent()
    return message


# The largest coordinate on sky130A's 5 nm grid.
_TOP = 2**63 - 3

# `_edge`'s pins, where vq's m2 pad's right edge solves to 85 nm past
# `_TOP`, refused where `Footprint.shape` takes it, and to `_TOP`, which the
# proof refuses past 32 bits instead (`_cornered`), and 5 nm past it; the
# two pins one above the other, where both pads pass, vp's refused first;
# and vp's pad's left edge 85 nm past the least coordinate on the grid.
EDGES = (
    ("past", _TOP - 1075, 1000, 0),
    ("held", _TOP - 1160, 1000, 0),
    ("past-5", _TOP - 1155, 1000, 0),
    ("both", _TOP - 75, 0, 1000),
    ("left", -_TOP + 75, 1000, 0),
)


def _edges(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """`EDGES`' requests on track-sky130A's rules."""
    rules = _entry(paths, "track-sky130A").requests[0].first.rules
    for name, x, dx, dy in EDGES:
        yield f"edge-{name}.0", _edge(rules, x, dx, dy)


def _grid_of(message: lowering_pb2.LoweringRequest) -> Any:
    """The descriptor that ``message``, a first or a drawing request, reads."""
    if message.WhichOneof("request") == "drawing":
        return message.drawing.first.rules
    return message.first.rules


# Edits of a request's descriptor's grid, refused as its rules are built
# where it isn't positive (`passes._rules`): each case's name, its entry, the
# request's place there and the grid. 0, by which the rules divided at the
# first length that they snapped or stepped, a bare ZeroDivisionError; 5 nm
# below 0, at which graph_rows' `least_length` grew a run's length for ever
# on the square's first request, and by which vias-stated's drawing request
# drew; and 1 nm, the least grid that is positive, by which each gives its
# decision or its drawing.
GRIDS = (
    ("square-grid-0", "square", 0, 0),
    ("square-grid-below-0", "square", 0, -5),
    ("square-grid-1", "square", 0, 1),
    ("vias-stated-grid-below-0", "vias-stated", 1, -5),
    ("vias-stated-grid-1", "vias-stated", 1, 1),
)

# The cases whose Python never returned before its refusal, each with the
# seconds within which it must answer now: a guard, so that a lowering that
# loops again fails the build by name rather than holding it.
GUARDED = {"square-grid-below-0.0": 60}


def _grids(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The corpus's requests with the grids of `GRIDS`."""
    for name, entry, n, grid in GRIDS:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(_entry(paths, entry).requests[n])
        _grid_of(message).grid_nm = grid
        yield f"{name}.{n}", message


def _via_up(rules: Any, no_width: bool) -> lowering_pb2.Request:
    """On ``rules``, sky130A's, with m3's enclosure of via2 100 nm below 0,
    which empties its pad, and, where ``no_width``, m2's least width 0,
    which `primitives.via` reads before, at m2's pad of via1: a pin p of m1
    of net x, 2 um square, and a via v from m1 up to m3 at it."""
    first = lowering_pb2.Request()
    first.completion = lowering_pb2.Request.RULE
    first.rules.CopyFrom(rules)
    for rule in first.rules.layout.rules:
        if rule.layer == "m3" and rule.other == "via2":
            rule.enclosure_nm = rule.end_enclosure_nm = -100
    if no_width:
        (m2,) = (layer for layer in first.rules.layout.layers if layer.name == "m2")
        m2.min_width_nm = 0
    first.circuit.name = first.circuit.module.name = "via-up"
    first.circuit.module.kind = circuit_pb2.Module.MANUFACTURABLE
    first.circuit.module.ports.add(name="x", direction=circuit_pb2.Port.INOUT)
    first.circuit.module.netlist.nets.append("x")
    shape = first.placed.shapes.add(layer="m1", net="x")
    shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = (-1000,) * 2 + (
        1000,
    ) * 2
    first.placed.extent.CopyFrom(shape.rect)
    pin = first.pins.add(name="p")
    pin.shape.CopyFrom(shape)
    first.graph.nodes.add().pin.CopyFrom(
        graph_pb2.Pin(name="p", source="p", native_area=graph_pb2.Pin.OFF)
    )
    first.graph.nodes.add().via.CopyFrom(
        graph_pb2.Via(name="v", bottom="m1", top="m3", at="p")
    )
    first.objects.SetInParent()
    return first


def _rules_first(
    paths: list[str],
) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """`_via_up`'s first request and the room that it needs, on
    track-sky130A's rules: with m2's least width, refused where the m3 pad
    is empty, which gives no room, and without it, the rules' error, which
    `primitives.via` gives at m2's pad first, before the pads' check of the
    later one (`graph_footprints._pads_drawable`)."""
    rules = _entry(paths, "track-sky130A").requests[0].first.rules
    for name, no_width in (("via-up-pad-empty", False), ("via-up-no-width", True)):
        first = _via_up(rules, no_width)
        yield f"{name}.0", lowering_pb2.LoweringRequest(first=first)
        yield f"{name}.needed", lowering_pb2.LoweringRequest(needed_room=first)


# Edits of every cut's arrays' reach of a first request, each case's name,
# its entry and the reach: on track-sky130A, whose cuts have no array of
# their own, so that each cut is a cluster of its own, 1 nm below 0, which
# halves to 1 nm below 0, where NumPy's filter of no size raised and the
# Rust's halving to 0 drew, 5 nm below 0, where NumPy's filter raised and
# the Rust's raster panicked, each refused where the closing grows its cuts
# by it (`array_rule._closing`), and 1 nm, which halves to 0 and draws; and
# on the square, whose arrays need more cuts than a reach below 0 joins, 1
# nm below 0, which closes nothing and decides.
REACHES = (
    ("track-sky130A-reach-below-0", "track-sky130A", -1),
    ("track-sky130A-reach-5-below-0", "track-sky130A", -5),
    ("track-sky130A-reach-1", "track-sky130A", 1),
    ("square-reach-below-0", "square", -1),
)

# Edits of every cut's arrays' reach of the square's drawing request, by the
# cut's size: its reach less its size, which leaves the cells in which the
# arrays' rule finds cuts within the reach 0 nm across, where the Python
# divided by zero, refused (`array_rule._within`); and a nm less, which
# draws.
REACHES_OF_SIZE = (
    ("square-reach-less-size", 0),
    ("square-reach-less-size-1", -1),
)

# gf180mcuD's m2 least spacing at the most whose drawn space, relaxed by its
# 10%, the rules compute in 64 bits, and a nm past it, where they raised
# OverflowError, refused as the reading reads the spacings
# (`spacings._relaxed_held`).
_HELD_SPACE = (2**63 - 1 - 99) // 10
SPACES_DRAWN = (
    ("square-space-held", _HELD_SPACE),
    ("square-space-past", _HELD_SPACE + 1),
)


def _reaches(paths: list[str]) -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The corpus's first requests with the arrays' reaches of `REACHES`,
    the square's drawing request with those of `REACHES_OF_SIZE`, and its
    first request with m2's least spacing of `SPACES_DRAWN`."""
    for name, entry, reach in REACHES:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(_entry(paths, entry).requests[0])
        for cut in message.first.rules.layout.cuts:
            cut.array_reach_nm = reach
        yield f"{name}.0", message
    for name, less in REACHES_OF_SIZE:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(_entry(paths, "square").requests[1])
        for cut in _grid_of(message).layout.cuts:
            cut.array_reach_nm = -cut.size_nm + less
        yield f"{name}.1", message
    for name, space in SPACES_DRAWN:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(_entry(paths, "square").requests[0])
        (m2,) = (x for x in message.first.rules.layout.layers if x.name == "m2")
        m2.min_space_nm = space
        yield f"{name}.0", message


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
        *_drawable(corpus),
        *_edges(corpus),
        *_grids(corpus),
        *_rules_first(corpus),
        *_reaches(corpus),
    )
    lines = [_line(name, m, GUARDED.get(name)) for name, m in made]
    Path(out).write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main(sys.argv[1:])
