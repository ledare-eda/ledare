"""Write the lowering's messages with what the Python's decoding says of each
(message_cases.proto), for the crate `messages`' tests: testdata/
drawing.txtpb's drawing request and testdata/rows.txtpb's rows, as written
and as each edit of message_edits.py leaves them, each with the refusal of
messages.py's `request_of_message` of its first request and
`drawing_of_message` of it whole, or of rows_messages.py's
`rows_of_message`, and where it takes the message, the value that it gives,
described: a line of each field, each item of a sequence and each entry of
a mapping in its order, a set's members sorted, each value as Python's repr
writes it but a descriptor's, a module's, a graph's and an order's message,
which are copies, by a SHA-256 of their bytes.

Usage: message_cases <drawing.txtpb> <rows.txtpb> <out.binpb>"""

from __future__ import annotations

import hashlib
import sys
from collections.abc import Callable, Iterable

from google.protobuf import text_format
from google.protobuf.message import Message

from ic.ledare.layout.routing import graph_messages
from ic.ledare.layout.routing.lowering import (
    lowering_pb2,
    message_cases_pb2,
    message_edits,
    messages,
    rows_messages,
)
from ic.ledare.layout.routing.lowering.request import Drawing, Request
from ic.ledare.layout.routing.lowering.results import Clusters, CutChoice, Decision
from ic.ledare.layout.routing.lowering.rows import Contact, Object, Rows
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.rows import placed_pb2


def main(argv: list[str]) -> None:
    drawing_path, rows_path, out = argv
    with open(drawing_path) as f:
        drawing = f.read()
    with open(rows_path) as f:
        rows = f.read()
    cases = message_cases_pb2.MessageCases()
    edits: list[tuple[str, message_edits.Edit]] = [
        (words, edit)
        for edit, words in message_edits.refused("drawing.first", "drawing.decision")
    ]
    for name, edit in [*message_edits.taken(), *edits]:
        message = text_format.Parse(drawing, lowering_pb2.Drawing())
        edit(message)
        case = cases.drawings.add(name=name)
        case.drawing.CopyFrom(message)
        case.request_refused, case.request_described = _outcome(
            lambda: messages.request_of_message(message.first), _request
        )
        case.refused, case.described = _outcome(
            lambda: messages.drawing_of_message(message), _drawing
        )
    rows_edits: list[tuple[str, message_edits.RowsEdit]] = [
        ("as written", lambda m: None),
        *((name, edit) for name, edit, _ in message_edits.rows_refused()),
    ]
    for name, edit in rows_edits:
        written = text_format.Parse(rows, placed_pb2.Rows())
        edit(written)
        case = cases.rows.add(name=name)
        case.rows.CopyFrom(written)
        case.refused, case.described = _outcome(
            lambda: rows_messages.rows_of_message(written), _rows
        )
    with open(out, "wb") as f:
        f.write(cases.SerializeToString(deterministic=True))


def _outcome[T](
    decode: Callable[[], T], describe: Callable[[T], Iterable[str]]
) -> tuple[str, str]:
    """The refusal of ``decode``, or "" and what it gives, described."""
    try:
        value = decode()
    except ValueError as error:
        return str(error), ""
    return "", "".join(f"{line}\n" for line in describe(value))


def _digest(message: Message) -> str:
    return hashlib.sha256(message.SerializeToString(deterministic=True)).hexdigest()


def _drawing(d: Drawing) -> Iterable[str]:
    yield from (f"first.{line}" for line in _request(d.first))
    yield from (f"decision.{line}" for line in _decision(d.decision))
    yield from (f"native_rows.{line}" for line in _rows(d.native_rows))
    for s in d.shapes:
        yield f"shape {s!r}"
    yield f"extent {d.extent!r}"


def _decision(d: Decision) -> Iterable[str]:
    for choice, option in d.chosen.items():
        yield f"chosen {choice!r} {option}"
    for variable, value in d.offsets.items():
        yield f"offset {variable!r} {value}"
    yield f"gaps {d.gaps!r}"
    for o in d.orders:
        yield f"order {_order(o)}"
    yield f"apart {d.apart!r}"
    yield from (f"clusters.{line}" for line in _clusters(d.clusters))
    yield from sorted(f"crossing {c!r}" for c in d.crossings)
    for c in d.choices:
        yield f"choice {_choice(c)}"
    for via, cuts in d.targets.items():
        yield f"target {via!r} {sorted(cuts)!r}"
    yield f"stated {sorted(d.stated)!r}"
    for group in d.discovery.groups:
        yield f"discovery.group {group!r}"
    for found in d.discovery.passes:
        yield "discovery.pass"
        if found.clusters is None:
            yield "discovery.pass.clusters None"
        else:
            clusters = _clusters(found.clusters)
            yield from (f"discovery.pass.clusters.{line}" for line in clusters)
        if found.candidates is None:
            yield "discovery.pass.candidates None"
            continue
        forced, pairs = found.candidates
        for o in forced:
            yield f"discovery.pass.candidates.forced {_order(o)}"
        for relations in pairs:
            yield "discovery.pass.candidates.pair"
            for o in relations:
                yield f"discovery.pass.candidates.pair.relation {_order(o)}"


def _clusters(c: Clusters) -> Iterable[str]:
    yield from sorted(f"pair {layer!r} {sorted(vias)!r}" for layer, vias in c.pairs)
    for layer, (space, past) in c.gaps.items():
        yield f"gap {layer!r} {space} {past}"
    yield from sorted(f"tight {via!r} {layer!r}" for via, layer in c.tight)
    for (via, layer), b in c.before.items():
        yield f"before {via!r} {layer!r} {sorted(b.holders)!r} {b.crowded}"


def _choice(c: CutChoice) -> str:
    members = [(via, sorted(cuts)) for via, cuts in c.members]
    options = [list(o) for o in c.options]
    left_out = [w for w in ("x", "y", None) if w in c.left_out]
    return (
        f"{c.name!r} {members!r} {options!r} {c.axis!r} {c.line!r} {left_out!r} "
        f"{c.free!r}"
    )


def _order(o: SpatialOrder) -> str:
    return _digest(graph_messages.order_message(o))


def _request(r: Request) -> Iterable[str]:
    circuit, placed = r.circuit, r.placed
    yield f"rules {_digest(r.rules)}"
    yield f"circuit.name {circuit.name!r}"
    yield f"circuit.module {_digest(circuit.module)}"
    for port, edge in circuit.edges.items():
        yield f"circuit.edge {port!r} {edge!r}"
    for s in r.stated:
        yield f"stated {s}"
    for s in placed.shapes:
        yield f"placed.shape {s!r}"
    yield f"placed.extent {placed.extent!r}"
    for edge in sorted(placed.abutting):
        yield f"placed.abutting {edge!r}"
    for port, at in placed.pin_positions.items():
        yield f"placed.pin_position {port!r} {at}"
    yield from sorted(
        f"placed.matched_terminal {s!r}" for s in placed.matched_terminals
    )
    yield f"placed.frozen {placed.frozen}"
    if placed.native_rows is None:
        yield "placed.native_rows None"
    else:
        yield from (f"placed.native_rows.{line}" for line in _rows(placed.native_rows))
    yield f"graph {_digest(graph_messages.message_of(r.graph))}"
    for name, s in r.pins.items():
        yield f"pin {name!r} {s!r}"
    if r.objects is None:
        yield "objects None"
    else:
        for name, o in r.objects.items():
            yield f"object {name!r} {_object(o)}"
    yield f"widen {r.widen}"
    yield f"completion {r.completion!r}"


def _rows(rows: Rows) -> Iterable[str]:
    for r in rows.rows:
        yield f"row {r.name!r} {r.offset} {r.envelope!r} {r.frame!r} {r.clearance}"
        yield f"row.rail {_contact(r.rail) if r.rail is not None else None}"
        for c in r.contacts:
            yield f"row.contact {_contact(c)}"
    for f in rows.frames:
        yield f"frame {f.name!r} {f.rows!r} {f.offset} {f.envelope!r} {f.extent!r}"
        for s in f.shapes:
            yield f"frame.shape {s!r}"
    for name, s in rows.pins.items():
        yield f"pin {name!r} {s!r}"
    for name, o in rows.objects.items():
        yield f"object {name!r} {_object(o)}"
    for name, row in rows.anchors.items():
        yield f"anchor {name!r} {row!r}"
    for s, row in rows.owners.items():
        yield f"owner {s!r} {row!r}"
    for s, edges in rows.edges.items():
        yield f"edges {s!r} {edges!r}"
    for reach in rows.reaches:
        yield f"reach {reach!r}"
    for stepped in rows.stepped:
        yield f"stepped {stepped.row!r}"
        for step in stepped.steps:
            yield f"stepped.step {step.limit} {step.reach!r}"
            for apart in step.apart:
                yield f"stepped.step.apart {apart!r}"
    yield f"least {rows.least!r}"
    yield f"stated {rows.stated!r}"
    yield f"frame_gaps {rows.frame_gaps!r}"
    yield f"align {rows.align!r}"
    for s in rows.shapes:
        yield f"shape {s!r}"


def _contact(c: Contact) -> str:
    return f"{c.name!r} {c.shape!r} {c.region!r} {c.kind!r} {c.up!r} {c.matched}"


def _object(o: Object) -> str:
    return f"{o.rect!r} {o.layers!r} {dict(o.spaces)!r} {o.row!r} {o.role!r} {o.net!r}"


if __name__ == "__main__":
    main(sys.argv[1:])
