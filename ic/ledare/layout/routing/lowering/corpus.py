"""The curated corpus's entries without the PDK's descriptors, and whole
again (lowering_corpus.proto). A checked-in entry holds each request's
rules (`Request.rules`, the PDK's descriptor, its nested requests' too) as
the descriptor's name alone, which names the tree's descriptor of that name:
`stripped` takes them out where they are the tree's, and `whole` puts them
back from the descriptors that it is given. As a program, it is a build step
of the lowering's package (`:corpus_whole`), which writes each entry whole,
so that the corpus's test, and the Rust's suite after it, read each request
as the program does. It refuses rules that hold anything but a name, and a
name that no given descriptor has.

It holds the curated corpus's cases too (`CURATED`), which the recorder
records and the corpus's test reads: each the requests of a test of
Ledare's or of a picture fixture, and the results that it is there for,
by their kinds (`outcome`), which the test holds each entry to, so that an
entry that a re-recording or an edit of a PDK's rules moves off its path
fails."""

from __future__ import annotations

import argparse
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from ic.ledare.layout.routing.lowering import lowering_corpus_pb2, lowering_pb2
from ic.ledare.pdk import pdk_pb2

_LOWERING = "ic.ledare.layout.routing.lowering"
_PICTURES = "ic.ledare.layout.routing.pictures"


@dataclass(frozen=True)
class Case:
    """A case of the curated corpus, by its name: a test of Ledare's, by its
    id, run in the recorder's process; or a picture fixture (family, name),
    drawn on a PDK. ``take`` keeps some of the requests that it makes, each
    once, by their places, all where empty; ``results`` is the kind of the
    result of each request kept, the path that it is there for
    (`outcome`)."""

    name: str
    test: str = ""
    fixture: tuple[str, str] = ("", "")
    pdk: str = "gf180mcuD"
    take: tuple[int, ...] = ()
    results: tuple[str, ...] = ()


def _test(module: str, case: str, package: str = _LOWERING) -> str:
    return f"{package}.{module}.{case}"


# One case for each path of the program that a small request of Ledare's
# own reaches, far from the solve's budget, without a patch that decides
# its result: a first request that draws; one that decides, and its drawing,
# with stated vias, frames side by side, a matched band's crossings and the
# arrays' selection; the completion's rule reversed; on sky130A; failures:
# a conflict whose room has no gaps, one whose room is none, coordinates
# that nothing anchors, the proof's lacks, and a refusal; a failed
# lowering's room with its gaps; the room that a request needs, which on
# rows pinned has none, and none on no rows. Of a test that lowers others too, its case's
# requests alone (`take`). Values that the box decides, a work limit and a
# fault are reached by no small request, nor a room of frames side by side,
# a lack from a MIM plate or a corner by one small enough for the corpus's
# most; results_messages_test and lower_test cover them.
CURATED = (
    Case(
        "rows-pinned",
        _test(
            "requests_test",
            "RequestsTest.test_rows_that_the_solve_leaves_are_drawn_by_the_first_request",
        ),
        take=(1,),
        results=("drawn",),
    ),
    Case(
        "vias-stated",
        _test(
            "requests_test",
            "RequestsTest.test_a_decision_with_stated_vias_draws_the_rows_cell",
        ),
        results=("decision", "drawn"),
    ),
    Case(
        "frames",
        _test(
            "requests_test",
            "RequestsTest.test_a_decision_built_again_draws_the_frames_cell",
        ),
        results=("decision", "drawn"),
    ),
    Case(
        "matched-band",
        _test(
            "requests_test",
            "RequestsTest.test_a_decision_with_crossings_draws_the_pairs_cell",
        ),
        results=("decision", "drawn"),
    ),
    Case(
        "track-reversed",
        _test(
            "requests_test",
            "RequestsTest.test_the_completion_takes_the_rule_that_the_request_names",
        ),
        take=(1,),
        results=("drawn",),
    ),
    Case(
        "square",
        fixture=("widths", "square_small"),
        results=("decision:selection", "drawn"),
    ),
    Case(
        "track-sky130A",
        fixture=("landings", "track"),
        pdk="sky130A",
        results=("drawn",),
    ),
    Case(
        "no-gaps-would-do",
        _test(
            "room_test",
            "RoomTest.test_where_no_gaps_would_do_the_error_says_so",
            _PICTURES,
        ),
        results=("conflict", "room:conflict"),
    ),
    Case(
        "row-named-y",
        _test(
            "room_of_test",
            "RowNamedYTest.test_a_row_named_y_is_no_coordinate_to_the_room",
        ),
        take=(1, 3),
        results=("conflict", "no_room"),
    ),
    Case(
        "unanchored",
        _test(
            "edges_test",
            "LoweringTest.test_a_run_that_ends_at_a_port_alone_needs_something_to_place_it",
            _PICTURES,
        ),
        take=(0,),
        results=("unanchored",),
    ),
    Case(
        "unfilled",
        _test(
            "own_net_test",
            "ProofTest.test_a_fill_beside_the_piece_carries_its_joints_no_further",
        ),
        results=("unproven:unfilled",),
    ),
    Case(
        "unseparated",
        _test(
            "completion_test",
            "UnheldTest.test_no_order_keeps_apart_a_shape_that_no_object_holds",
        ),
        take=(0,),
        results=("unproven:unseparated",),
    ),
    Case(
        "refused",
        _test(
            "results_messages_test",
            "FailureMessagesTest.test_a_refusal_of_the_lowerings_is_raised_again",
        ),
        results=("refused:request",),
    ),
    Case(
        "needed-room",
        _test(
            "lower_test", "LowerTest.test_a_failure_its_room_and_the_room_that_it_needs"
        ),
        take=(1, 2, 3),
        results=("room:gaps", "room:conflict", "no_room"),
    ),
)


def outcome(result: lowering_pb2.Result) -> str:
    """The kind of ``result``, the path that a request reaches: drawn, a
    decision (`decision:selection` where a pass selects for the arrays'
    rule), a room (`room:gaps` where it has gaps, `room:conflict` where it
    has a conflict instead), none (`no_room`), or the failure's kind, an
    unproven's by its lacking and a refusal's by its kind
    (`unproven:corner`, `refused:request`)."""
    which = result.WhichOneof("result")
    if which == "decision":
        passes = result.decision.discovery.passes
        selected = any(p.clusters.pairs for p in passes)
        return "decision:selection" if selected else "decision"
    if which == "room":
        if result.room.HasField("gaps"):
            return "room:gaps"
        return "room:conflict" if result.room.HasField("conflict") else "room"
    if which == "failure":
        failure = result.failure
        kind = failure.WhichOneof("failure")
        if kind == "unproven":
            return f"unproven:{failure.unproven.WhichOneof('lacking')}"
        if kind == "refused":
            name = lowering_pb2.Refused.Kind.Name(failure.refused.kind)
            return f"refused:{name.lower()}"
        if kind == "invalid":
            name = lowering_pb2.Invalid.Kind.Name(failure.invalid.kind)
            return f"invalid:{name.lower()}"
        return str(kind)
    return str(which)


def requests_of(request: lowering_pb2.LoweringRequest) -> list[lowering_pb2.Request]:
    """The first requests that ``request`` holds: itself, or the one that a
    drawing request or a room's request holds."""
    which = request.WhichOneof("request")
    if which == "first":
        return [request.first]
    if which == "drawing":
        return [request.drawing.first]
    if which == "room":
        return [request.room.request]
    if which == "needed_room":
        return [request.needed_room]
    return []


def named(rules: pdk_pb2.Pdk, where: str) -> str:
    """The name that ``rules`` holds, where they hold nothing else, its
    fields that the descriptor's message doesn't know among them, which
    `ListFields` leaves out: a ValueError, naming ``where``, else."""
    held = [f.name for f, _ in rules.ListFields()]
    if held != ["name"]:
        raise ValueError(f"{where}: its rules hold {held}, not a name alone")
    if rules.SerializeToString() != pdk_pb2.Pdk(name=rules.name).SerializeToString():
        raise ValueError(
            f"{where}: its rules hold fields that the descriptor's message "
            "doesn't know, not a name alone"
        )
    return rules.name


def stripped(
    entry: lowering_corpus_pb2.CorpusEntry, tree: Mapping[str, pdk_pb2.Pdk]
) -> lowering_corpus_pb2.CorpusEntry:
    """``entry`` with each request's rules its descriptor's name alone,
    where they are, byte for byte, ``tree``'s descriptor of that name: a
    ValueError, naming the request, where they aren't, as where a test
    edits a descriptor."""
    out = lowering_corpus_pb2.CorpusEntry()
    out.CopyFrom(entry)
    for i, request in enumerate(out.requests):
        for first in requests_of(request):
            name = first.rules.name
            if (
                name not in tree
                or first.rules.SerializeToString() != tree[name].SerializeToString()
            ):
                raise ValueError(
                    f"{entry.name}: request {i}'s rules aren't the tree's "
                    f"descriptor {name!r}"
                )
            first.rules.Clear()
            first.rules.name = name
    return out


def whole(
    entry: lowering_corpus_pb2.CorpusEntry, descriptors: Mapping[str, pdk_pb2.Pdk]
) -> lowering_corpus_pb2.CorpusEntry:
    """``entry`` with each request's rules, a name, the descriptor of that
    name among ``descriptors``: a ValueError where they hold more than a
    name, or a name that none has."""
    out = lowering_corpus_pb2.CorpusEntry()
    out.CopyFrom(entry)
    for i, request in enumerate(out.requests):
        for first in requests_of(request):
            name = named(first.rules, f"{entry.name}: request {i}")
            if name not in descriptors:
                raise ValueError(f"{entry.name}: request {i}: no descriptor {name!r}")
            first.rules.CopyFrom(descriptors[name])
    return out


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--descriptors", nargs="+", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--entries", nargs="+", required=True)
    args = parser.parse_args(argv)
    descriptors: dict[str, pdk_pb2.Pdk] = {}
    for path in args.descriptors:
        descriptor = pdk_pb2.Pdk.FromString(Path(path).read_bytes())
        descriptors[descriptor.name] = descriptor
    output = Path(args.output)
    output.mkdir(parents=True, exist_ok=True)
    for path in map(Path, args.entries):
        entry = lowering_corpus_pb2.CorpusEntry.FromString(path.read_bytes())
        try:
            filled = whole(entry, descriptors)
        except ValueError as error:
            print(f"corpus_whole: {path}: {error}", file=sys.stderr)
            return 1
        (output / path.name).write_bytes(filled.SerializeToString())
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
