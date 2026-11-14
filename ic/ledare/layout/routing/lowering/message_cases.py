"""Write the lowering's messages with what the Python's decoding says of each
(message_cases.proto), for the crate `messages`' tests: testdata/
drawing.txtpb's drawing request, testdata/rows.txtpb's rows, and
room_request.txtpb's, room.txtpb's, drawn.txtpb's and failure.txtpb's
room's request, room, drawing's result and failure, as written and as each
edit of message_edits.py leaves them, each with the refusal of messages.py's
`request_of_message` of its first request and `drawing_of_message` of it
whole, of rows_messages.py's `rows_of_message`, or of messages.py's
`room_request_of_message`, `room_of_message`, `drawn_of_message` and
`error_of_message`, and where it takes the message, the value that it gives
(a failure by its class and its fields, not its text),
described: a line of each field, each item of a sequence and each entry of
a mapping in its order, a set's members sorted, each value as Python's repr
writes it but a descriptor's, a module's, a graph's and an order's message,
which are copies, by a SHA-256 of their bytes; and of a decision, a room's
request's conflict, a room, a drawing's result and a failure that it takes,
the bytes of its message again (`message_of`, `failure_of`), which the
Rust's encoding is held to.

Usage: message_cases <drawing.txtpb> <rows.txtpb> <room_request.txtpb>
    <room.txtpb> <drawn.txtpb> <failure.txtpb> <out.binpb>"""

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
from ic.ledare.layout.routing.lowering.failures import (
    Corner,
    Lacking,
    Unfilled,
)
from ic.ledare.layout.routing.lowering.metric import (
    BoxDependent,
    Conflict,
    ConstraintError,
    Room,
    Unanchored,
)
from ic.ledare.layout.routing.lowering.request import Drawing, Request, RoomRequest
from ic.ledare.layout.routing.lowering.results import (
    Clusters,
    CutChoice,
    Decision,
    Discovery,
    Drawn,
    Unproven,
)
from ic.ledare.layout.routing.lowering.rows import Contact, Object, Rows
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.rows import placed_pb2


def main(argv: list[str]) -> None:
    *paths, out = argv
    texts = []
    for path in paths:
        with open(path) as f:
            texts.append(f.read())
    drawing, rows, room_request, room, drawn, failure = texts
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
        case.decision_encoded = _encoded(
            lambda: messages.decision_of_message(message.decision), messages.message_of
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
    for name, edit in [
        *message_edits.room_request_taken(),
        *((words, edit) for edit, words in message_edits.room_request_refused()),
    ]:
        given = text_format.Parse(room_request, lowering_pb2.RoomRequest())
        edit(given)
        case = cases.room_requests.add(name=name)
        case.room_request.CopyFrom(given)
        case.refused, case.described = _outcome(
            lambda: messages.room_request_of_message(given), _room_request
        )
        case.conflict_encoded = _encoded(
            lambda: messages.room_request_of_message(given).conflict,
            messages.message_of,
        )
    for name, edit in [
        *message_edits.room_taken(),
        *((words, edit) for edit, words in message_edits.room_refused()),
    ]:
        found = text_format.Parse(room, lowering_pb2.Room())
        edit(found)
        case = cases.rooms.add(name=name)
        case.room.CopyFrom(found)
        case.refused, case.described = _outcome(
            lambda: messages.room_of_message(found), _room
        )
        case.encoded = _encoded(
            lambda: messages.room_of_message(found), messages.message_of
        )
    for name, edit in [
        *message_edits.drawn_taken(),
        *((words, edit) for edit, words in message_edits.drawn_refused()),
    ]:
        result = text_format.Parse(drawn, lowering_pb2.Drawn())
        edit(result)
        case = cases.drawns.add(name=name)
        case.drawn.CopyFrom(result)
        case.refused, case.described = _outcome(
            lambda: messages.drawn_of_message(result), _drawn
        )
        case.encoded = _encoded(
            lambda: messages.drawn_of_message(result), messages.message_of
        )
    for name, edit in [
        *message_edits.failure_taken(),
        *((words, edit) for edit, words in message_edits.failure_refused()),
    ]:
        failed = text_format.Parse(failure, lowering_pb2.Failure())
        edit(failed)
        case = cases.failures.add(name=name)
        case.failure.CopyFrom(failed)
        case.refused, case.described = _outcome(
            lambda: messages.error_of_message(failed), _failure
        )
        case.encoded = _encoded(
            lambda: messages.error_of_message(failed), messages.failure_of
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


def _encoded[T](decode: Callable[[], T], encode: Callable[[T], Message]) -> bytes:
    """The bytes of the message that ``encode`` gives of what ``decode``
    gives, as the program writes them; empty where ``decode`` refuses."""
    try:
        value = decode()
    except ValueError:
        return b""
    return encode(value).SerializeToString()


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
    yield from (f"discovery.{line}" for line in _discovery(d.discovery))


def _discovery(discovery: Discovery) -> Iterable[str]:
    for group in discovery.groups:
        yield f"group {group!r}"
    for found in discovery.passes:
        yield "pass"
        if found.clusters is None:
            yield "pass.clusters None"
        else:
            clusters = _clusters(found.clusters)
            yield from (f"pass.clusters.{line}" for line in clusters)
        if found.candidates is None:
            yield "pass.candidates None"
            continue
        forced, pairs = found.candidates
        for o in forced:
            yield f"pass.candidates.forced {_order(o)}"
        for relations in pairs:
            yield "pass.candidates.pair"
            for o in relations:
                yield f"pass.candidates.pair.relation {_order(o)}"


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


def _room_request(r: RoomRequest) -> Iterable[str]:
    yield from (f"request.{line}" for line in _request(r.request))
    yield from (f"conflict.{line}" for line in _conflict(r.conflict))
    for o in r.orders:
        yield f"order {_order(o)}"
    yield from sorted(f"crossing {c!r}" for c in r.crossings)


def _conflict(c: Conflict) -> Iterable[str]:
    for r in c.rows:
        yield (
            f"row {r.terms!r} {r.lower} {r.upper!r} {r.reason!r} {r.names!r} "
            f"{r.unit!r} {r.source!r}"
        )
    yield f"grid {c.grid}"
    yield f"factors {c.factors!r}"
    yield f"of {c.of}"
    yield f"stopped {c.stopped!r}"
    yield f"off_grid {c.off_grid}"
    yield f"chooses {c.chooses}"


def _room(r: Room) -> Iterable[str]:
    if r.gaps is None:
        yield "gaps None"
    else:
        for g in r.gaps:
            yield (
                f"gap {g.upper!r} {g.lower!r} {g.placed} {g.least} {g.free} {g.frame!r}"
            )
    yield f"of {r.of!r}"
    if r.conflict is None:
        yield "conflict None"
    else:
        yield from (f"conflict.{line}" for line in _conflict(r.conflict))
    for g in r.frames:
        yield f"frame {g.left!r} {g.right!r} {g.placed} {g.least} {g.free}"
    yield f"framed {r.framed}"
    u = r.undetermined
    yield f"undetermined {'None' if u is None else repr(u.names)}"
    yield f"widens {r.widens}"


def _failure(error: ValueError) -> Iterable[str]:
    yield f"class {type(error).__name__}"
    if isinstance(error, ConstraintError):
        yield f"held {error.kind!r}"
        if error.conflict is None:
            yield "conflict None"
        else:
            yield from (f"conflict.{line}" for line in _conflict(error.conflict))
        yield f"reason {error.reason!r}"
        yield f"lead {error.lead!r}"
        yield f"notes {error.notes!r}"
        for o in error.orders:
            yield f"order {_order(o)}"
        if error.crossings is None:
            yield "crossings None"
        else:
            yield from sorted(f"crossing {c!r}" for c in error.crossings)
    elif isinstance(error, Unanchored):
        yield f"names {error.names!r}"
        yield f"points {error.points!r}"
    elif isinstance(error, BoxDependent):
        yield f"names {error.names!r}"
    elif isinstance(error, Unproven):
        yield f"lacking {_lacking(error.lacking)}"
        for k in error.lacks:
            yield (
                f"lack {k.first!r} {k.first_layer!r} {k.second!r} "
                f"{k.second_layer!r} {k.first_fill!r} {k.second_fill!r}"
            )
        yield f"others {error.others}"
    else:
        yield f"text {str(error)!r}"


def _lacking(lacking: Lacking) -> str:
    if isinstance(lacking, Corner):
        c = lacking
        return (
            f"corner {c.first!r} {c.second!r} {c.layer!r} {c.net!r} {c.distance} "
            f"{c.kind!r} {c.figure}"
        )
    if isinstance(lacking, Unfilled):
        u = lacking
        return (
            f"unfilled {u.first!r} {u.first_net!r} {u.second!r} {u.second_net!r} "
            f"{u.layer!r} {u.gap} {u.space} {u.fill} {u.across!r} {u.least}"
        )
    s = lacking
    return (
        f"unseparated {s.first!r} {s.first_layer!r} {s.first_net!r} {s.second!r} "
        f"{s.second_layer!r} {s.second_net!r} {s.by!r} {s.gap} {s.statement!r} "
        f"{s.one_net}"
    )


def _drawn(d: Drawn) -> Iterable[str]:
    for name, x, y in d.points:
        yield f"point {name!r} {x} {y}"
    for owner, s in d.shapes:
        yield f"shape {owner!r} {s!r}"
    yield f"constraints {d.constraints}"
    for name, segments in d.runs:
        yield f"run {name!r} {segments!r}"
    for b in d.access_bounds:
        yield f"access_bound {b.access!r} {b.obstacle!r} {b.side!r} {b.limit}"
    for o in d.orders:
        yield f"order {_order(o)}"
    for net, s in d.pins:
        yield f"pin {net!r} {s!r}"
    for segment, side, s in d.to_edges:
        yield f"to_edge {segment!r} {side!r} {s!r}"
    for side, s in d.meeting:
        yield f"meeting {side!r} {s!r}"
    for s in d.kept:
        yield f"kept {s}"
    for choice, why in d.cuts_kept:
        yield f"cut_kept {choice!r} {why!r}"
    for via, way in d.cuts_chosen:
        yield f"cut_chosen {via!r} {way!r}"
    for o in d.orders_chosen:
        yield f"order_chosen {o}"
    yield f"vias_found {sorted(d.vias_found)!r}"
    for c in d.named_cuts:
        yield f"named_cut {c.via!r} {c.cut!r}"
    for o in d.orders_found:
        yield f"order_found {o}"
    yield from (f"discovery.{line}" for line in _discovery(d.discovery))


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
