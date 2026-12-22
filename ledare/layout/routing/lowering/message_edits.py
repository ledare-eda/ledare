# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Edits of the lowering's hand-written messages, testdata/rows.txtpb's
rows, room.txtpb's room, drawn.txtpb's drawing's result and failure.txtpb's
failure, that their decoding refuses, each with words of its refusal, or
takes: rows_messages_test and results_messages_test hold Python's decoding
to them (rows_messages.py, messages.py). The refusals name the field and
come in the decoding's order: a message left unset that a record requires,
an enum UNSPECIFIED or unknown, a key or a member that comes twice, a
rectangle unset or empty and a shape's source unknown, and after the field
that holds it what the statements', the graph's and the rows' own
conversions refuse, and what the lowering would read wrongly or fail on. Of
two refusals, the first that the decoding meets is the one that it makes;
some edits make two to show which."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from ledare.layout import cell_pb2, statements_pb2
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.rows import placed_pb2

RowsEdit = Callable[[placed_pb2.Rows], object]


def _number(number: int) -> Any:
    """An enum's number, as a repeated enum field takes it, whatever value
    its type names."""
    return number


def rows_refused() -> list[tuple[str, RowsEdit, str]]:
    """Edits of the written rows that no rows give, each with words of its
    refusal: a gap, an alignment, a contact's kind, an object's role or a
    shape's source of no value, a contact upright that is no rail or is a
    tap row's rail, a shape's
    index outside ``shapes``, a name or a shape that a mapping holds twice,
    an object that stands for no layer but lists one, and an empty
    rectangle, a record's channel among them."""

    def twice(field: str) -> RowsEdit:
        return lambda m: getattr(m, field).append(getattr(m, field)[0])

    return [
        ("gap", lambda m: m.stated[0].Clear(), "neither nm nor at_least"),
        ("frame gap", lambda m: m.frame_gaps[0].Clear(), "neither nm nor"),
        (
            "gap below 0",
            lambda m: setattr(m.stated[2], "at_least", -1),
            "at_least(-1): a gap is nonnegative integer nanometres",
        ),
        (
            "empty align",
            lambda m: (m.align.Clear(), m.align.SetInParent()),
            "align is set, but is neither",
        ),
        (
            "unspecified side",
            lambda m: setattr(m.align, "side", placed_pb2.Align.SIDE_UNSPECIFIED),
            "align: side 0 is neither top nor bottom",
        ),
        (
            "unknown side",
            lambda m: setattr(m.align, "side", 4),
            "align: side 4 is neither top nor bottom",
        ),
        (
            "unspecified kind",
            lambda m: setattr(
                m.rows[0].contacts[0], "kind", placed_pb2.Contact.KIND_UNSPECIFIED
            ),
            "contact 'upper.a.sd.0': kind 0 is none of a contact's",
        ),
        (
            "unspecified rail's kind",
            lambda m: setattr(
                m.rows[0].rail, "kind", placed_pb2.Contact.KIND_UNSPECIFIED
            ),
            "contact 'upper.rail': kind 0",
        ),
        (
            "unknown kind",
            lambda m: setattr(m.rows[1].contacts[0], "kind", 8),
            "contact 'cc.C1.a': kind 8 is none of a contact's",
        ),
        (
            "upright terminal",
            lambda m: setattr(m.rows[1].contacts[0], "upright", True),
            "contact 'cc.C1.a': it stands upright, but is no rail",
        ),
        (
            "upright tap rail",
            lambda m: setattr(m.rows[0].rail, "upright", True),
            "contact 'upper.rail': a tap row's rail lies across its row, so it "
            "doesn't stand upright",
        ),
        (
            "unknown role",
            lambda m: setattr(m.objects[0], "role", 9),
            "object 'row.upper': role 9 is none of an object's",
        ),
        (
            "owner past the shapes",
            lambda m: setattr(m.owners[0], "shape", len(m.shapes)),
            "owners: shape 3 of 3 shapes is none of them",
        ),
        (
            "owner before them",
            lambda m: setattr(m.owners[0], "shape", -1),
            "owners: shape -1 of 3",
        ),
        (
            "edges past the shapes",
            lambda m: setattr(m.edges[0], "shape", 7),
            "edges: shape 7 of 3",
        ),
        ("pin twice", twice("pins"), "pins: 'upper.a.sd.0' comes twice"),
        ("object twice", twice("objects"), "objects: 'row.upper' comes twice"),
        ("anchor twice", twice("anchors"), "anchors: 'row.upper' comes twice"),
        ("owner twice", twice("owners"), "owners: Shape"),
        (
            # The owners' two shapes equal but for their sources: the key
            # that comes twice is the second's, with its own.
            "owners of equal shapes",
            lambda m: (
                m.shapes[0].CopyFrom(m.shapes[2]),
                setattr(m.shapes[0], "source", cell_pb2.Shape.GENERATED),
            ),
            "owners: Shape(layer='m1', rect=Rect(x0=-100, y0=300, x1=100, "
            "y1=600), net='a', source=1, relaxed_strip=True) comes twice",
        ),
        ("edges twice", twice("edges"), "edges: Shape"),
        (
            "space twice",
            lambda m: m.objects[0].spaces.append(m.objects[0].spaces[0]),
            "object 'row.upper''s spaces: 'm4' comes twice",
        ),
        (
            "no layers but some",
            lambda m: setattr(m.objects[0], "no_layers", True),
            "object 'row.upper': it stands for no layer, so it lists no layers and "
            "no spaces of its own",
        ),
        (
            "an empty channel of a placed block's group",
            lambda m: m.matched_groups[0].held[1].channels[0].Clear(),
            "matched_groups[0].held[1].channels[0]: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            "an empty channel of a placed cell",
            lambda m: m.placed_channels[0].channels[2].Clear(),
            "placed_channels[0].channels[2]: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            "an empty channel of a finger",
            lambda m: m.fingers.add(device="M1").rect.Clear(),
            "fingers[0]: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            "unknown source",
            lambda m: setattr(m.shapes[0], "source", 99),
            "shapes[0].source: unknown value 99",
        ),
        (
            "unknown source of a frame's shape",
            lambda m: setattr(m.frames[1].shapes[0], "source", 99),
            "frames[1].shapes[0].source: unknown value 99",
        ),
        (
            "unknown source of a pin",
            lambda m: setattr(m.pins[0].shape, "source", -1),
            "pins[0].shape.source: unknown value -1",
        ),
        (
            "unknown source of a contact",
            lambda m: setattr(m.rows[0].contacts[1].shape, "source", 3),
            "rows[0].contacts[1].shape.source: unknown value 3",
        ),
        (
            "unknown source of a rail",
            lambda m: setattr(m.rows[0].rail.shape, "source", 3),
            "rows[0].rail.shape.source: unknown value 3",
        ),
        (
            "empty shape",
            lambda m: setattr(m.shapes[2].rect, "x1", -100),
            "shapes[2].rect: empty rectangle",
        ),
        (
            "unset envelope",
            lambda m: m.rows[1].ClearField("envelope"),
            "rows[1].envelope: empty rectangle",
        ),
        (
            "empty region",
            lambda m: setattr(m.rows[0].contacts[0].region, "y1", 200),
            "rows[0].contacts[0].region: empty rectangle",
        ),
        (
            "empty frame extent",
            lambda m: setattr(m.frames[0].extent, "x0", 700),
            "frames[0].extent: empty rectangle",
        ),
        (
            "empty object",
            lambda m: m.objects[4].ClearField("rect"),
            "objects[4].rect: empty rectangle",
        ),
        (
            # The shapes come first, and the rows before the frames.
            "an empty shape and an unset envelope",
            lambda m: (
                m.rows[1].ClearField("envelope"),
                setattr(m.shapes[2].rect, "x1", -100),
            ),
            "shapes[2].rect: empty rectangle",
        ),
        (
            "an unset envelope and an empty frame extent",
            lambda m: (
                setattr(m.frames[0].extent, "x0", 700),
                m.rows[1].ClearField("envelope"),
            ),
            "rows[1].envelope: empty rectangle",
        ),
    ]


ConflictEdit = Callable[[lowering_pb2.Room], object]
DrawnEdit = Callable[[lowering_pb2.Drawn], object]


def room_refused() -> list[tuple[ConflictEdit, str]]:
    """Edits of the written room that the way back refuses: what its
    conflict's decoding refuses, after its field."""
    return [
        (
            lambda m: m.conflict.factors.factors.__setitem__(0, "x"),
            "room.conflict.factors.factors[0]: 'x', not an integer in decimal",
        ),
        (
            lambda m: m.conflict.rows[1].edges.__setitem__(1, _number(1)),
            "room.conflict.rows[1].edges: ['', ''], but its terms give ['', 'top']",
        ),
        # Where a text describes its conflict (only when `gaps` is absent),
        # what keeps the text from being written.
        (lambda m: (_unnumbered(m), m.ClearField("gaps")), _UNNUMBERED_REFUSED),
        (
            lambda m: (_past_float(m.conflict), m.ClearField("gaps")),
            "room.conflict.factors: they add up to an excess past a float's "
            "range in um, in which the error's text says it",
        ),
    ]


# A choice's binary without its option's number, which a conflict's text
# reads where a row holds its choice's binaries alone (metric.py's
# `option_number`).
_UNNUMBERED = "$choice.v.x"
_UNNUMBERED_REFUSED = (
    f"room.conflict.rows[0].terms[0].variable: {_UNNUMBERED!r}, a choice's binary "
    "without its option's number, which the error's text reads"
)


def _unnumbered(m: lowering_pb2.Room) -> None:
    """The written room's conflict, its first row a choice's binary without
    its option's number, of no axis, as its name gives."""
    row = m.conflict.rows[0]
    row.terms[0].variable = _UNNUMBERED
    row.axes[0] = lowering_pb2.ConflictRow.AXIS_NONE


def _unwidened(m: lowering_pb2.Room, frames: bool = True) -> None:
    """The written room, its gaps none that it widens, nor its frames'
    unless not ``frames``."""
    for g in m.gaps.gaps:
        g.least = g.placed
    if frames:
        for f in m.frames:
            f.least = f.placed


def _said(conflict: lowering_pb2.Conflict) -> None:
    """``conflict``, which its text says the excess of: neither stopped,
    choosing nor off the grid."""
    conflict.stopped = ""
    conflict.chooses = False
    conflict.off_grid = False


# The least length in nm whose um a float can't hold: `/` rounds the next
# past the largest float, by half its last place, to infinity, and raises.
PAST_FLOAT = 1000 * (2**1024 - 2**970)


def _past_float(conflict: lowering_pb2.Conflict, excess: int = PAST_FLOAT) -> None:
    """``conflict``, said (`_said`), on a grid of 1 nm, its factors' excess
    ``excess``: its first factor times its first row's lower bound, 1, or,
    below 0, its upper bound, 1; its other factors 0."""
    _said(conflict)
    conflict.grid = 1
    row = conflict.rows[0]
    row.lower = 1
    row.upper = 1
    factors = conflict.factors.factors
    factors[0] = str(excess)
    for i in range(1, len(factors)):
        factors[i] = "0"


def room_taken() -> list[tuple[str, ConflictEdit]]:
    """Edits of the written room that the way back takes: gaps unset or
    none, no conflict, every gap that it widens free, and undetermined by
    its box or not at all; and a conflict whose text can't be written where
    no text describes it: undetermined, a gap that widens, or, where frames
    stand side by side, a frame; and an excess one nm short of past a
    float's range."""
    return [
        ("as written", lambda m: None),
        ("undetermined, a choice's binary unnumbered", _unnumbered),
        (
            "determined, a gap that widens, a choice's binary unnumbered",
            lambda m: (_unnumbered(m), m.ClearField("undetermined")),
        ),
        (
            "determined, a frame that widens, a choice's binary unnumbered",
            lambda m: (
                _unnumbered(m),
                _unwidened(m, frames=False),
                m.ClearField("undetermined"),
            ),
        ),
        (
            "determined, no gap that widens, a choice's binary unnumbered",
            lambda m: (_unnumbered(m), _unwidened(m), m.ClearField("undetermined")),
        ),
        (
            "determined, unframed, no gap that widens, a choice's binary unnumbered",
            lambda m: (
                _unnumbered(m),
                _unwidened(m, frames=False),
                m.ClearField("undetermined"),
                setattr(m, "framed", False),
            ),
        ),
        (
            "an excess one nm short of past a float's range",
            lambda m: (_past_float(m.conflict, PAST_FLOAT - 1), m.ClearField("gaps")),
        ),
        ("no gaps", lambda m: m.ClearField("gaps")),
        ("no gaps between rows", lambda m: m.gaps.ClearField("gaps")),
        ("no conflict", lambda m: m.ClearField("conflict")),
        (
            "wider only where the layout lets it widen",
            lambda m: setattr(m.gaps.gaps[0], "free", True),
        ),
        ("box-dependent", lambda m: m.undetermined.ClearField("unanchored")),
        ("determined", lambda m: m.ClearField("undetermined")),
    ]


def drawn_refused() -> list[tuple[DrawnEdit, str]]:
    """Edits of the written drawing's result that the way back refuses, each
    with words of its refusal: its discovery, its objective, its work or its
    choices unset, in that order; a kept statement of another kind, an order
    chosen or found that is no order, and what a statement's own decoding
    refuses; a shape unset or refused; what an access's bound's decoding
    refuses; a side, a way, a pass, a call or a room's mode UNSPECIFIED or
    unknown; a via found twice; what the discovery's decoding refuses; of
    its choices, a room's cut twice, a room's choice twice, after the room
    is read, an order unset or refused as its statement, a side's relation
    UNSPECIFIED or unknown, its via, layer, item and shape twice, after the
    side is read, and a gap's statement unset or refused as the rows' gaps are;
    and of two refusals, the first, the kept statements before every field
    but the presence of the messages that it requires, the choices after
    the work, and the rooms, the orders, the sides, the gaps and the frames'
    gaps in that order."""
    ordered = statements_pb2.Statement(
        ordered=statements_pb2.Ordered(
            first="p", second="q", relation=statements_pb2.Ordered.LEFT_OF
        )
    )
    cleared = statements_pb2.Statement(cleared=statements_pb2.Cleared(rows=["r"]))
    return [
        (lambda m: m.ClearField("discovery"), "drawn.discovery: unset"),
        (lambda m: m.ClearField("objective"), "drawn.objective: unset"),
        (lambda m: m.ClearField("work"), "drawn.work: unset"),
        (
            # The messages that it requires in their order: the discovery,
            # the objective, the work.
            lambda m: (m.ClearField("work"), m.ClearField("objective")),
            "drawn.objective: unset",
        ),
        (
            lambda m: (m.ClearField("work"), m.ClearField("discovery")),
            "drawn.discovery: unset",
        ),
        (
            lambda m: setattr(m.discovery.passes[0], "pass", 0),
            "drawn.discovery.passes[0].pass: unspecified",
        ),
        (
            lambda m: setattr(m.work.passes[1], "pass", 5),
            "drawn.work.passes[1].pass: unknown value 5",
        ),
        (
            lambda m: setattr(m.work.passes[0].spent[0], "call", 0),
            "drawn.work.passes[0].spent[0].call: unspecified",
        ),
        (
            lambda m: m.kept.add().CopyFrom(ordered),
            "drawn.kept[3]: Ordered, not a spacing, a width or a statement of the "
            "same metal",
        ),
        (lambda m: m.kept[1].Clear(), "drawn.kept[1]: statement: its kind is unset"),
        (
            # Every kept statement decoded before any is read for its kind.
            lambda m: (m.kept[0].CopyFrom(ordered), m.kept[2].Clear()),
            "drawn.kept[2]: statement: its kind is unset",
        ),
        (
            lambda m: (m.ClearField("discovery"), m.kept[0].CopyFrom(ordered)),
            "drawn.discovery: unset",
        ),
        (
            lambda m: (m.shapes[0].ClearField("shape"), m.kept[0].CopyFrom(ordered)),
            "drawn.kept[0]: Ordered, not a spacing, a width or a statement of the "
            "same metal",
        ),
        (lambda m: m.shapes[0].ClearField("shape"), "drawn.shapes[0].shape: unset"),
        (
            lambda m: m.shapes[0].shape.ClearField("rect"),
            "drawn.shapes[0].shape.rect: unset",
        ),
        (
            lambda m: setattr(m.shapes[0].shape, "source", 9),
            "drawn.shapes[0].shape.source: unknown value 9",
        ),
        (
            lambda m: m.access_bounds[0].ClearField("obstacle"),
            "drawn.access_bounds[0]: access bound obstacle: unset",
        ),
        (
            lambda m: m.access_bounds[0].obstacle.ClearField("rect"),
            "drawn.access_bounds[0]: access bound obstacle.rect: unset",
        ),
        (
            # Its rectangle comes before its source, unlike a shape's.
            lambda m: (
                setattr(m.access_bounds[0].obstacle, "source", 7),
                setattr(m.access_bounds[0].obstacle.rect, "x1", 0),
            ),
            "drawn.access_bounds[0]: access bound obstacle.rect: empty rectangle "
            "(0, 0)-(0, 0.1) um",
        ),
        (
            lambda m: setattr(m.access_bounds[0].obstacle, "source", 7),
            "drawn.access_bounds[0]: access bound obstacle.source: unknown value 7",
        ),
        (
            lambda m: setattr(m.access_bounds[0], "side", 0),
            "drawn.access_bounds[0]: access bound side: unspecified",
        ),
        (
            lambda m: setattr(m.orders[0], "direction", 0),
            "drawn.orders[0].direction: unspecified",
        ),
        (lambda m: m.pins[0].ClearField("shape"), "drawn.pins[0].shape: unset"),
        (
            lambda m: setattr(m.to_edges[0], "side", 0),
            "drawn.to_edges[0].side: unspecified",
        ),
        (
            # Its side comes before its shape.
            lambda m: (
                m.to_edges[1].ClearField("shape"),
                setattr(m.to_edges[1], "side", 9),
            ),
            "drawn.to_edges[1].side: unknown value 9",
        ),
        (
            lambda m: setattr(m.meeting[0], "side", 9),
            "drawn.meeting[0].side: unknown value 9",
        ),
        (lambda m: m.meeting[0].ClearField("shape"), "drawn.meeting[0].shape: unset"),
        (
            lambda m: m.orders_found.add().CopyFrom(m.kept[0]),
            "drawn.orders_found[1]: Spaced, not an order",
        ),
        (
            lambda m: m.orders_found.add().CopyFrom(cleared),
            "drawn.orders_found[1]: Cleared, not an order",
        ),
        (
            lambda m: m.orders_found.add(
                allow_min_space=cell_pb2.RelaxationStatement(why="as drawn")
            ),
            "drawn.orders_found[1]: AllowMinSpace, not an order",
        ),
        (
            lambda m: m.orders_found[0].Clear(),
            "drawn.orders_found[0]: statement: its kind is unset",
        ),
        (lambda m: m.vias_found.append("u"), "drawn.vias_found: 'u' comes twice"),
        (
            lambda m: m.named_cuts[0].ClearField("cut"),
            "drawn.named_cuts[0].cut: unset",
        ),
        (
            lambda m: setattr(m.named_cuts[0].cut.rect, "y1", 10),
            "drawn.named_cuts[0].cut.rect: empty rectangle (0.01, 0.01)-(0.06, 0.01) "
            "um",
        ),
        (
            lambda m: m.discovery.passes[0].clusters.pairs.add(
                layer="via9", vias=["u", "v"]
            ),
            "drawn.discovery.passes[0].clusters.pairs[0].layer: 'via9', of which "
            "gaps holds none",
        ),
        (
            # The orders found come after the named cuts.
            lambda m: (
                m.orders_found.add().CopyFrom(cleared),
                m.named_cuts[0].ClearField("cut"),
            ),
            "drawn.named_cuts[0].cut: unset",
        ),
        (lambda m: m.ClearField("choices"), "drawn.choices: unset"),
        (
            # The messages that it requires in their order: the work, the
            # choices.
            lambda m: (m.ClearField("choices"), m.ClearField("work")),
            "drawn.work: unset",
        ),
        (
            # Its choices after its work.
            lambda m: (
                setattr(m.choices.rooms[0], "way", 0),
                setattr(m.work.passes[1], "pass", 5),
            ),
            "drawn.work.passes[1].pass: unknown value 5",
        ),
        (
            lambda m: setattr(m.choices.rooms[0], "way", 0),
            "drawn.choices.rooms[0].way: unspecified",
        ),
        (
            lambda m: setattr(m.choices.rooms[1], "mode", 7),
            "drawn.choices.rooms[1].mode: unknown value 7",
        ),
        (
            lambda m: setattr(m.choices.rooms[2], "mode", 0),
            "drawn.choices.rooms[2].mode: unspecified",
        ),
        (
            lambda m: m.choices.rooms[0].vias[0].cuts.append("via1"),
            "drawn.choices.rooms[0].vias[0].cuts: 'via1' comes twice",
        ),
        (
            lambda m: setattr(m.choices.rooms[2], "choice", "u"),
            "drawn.choices.rooms: 'u' comes twice",
        ),
        (
            # A room is read before its name keys it.
            lambda m: (
                setattr(m.choices.rooms[2], "choice", "u"),
                setattr(m.choices.rooms[2], "way", 9),
            ),
            "drawn.choices.rooms[2].way: unknown value 9",
        ),
        (
            lambda m: m.choices.orders[0].ClearField("order"),
            "drawn.choices.orders[0].order: unset",
        ),
        (
            lambda m: setattr(m.choices.orders[1].order, "relation", 0),
            "drawn.choices.orders[1].order: statement.ordered.relation: unspecified",
        ),
        (
            lambda m: setattr(m.choices.sides[0], "relation", 0),
            "drawn.choices.sides[0].relation: unspecified",
        ),
        (
            lambda m: setattr(m.choices.sides[1], "relation", 9),
            "drawn.choices.sides[1].relation: unknown value 9",
        ),
        (
            # Two sides of one via, layer and item, which key a side.
            lambda m: (
                m.choices.sides[1].CopyFrom(m.choices.sides[0]),
                setattr(m.choices.sides[1], "relation", 1),
            ),
            "drawn.choices.sides: ('u', 'm2', 's', None) comes twice",
        ),
        (
            # A side is read before its key keys it.
            lambda m: (
                m.choices.sides[1].CopyFrom(m.choices.sides[0]),
                setattr(m.choices.sides[1], "relation", 9),
            ),
            "drawn.choices.sides[1].relation: unknown value 9",
        ),
        (
            lambda m: m.choices.gaps[0].ClearField("stated"),
            "drawn.choices.gaps[0].stated: unset",
        ),
        (
            lambda m: m.choices.gaps[1].stated.Clear(),
            "drawn.choices.gaps[1].stated: a gap is neither nm nor at_least",
        ),
        (
            lambda m: setattr(m.choices.frame_gaps[0].stated, "at_least", -1),
            "drawn.choices.frame_gaps[0].stated: at_least(-1): a gap is nonnegative "
            "integer nanometres",
        ),
        (
            lambda m: m.choices.frame_gaps[1].ClearField("stated"),
            "drawn.choices.frame_gaps[1].stated: unset",
        ),
        (
            # The rooms, then the orders, then the gaps, then the frames'.
            lambda m: (
                m.choices.frame_gaps[0].ClearField("stated"),
                m.choices.gaps[0].ClearField("stated"),
                m.choices.orders[0].ClearField("order"),
                setattr(m.choices.rooms[1], "way", 0),
            ),
            "drawn.choices.rooms[1].way: unspecified",
        ),
        (
            lambda m: (
                m.choices.frame_gaps[0].ClearField("stated"),
                m.choices.gaps[0].ClearField("stated"),
                setattr(m.choices.sides[0], "relation", 0),
                m.choices.orders[0].ClearField("order"),
            ),
            "drawn.choices.orders[0].order: unset",
        ),
        (
            # The sides after the orders, before the gaps.
            lambda m: (
                m.choices.frame_gaps[0].ClearField("stated"),
                m.choices.gaps[0].ClearField("stated"),
                setattr(m.choices.sides[0], "relation", 0),
            ),
            "drawn.choices.sides[0].relation: unspecified",
        ),
        (
            lambda m: (
                m.choices.frame_gaps[0].ClearField("stated"),
                m.choices.gaps[0].ClearField("stated"),
            ),
            "drawn.choices.gaps[0].stated: unset",
        ),
    ]


def drawn_taken() -> list[tuple[str, DrawnEdit]]:
    """Edits of the written drawing's result that the way back takes."""
    return [
        ("as written", lambda m: None),
        (
            "a shape of a relaxed strip",
            lambda m: setattr(m.shapes[0].shape, "relaxed_strip", True),
        ),
        (
            "an access bound above",
            lambda m: setattr(m.access_bounds[0], "side", graph_pb2.AccessBound.ABOVE),
        ),
        (
            "an access bound left of its obstacle",
            lambda m: setattr(m.access_bounds[0], "side", graph_pb2.AccessBound.LEFT),
        ),
        (
            "an access bound right of its obstacle",
            lambda m: setattr(m.access_bounds[0], "side", graph_pb2.AccessBound.RIGHT),
        ),
        (
            "nothing drawn",
            lambda m: [
                m.ClearField(f)
                for f in (
                    "points",
                    "shapes",
                    "kept",
                    "orders_found",
                    "named_cuts",
                    "single_vias",
                    "vias_found",
                )
            ],
        ),
        ("an empty discovery", lambda m: m.discovery.Clear()),
        (
            "a kept statement of each kind again",
            lambda m: m.kept.extend(list(m.kept)),
        ),
        (
            # A gap's names key nothing, as a room's gaps' don't; a via may
            # stand in two rooms, as a decision's members may; and an order
            # may come twice, as a layout may state it twice.
            "a gap's names, a room's via and an order again",
            lambda m: (
                setattr(m.choices.gaps[1], "upper", "a"),
                setattr(m.choices.gaps[1], "lower", "b"),
                m.choices.rooms[0].vias.add().CopyFrom(m.choices.rooms[1].vias[0]),
                m.choices.orders.add().CopyFrom(m.choices.orders[0]),
            ),
        ),
        (
            # A side's via, layer, item and shape key it: one that differs
            # in its layer alone, in its item alone or in its shape alone is
            # another side.
            "a side of another layer, another item and another shape",
            lambda m: (
                m.choices.sides.add().CopyFrom(m.choices.sides[0]),
                setattr(m.choices.sides[2], "layer", "m3"),
                m.choices.sides.add().CopyFrom(m.choices.sides[0]),
                setattr(m.choices.sides[3], "other", "t"),
                m.choices.sides.add().CopyFrom(m.choices.sides[0]),
                setattr(m.choices.sides[4], "shape", 0),
            ),
        ),
        ("no choice", lambda m: m.choices.Clear()),
    ]


FailureEdit = Callable[[lowering_pb2.Failure], object]


def _constraint(m: lowering_pb2.Failure) -> lowering_pb2.ConstraintFailure:
    return m.conflict


def _rows(m: lowering_pb2.Failure) -> Any:
    return m.conflict.conflict.rows


def _variable(row: int, term: int, name: str) -> FailureEdit:
    """The written failure, the variable of ``row``'s ``term`` ``name``,
    with no axis, as its name gives, where it is a choice's binary."""

    def edit(m: lowering_pb2.Failure) -> None:
        r = _rows(m)[row]
        r.terms[term].variable = name
        r.axes[term] = lowering_pb2.ConflictRow.AXIS_NONE

    return edit


def _many(row: int, name: str, stopped: bool = True) -> FailureEdit:
    """The written failure, its conflict of 33 rows, copies of its first
    after it, without factors, ``row``'s first variable ``name``, and its
    narrowing stopped unless not ``stopped``: of which its text shows the
    first 30, or every one."""

    def edit(m: lowering_pb2.Failure) -> None:
        conflict = m.conflict.conflict
        if stopped:
            conflict.stopped = "the metric solve's budget ran out"
        conflict.ClearField("factors")
        for _ in range(30):
            conflict.rows.add().CopyFrom(conflict.rows[0])
        _variable(row, 0, name)(m)

    return edit


def _ruled_unproven_message() -> lowering_pb2.Unproven:
    """An unproven pair h and g, of one net, ruled out: the h left of g,
    by one row, g.x - h.x >= 1 grid step, its lack marked so."""
    row = lowering_pb2.ConflictRow(
        terms=[
            lowering_pb2.Term(variable="g.x", coefficient=1),
            lowering_pb2.Term(variable="h.x", coefficient=-1),
        ],
        lower=1,
        reason="h left of g",
        axes=[lowering_pb2.ConflictRow.X] * 2,
        edges=[lowering_pb2.ConflictRow.EDGE_NONE] * 2,
    )
    return lowering_pb2.Unproven(
        unseparated=lowering_pb2.Unseparated(
            first="h",
            first_layer="m1",
            first_net="n",
            second="g",
            second_layer="m1",
            second_net="n",
            by=lowering_pb2.Unseparated.BY_NONE,
            one_net=True,
        ),
        lacks=[
            lowering_pb2.Lack(
                first="h",
                first_layer="m1",
                second="g",
                second_layer="m1",
                ruled_out=True,
            )
        ],
        ruled_out=lowering_pb2.RuledOut(
            items=["h", "g"],
            relations=[
                lowering_pb2.Ruled(
                    order=graph_pb2.SpatialOrder(
                        direction=graph_pb2.SpatialOrder.LEFT_TO_RIGHT,
                        items=["h", "g"],
                    ),
                    conflict=lowering_pb2.Conflict(
                        rows=[row],
                        grid=5,
                        factors=lowering_pb2.Factors(factors=["1"]),
                        of=1,
                    ),
                )
            ],
        ),
    )


def _ruled_unproven(m: lowering_pb2.Failure) -> lowering_pb2.Ruled:
    """``m`` made an unproven pair ruled out (`_ruled_unproven_message`),
    unless it is one, and its relation ruled out."""
    if not m.HasField("unproven"):
        m.unproven.CopyFrom(_ruled_unproven_message())
    return m.unproven.ruled_out.relations[0]


def failure_refused() -> list[tuple[FailureEdit, str]]:
    """Edits of the written failure that the way back refuses, each with
    words of its refusal: its kind unset; a conflict's held kind or lead
    UNSPECIFIED or unknown, neither held nor a conflict set, and what the
    conflict's own decoding refuses; what keeps the text from being
    written, of a conflict that its text describes: its factors' excess
    past a float's range in um, of either sign, and a choice's binary that
    it numbers without its option's number, the first or the last of a
    row of a choice's binaries alone, or the one of a row of an option,
    without digits, of others than ASCII digits, which `int()` would read
    but the lowering never writes, the one exception to refusing where the
    text would fail (decisions/routing.md), of more than 4300
    digits, leading zeros among them, or of 4300 nines, whose number from 1
    `str()` can't write; an order's direction and
    a crossing's band; an unanchored's axis, or points that aren't its
    names'; an unproven's lacking unset, and a corner's kind or a
    separation's by unspecified or unknown; of an unproven's pair ruled
    out, a relation's order or conflict unset, the order's direction
    unknown, or a conflict whose text can't be written, as its text says
    it; a work limit's limit unset, its `out_of_budget` that gainsays the
    limit, both ways and for both of a solve's limits, its pass or a call's
    kind unspecified or unknown, a kind of call twice, and its pass's open
    choices' group of a word that names no kind of item, or of two kinds
    twice, either way round; a refusal's or an invalid's kind; and of two
    refusals, the first."""
    choice = (
        "a choice's binary without its option's number, which the error's text reads"
    )
    rows = "failure.conflict.conflict.rows"
    excess = (
        "failure.conflict.conflict.factors: they add up to an excess past a "
        "float's range in um, in which the error's text says it"
    )
    unproven = lowering_pb2.Unproven(
        unseparated=lowering_pb2.Unseparated(
            first="h",
            first_layer="m1",
            first_net="n",
            second="g",
            second_layer="m1",
            second_net="n",
            by=lowering_pb2.Unseparated.BY_NONE,
        )
    )
    corner = lowering_pb2.Unproven(
        corner=lowering_pb2.Corner(
            first="u",
            second="v",
            layer="m1",
            net="n",
            distance=200,
            kind=lowering_pb2.Corner.SPACE,
            figure=230,
        )
    )
    unanchored = lowering_pb2.Unanchored(
        names=["a.x", "b.y"],
        points=[
            lowering_pb2.Point(point="a", axis=lowering_pb2.ConflictRow.X),
            lowering_pb2.Point(point="b", axis=lowering_pb2.ConflictRow.Y),
        ],
    )
    return [
        (lambda m: m.ClearField("conflict"), "failure: its failure is unset"),
        (
            lambda m: setattr(_constraint(m), "held", 0),
            "failure.conflict.held: unspecified",
        ),
        (
            lambda m: setattr(_constraint(m), "held", 9),
            "failure.conflict.held: unknown value 9",
        ),
        (
            # The held kind comes before the conflict.
            lambda m: (
                setattr(_constraint(m), "held", 0),
                m.conflict.conflict.factors.factors.__setitem__(0, "x"),
            ),
            "failure.conflict.held: unspecified",
        ),
        (
            # The conflict before the lead.
            lambda m: (
                m.conflict.conflict.factors.factors.__setitem__(0, "x"),
                setattr(_constraint(m), "lead", 0),
            ),
            "failure.conflict.conflict.factors.factors[0]: 'x', not an integer "
            "in decimal",
        ),
        (
            lambda m: _constraint(m).ClearField("conflict"),
            "failure.conflict: neither held nor conflict is set",
        ),
        (
            # Neither before the lead.
            lambda m: (
                _constraint(m).ClearField("conflict"),
                setattr(_constraint(m), "lead", 0),
            ),
            "failure.conflict: neither held nor conflict is set",
        ),
        (
            lambda m: setattr(_constraint(m), "lead", 0),
            "failure.conflict.lead: unspecified",
        ),
        (
            lambda m: setattr(_constraint(m), "lead", 7),
            "failure.conflict.lead: unknown value 7",
        ),
        (
            # The lead before the text.
            lambda m: (
                _variable(0, 0, "$choice.v.x")(m),
                setattr(m.conflict, "lead", 0),
            ),
            "failure.conflict.lead: unspecified",
        ),
        (
            lambda m: _past_float(m.conflict.conflict),
            excess,
        ),
        (
            lambda m: _past_float(m.conflict.conflict, -PAST_FLOAT),
            excess,
        ),
        (
            _variable(0, 0, "$choice.v.x"),
            f"{rows}[0].terms[0].variable: '$choice.v.x', {choice}",
        ),
        (
            _variable(0, 1, "$choice.v."),
            f"{rows}[0].terms[1].variable: '$choice.v.', {choice}",
        ),
        (
            _variable(0, 0, "$choice.v"),
            f"{rows}[0].terms[0].variable: '$choice.v', {choice}",
        ),
        (
            _variable(0, 0, "$choice.v.١"),
            f"{rows}[0].terms[0].variable: '$choice.v.١', {choice}",
        ),
        (
            _variable(1, 2, "$choice.v.+1"),
            f"{rows}[1].terms[2].variable: '$choice.v.+1', {choice}",
        ),
        (
            _variable(1, 2, "$choice.v. 1"),
            f"{rows}[1].terms[2].variable: '$choice.v. 1', {choice}",
        ),
        (
            _variable(1, 2, "$choice.v.1_0"),
            f"{rows}[1].terms[2].variable: '$choice.v.1_0', {choice}",
        ),
        (
            _variable(0, 0, "$choice.v." + "0" * 4301),
            f"{rows}[0].terms[0].variable: '$choice.v.{'0' * 4301}', {choice}",
        ),
        (
            _variable(1, 2, "$choice.v." + "9" * 4300),
            f"{rows}[1].terms[2].variable: '$choice.v.{'9' * 4300}', {choice}",
        ),
        (
            # The excess, which the head says, before the rows.
            lambda m: (
                _variable(0, 0, "$choice.v.x")(m),
                _past_float(m.conflict.conflict),
            ),
            excess,
        ),
        (
            # The first row's before the second's, and of a row its first
            # binary before its last.
            lambda m: (
                _variable(1, 2, "$choice.v.x")(m),
                _variable(0, 1, "$choice.w")(m),
                _variable(0, 0, "$choice.v")(m),
            ),
            f"{rows}[0].terms[0].variable: '$choice.v', {choice}",
        ),
        (_many(29, "$choice.v.x"), f"{rows}[29].terms[0].variable"),
        (_many(32, "$choice.v.x", stopped=False), f"{rows}[32].terms[0].variable"),
        (
            lambda m: setattr(_constraint(m).orders[0], "direction", 0),
            "failure.conflict.orders[0].direction: unspecified",
        ),
        (
            lambda m: _constraint(m).crossings.crossings[0].ClearField("band"),
            "failure.conflict.crossings.crossings[0].band: unset",
        ),
        (
            # The text before the orders, and the orders before the crossings.
            lambda m: (
                _variable(0, 0, "$choice.v.x")(m),
                setattr(_constraint(m).orders[0], "direction", 0),
                _constraint(m).crossings.crossings[0].ClearField("band"),
            ),
            f"{rows}[0].terms[0].variable",
        ),
        (
            lambda m: (
                setattr(_constraint(m).orders[0], "direction", 0),
                _constraint(m).crossings.crossings[0].ClearField("band"),
            ),
            "failure.conflict.orders[0].direction: unspecified",
        ),
        (
            lambda m: (
                m.unanchored.CopyFrom(unanchored),
                setattr(m.unanchored.points[0], "axis", 0),
            ),
            "failure.unanchored.points[0].axis: unspecified",
        ),
        (
            lambda m: (
                m.unanchored.CopyFrom(unanchored),
                setattr(m.unanchored.points[1], "axis", lowering_pb2.ConflictRow.X),
            ),
            "failure.unanchored.points: [('a', 'x'), ('b', 'x')], but its names "
            "give [('a', 'x'), ('b', 'y')]",
        ),
        (
            lambda m: (m.unanchored.CopyFrom(unanchored), m.unanchored.points.pop()),
            "failure.unanchored.points: [('a', 'x')], but its names give "
            "[('a', 'x'), ('b', 'y')]",
        ),
        (
            lambda m: (
                m.unanchored.CopyFrom(unanchored),
                m.unanchored.names.__setitem__(1, "$row.y"),
                setattr(m.unanchored.points[1], "point", "$row"),
            ),
            "failure.unanchored.points: [('a', 'x'), ('$row', 'y')], but its "
            "names give [('a', 'x'), ('$row.y', '')]",
        ),
        (
            lambda m: (
                m.unproven.CopyFrom(unproven),
                m.unproven.ClearField("unseparated"),
            ),
            "failure.unproven: its lacking (corner, unfilled or unseparated) is unset",
        ),
        (
            lambda m: (
                m.unproven.CopyFrom(corner),
                setattr(m.unproven.corner, "kind", 0),
            ),
            "failure.unproven.corner.kind: unspecified",
        ),
        (
            lambda m: (
                m.unproven.CopyFrom(unproven),
                setattr(m.unproven.unseparated, "by", 0),
            ),
            "failure.unproven.unseparated.by: unspecified",
        ),
        (
            lambda m: (
                m.unproven.CopyFrom(unproven),
                setattr(m.unproven.unseparated, "by", 7),
            ),
            "failure.unproven.unseparated.by: unknown value 7",
        ),
        *_work_limit_refused(),
        (
            lambda m: _ruled_unproven(m).ClearField("order"),
            "failure.unproven.ruled_out.relations[0].order: unset",
        ),
        (
            lambda m: setattr(_ruled_unproven(m).order, "direction", 7),
            "failure.unproven.ruled_out.relations[0].order.direction: unknown value 7",
        ),
        (
            lambda m: _ruled_unproven(m).ClearField("conflict"),
            "failure.unproven.ruled_out.relations[0].conflict: unset",
        ),
        (
            # Its text says each relation's rows, which read a choice's
            # binary's option.
            lambda m: (
                setattr(
                    _ruled_unproven(m).conflict.rows[0].terms[0],
                    "variable",
                    "$choice.v.x",
                ),
                _ruled_unproven(m)
                .conflict.rows[0]
                .axes.__setitem__(0, lowering_pb2.ConflictRow.AXIS_NONE),
            ),
            "failure.unproven.ruled_out.relations[0].conflict.rows[0].terms[0]"
            f".variable: '$choice.v.x', {choice}",
        ),
        (
            lambda m: m.refused.CopyFrom(lowering_pb2.Refused(text="x")),
            "failure.refused.kind: unspecified",
        ),
        (
            lambda m: m.refused.CopyFrom(
                lowering_pb2.Refused(kind=_number(4), text="x")
            ),
            "failure.refused.kind: unknown value 4",
        ),
        (
            lambda m: m.invalid.CopyFrom(lowering_pb2.Invalid(text="x")),
            "failure.invalid.kind: unspecified",
        ),
        (
            lambda m: m.invalid.CopyFrom(
                lowering_pb2.Invalid(kind=_number(3), text="x")
            ),
            "failure.invalid.kind: unknown value 3",
        ),
    ]


# A work limit as the lowering writes one: the budget's, 110 units, in a
# room's request, after a solve's 2.5 units in two calls and a minimum's 0.75
# in three.
_WORK_LIMIT = lowering_pb2.WorkLimit(
    out_of_budget=True,
    budget=110.0,
    spent=[
        lowering_pb2.Spent(call=lowering_pb2.Spent.SOLVE, calls=2, units=2.5),
        lowering_pb2.Spent(call=lowering_pb2.Spent.MINIMUM, calls=3, units=0.75),
    ],
)
# Its field's name, `pass`, is a keyword of Python's.
setattr(_WORK_LIMIT, "pass", lowering_pb2.ROOM)


def _work_limit(edit: Callable[[lowering_pb2.WorkLimit], object]) -> FailureEdit:
    """The written failure made the work limit `_WORK_LIMIT`, so edited."""
    return lambda m: (m.work_limit.CopyFrom(_WORK_LIMIT), edit(m.work_limit))


# What a pass left open as the lowering writes it: two groups of pairs, a
# segment and a row's metal's and two segments', with a pair, a room, and
# a gap between rows.
_OPEN = lowering_pb2.OpenChoices(
    rooms=["v"],
    order_kinds=[
        lowering_pb2.OrderKinds(first="segment", second="metal", pairs=2, relations=4),
        lowering_pb2.OrderKinds(
            first="segment", second="segment", pairs=1, relations=2
        ),
    ],
    pairs=[lowering_pb2.OpenPair(items=["wire", "m.left"], relations=2)],
    row_gaps=1,
)


def _open(edit: Callable[[lowering_pb2.OpenChoices], object]) -> FailureEdit:
    """The written failure made the work limit `_WORK_LIMIT` with what its
    pass left open, `_OPEN`, so edited."""
    return _work_limit(lambda w: (w.open.CopyFrom(_OPEN), edit(w.open)))


def _work_limit_refused() -> list[tuple[FailureEdit, str]]:
    """The work limit's refusals (`failure_refused`), in the order limit,
    out of budget, pass, spent, open, in which the way back reads them, and
    what its pass left open as the way back reads it, group by group, the
    first kind before the second, each group checked against those before
    it as it is read."""
    groups = "failure.work_limit.open.order_kinds"
    limit = "failure.work_limit"
    gainsaid = f"{limit}.out_of_budget: true, but its limit is"
    return [
        (_work_limit(lambda w: w.ClearField("budget")), f"{limit}: its limit is unset"),
        (
            _work_limit(lambda w: setattr(w, "work", 10.0)),
            f"{gainsaid} a solve's work limit",
        ),
        (
            _work_limit(lambda w: setattr(w, "conflicts", 100_000)),
            f"{gainsaid} a solve's conflict limit",
        ),
        (
            _work_limit(lambda w: setattr(w, "out_of_budget", False)),
            f"{limit}.out_of_budget: false, but its limit is the budget",
        ),
        (
            _work_limit(lambda w: setattr(w, "pass", 0)),
            f"{limit}.pass: unspecified",
        ),
        (
            _work_limit(lambda w: setattr(w, "pass", 9)),
            f"{limit}.pass: unknown value 9",
        ),
        (
            _work_limit(lambda w: setattr(w.spent[1], "call", 0)),
            f"{limit}.spent[1].call: unspecified",
        ),
        (
            _work_limit(lambda w: setattr(w.spent[1], "call", 7)),
            f"{limit}.spent[1].call: unknown value 7",
        ),
        (
            _work_limit(
                lambda w: setattr(w.spent[1], "call", lowering_pb2.Spent.SOLVE)
            ),
            f"{limit}.spent: 'solve' comes twice",
        ),
        (
            _work_limit(lambda w: (w.ClearField("budget"), setattr(w, "pass", 0))),
            f"{limit}: its limit is unset",
        ),
        (
            _work_limit(
                lambda w: (setattr(w, "out_of_budget", False), setattr(w, "pass", 0))
            ),
            f"{limit}.out_of_budget: false, but its limit is the budget",
        ),
        (
            _work_limit(
                lambda w: (setattr(w, "pass", 0), setattr(w.spent[1], "call", 0))
            ),
            f"{limit}.pass: unspecified",
        ),
        (
            _open(lambda o: setattr(o.order_kinds[1], "first", "wire")),
            f"{groups}[1].first: 'wire' names no kind of item",
        ),
        (
            _open(lambda o: setattr(o.order_kinds[0], "second", "")),
            f"{groups}[0].second: '' names no kind of item",
        ),
        (
            _open(lambda o: setattr(o.order_kinds[1], "second", "metal")),
            f"{groups}: ('segment', 'metal') comes twice",
        ),
        (
            _open(
                lambda o: (
                    setattr(o.order_kinds[1], "first", "metal"),
                    setattr(o.order_kinds[1], "second", "segment"),
                )
            ),
            f"{groups}: ('segment', 'metal') comes twice",
        ),
        (
            _open(
                lambda o: (
                    setattr(o.order_kinds[0], "first", "track"),
                    setattr(o.order_kinds[0], "second", "wire"),
                )
            ),
            f"{groups}[0].first: 'track' names no kind of item",
        ),
        (
            _open(
                lambda o: (
                    setattr(o.order_kinds[1], "second", "metal"),
                    o.order_kinds.add(first="strap", second="segment"),
                )
            ),
            f"{groups}: ('segment', 'metal') comes twice",
        ),
        (
            _open(
                lambda o: (
                    setattr(o.order_kinds[1], "first", "rail"),
                    setattr(o.order_kinds[1], "second", "x"),
                )
            ),
            f"{groups}[1].second: 'x' names no kind of item",
        ),
        (
            _work_limit(
                lambda w: (
                    setattr(w, "pass", 0),
                    w.open.CopyFrom(_OPEN),
                    setattr(w.open.order_kinds[0], "first", "wire"),
                )
            ),
            f"{limit}.pass: unspecified",
        ),
    ]


def failure_taken() -> list[tuple[str, FailureEdit]]:
    """Edits of the written failure that the way back takes, by what they
    show: a conflict whose text can't be written where its text is another,
    or doesn't read it: of a held kind, past the shown rows, an excess
    unsaid, one nm short of past a float's range, a choice's binary among
    others; options that `int()` reads and whose number from 1 `str()`
    writes, of leading zeros, of 4300 zeros, of 4299 nines after a zero or
    alone, and of a 1 and 4299 zeros; no orders, crossings or factors; each
    held kind and lead; and each other kind of failure, each lacking, an
    unproven's pair ruled out, work limit of each limit and pass, with and
    without what its calls spent, with what its pass left open, nothing
    among it, a group of kinds out of their order and two items of each kind,
    refusal and invalid kind among them."""
    nines = "$choice.v." + "9" * 4299
    held = lowering_pb2.ConstraintFailure
    taken: list[tuple[str, FailureEdit]] = [
        ("as written", lambda m: None),
        (
            "held, its conflict's text unread",
            lambda m: (
                setattr(_constraint(m), "held", held.UNHELD),
                _variable(0, 0, "$choice.v.x")(m),
                _past_float(m.conflict.conflict),
            ),
        ),
        ("unnumbered past the shown rows", _many(30, "$choice.v.x")),
        (
            "unnumbered among other variables",
            lambda m: (
                _variable(1, 2, "$choice.v.x")(m),
                _variable(1, 1, "$choice.w.x")(m),
            ),
        ),
        ("an option of leading zeros", _variable(0, 0, "$choice.v.007")),
        ("an option of 4299 nines", _variable(1, 2, nines)),
        ("an option of 4299 nines last", _variable(0, 1, nines)),
        ("an option of 4300 zeros", _variable(0, 0, "$choice.v." + "0" * 4300)),
        (
            "an option of a zero and 4299 nines",
            _variable(1, 2, "$choice.v.0" + "9" * 4299),
        ),
        (
            "an option of a one and 4299 zeros",
            _variable(0, 1, "$choice.v.1" + "0" * 4299),
        ),
        (
            "an excess one nm short of past a float's range",
            lambda m: _past_float(m.conflict.conflict, PAST_FLOAT - 1),
        ),
        (
            "an excess one nm short of past a float's range below 0",
            lambda m: _past_float(m.conflict.conflict, 1 - PAST_FLOAT),
        ),
        *(
            (
                f"an excess past a float's range unsaid, {why}",
                lambda m, f=f: (
                    _past_float(m.conflict.conflict),
                    f(m.conflict.conflict),
                ),
            )
            for why, f in (
                ("stopped", lambda c: setattr(c, "stopped", "stopped")),
                ("choosing", lambda c: setattr(c, "chooses", True)),
                ("off the grid", lambda c: setattr(c, "off_grid", True)),
                ("without factors", lambda c: c.ClearField("factors")),
            )
        ),
        (
            "no orders, crossings or notes",
            lambda m: (
                _constraint(m).ClearField("orders"),
                _constraint(m).ClearField("crossings"),
                _constraint(m).ClearField("notes"),
            ),
        ),
        (
            "no crossings found",
            lambda m: _constraint(m).crossings.ClearField("crossings"),
        ),
        *(
            (
                f"held {name.lower()}",
                lambda m, n=number: (
                    setattr(_constraint(m), "held", n),
                    _constraint(m).ClearField("conflict"),
                ),
            )
            for name, number in held.Held.items()
            if number
        ),
        *(
            (
                f"lead {name.lower()}",
                lambda m, n=number: setattr(_constraint(m), "lead", n),
            )
            for name, number in held.Lead.items()
            if number
        ),
        (
            "unanchored",
            lambda m: m.unanchored.CopyFrom(
                lowering_pb2.Unanchored(
                    names=["b.y", "$row.x", "a.x"],
                    points=[
                        lowering_pb2.Point(point="b", axis=lowering_pb2.ConflictRow.Y),
                        lowering_pb2.Point(
                            point="$row.x", axis=lowering_pb2.ConflictRow.AXIS_NONE
                        ),
                        lowering_pb2.Point(point="a", axis=lowering_pb2.ConflictRow.X),
                    ],
                )
            ),
        ),
        ("unanchored, none", lambda m: m.unanchored.SetInParent()),
        (
            "box-dependent",
            lambda m: m.box_dependent.names.extend(["q.x", "p.y"]),
        ),
        (
            "unproven at a corner",
            lambda m: m.unproven.CopyFrom(
                lowering_pb2.Unproven(
                    corner=lowering_pb2.Corner(
                        first="u",
                        second="v",
                        layer="m1",
                        net="n",
                        distance=200,
                        kind=lowering_pb2.Corner.WIDTH,
                        figure=230,
                    ),
                    lacks=[
                        lowering_pb2.Lack(
                            first="u",
                            first_layer="m1",
                            second="v",
                            second_layer="m1",
                            first_fill="f",
                            second_fill="",
                        )
                    ],
                    others=2,
                )
            ),
        ),
        *(
            (
                f"unproven, unfilled {across}",
                lambda m, a=a: (
                    m.unproven.CopyFrom(
                        lowering_pb2.Unproven(
                            unfilled=lowering_pb2.Unfilled(
                                first="u",
                                first_net="n",
                                second="v",
                                second_net="n",
                                layer="m2",
                                gap=100,
                                space=140,
                                fill=True,
                                least=140,
                            ),
                            others=-1,
                        )
                    ),
                    a and setattr(m.unproven.unfilled, "across", 60),
                ),
            )
            for across, a in (("across", True), ("no narrower", False))
        ),
        *(
            (
                f"unproven, unseparated by {name.lower()}",
                lambda m, n=number: m.unproven.CopyFrom(
                    lowering_pb2.Unproven(
                        unseparated=lowering_pb2.Unseparated(
                            first="h",
                            first_layer="m1",
                            first_net="n",
                            second="g",
                            second_layer="m2",
                            second_net="k",
                            by=n,
                            gap=300,
                            statement="spaced(h, g)",
                            one_net=True,
                        )
                    )
                ),
            )
            for name, number in lowering_pb2.Unseparated.By.items()
            if number
        ),
        (
            "unproven, its pair ruled out",
            lambda m: m.unproven.CopyFrom(_ruled_unproven_message()),
        ),
        *(
            (
                f"work limit of {limit} in the {pass_name.lower()} pass",
                lambda m, limit=limit, value=value, number=number: (
                    m.work_limit.CopyFrom(_WORK_LIMIT),
                    setattr(m.work_limit, limit, value),
                    setattr(m.work_limit, "out_of_budget", limit == "budget"),
                    setattr(m.work_limit, "pass", number),
                ),
            )
            for (limit, value), (pass_name, number) in zip(
                (
                    ("work", 10.0),
                    ("conflicts", 100_000),
                    ("budget", 110.0),
                    ("budget", 1e-9),
                ),
                (
                    (name, number)
                    for name, number in lowering_pb2.Pass.items()
                    if number
                ),
                strict=True,
            )
        ),
        (
            "work limit whose calls spent nothing",
            lambda m: (
                m.work_limit.CopyFrom(_WORK_LIMIT),
                m.work_limit.ClearField("spent"),
            ),
        ),
        ("work limit whose pass left open what it says", _open(lambda o: None)),
        ("work limit whose pass left nothing open", _open(lambda o: o.Clear())),
        (
            "work limit whose pass left open a group of its kinds out of their order",
            _open(
                lambda o: (
                    setattr(o.order_kinds[1], "first", "rail"),
                    setattr(o.order_kinds[1], "second", "segment"),
                )
            ),
        ),
        *(
            (
                f"work limit whose pass left open a pair of two {kind}s",
                lambda m, kind=kind: _open(
                    lambda o: (
                        setattr(o.order_kinds[1], "first", kind),
                        setattr(o.order_kinds[1], "second", kind),
                    )
                )(m),
            )
            for kind in (
                "pin",
                "junction",
                "via",
                "boundary",
                "bound",
                "rail",
                "support",
                "object",
            )
        ),
        *(
            (
                f"refused {name.lower()}",
                lambda m, n=number: m.refused.CopyFrom(
                    lowering_pb2.Refused(kind=n, text="no such net")
                ),
            )
            for name, number in lowering_pb2.Refused.Kind.items()
            if number
        ),
        *(
            (
                f"invalid {name.lower()}",
                lambda m, n=number: m.invalid.CopyFrom(
                    lowering_pb2.Invalid(kind=n, text="no layer m9")
                ),
            )
            for name, number in lowering_pb2.Invalid.Kind.items()
            if number
        ),
    ]
    return taken
