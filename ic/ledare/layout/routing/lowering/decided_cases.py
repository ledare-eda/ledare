"""Write what the Python's lowering gives of first and drawing requests,
stopped where the Rust of the port stops, a drawing's cuts (`contact_cuts`,
step 8), which the crate `passes`' tests hold the Rust's to (passes_tests.rs's
`each_decided_or_drawn_case_is_the_pythons`): the curated corpus's first and
drawing requests, and those of a few of the lowering's tests, each made as
the test makes it, run in this process with the lowering's requests recorded
(recording.py), as the recorder of the full recording runs them. The tests'
are those whose decide or draw pass reaches what the corpus's don't: the
pads that a room brings near other shapes and their sides, a via of a single
cut beside an array's, the fills beside a run, and cuts drawn before the
routing beside an array's. And requests built by hand from the corpus's:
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
an edit that it takes, either side of the refusal's boundary (`_kept_off`).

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
from ic.ledare.layout.routing import graph_pb2
from ic.ledare.layout.routing.lowering import (
    assembly,
    lower,
    lowering_corpus_pb2,
    lowering_pb2,
    recording,
    trace_pb2,
    tracing,
)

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
    it, stopped where the Rust stops, with its trace's events."""
    saved = assembly.contact_cuts
    setattr(assembly, "contact_cuts", _stopped)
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
        setattr(assembly, "contact_cuts", saved)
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


def _tests() -> Iterator[tuple[str, lowering_pb2.LoweringRequest]]:
    """The requests that each of `TESTS` makes, at the places that it keeps,
    each named for its test and its place."""
    for test, places in TESTS:
        suite = unittest.defaultTestLoader.loadTestsFromName(f"{_LOWERING}.{test}")
        result = unittest.TestResult()
        with recording.recording() as kept:
            suite.run(result)
        assert result.wasSuccessful(), (test, result.errors, result.failures)
        for n in places:
            yield f"{test.split('.')[0]}.{n}", kept[n]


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
    )
    lines = [_line(name, m) for name, m in made]
    Path(out).write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main(sys.argv[1:])
