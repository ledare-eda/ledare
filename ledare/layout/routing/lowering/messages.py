"""The lowering's requests and its results as messages (lowering.proto),
both ways: `message_of` a first request (`Request`), a drawing request
(`Drawing`), a decision (`Decision`), the room's request (`RoomRequest`), a
conflict (`Conflict`), a room (`Room`), what a drawing drew (`Drawn`) or the
limits that a result names (`Limits`), and `request_of_message`,
`drawing_of_message`, `decision_of_message`, `room_request_of_message`,
`conflict_of_message`, `room_of_message`, `drawn_of_message` and
`limits_of_message`, each `message_of`'s inverse, with `result_limits`, a
program's result's limits; and `failure_of` a failure that a request raised
(`Failure`), whose inverse is `error_of_message`
(docs/proposals/done/lowering.md, "The messages and the program"). A
message holds every value of its record: the PDK's descriptor and the
schematic's module as copies of their messages; the statements, the graph,
its orders and the native rows as their own messages
(statements_messages.py, graph_messages.py, rows_messages.py); each shape
with its source; a mapping as its entries in its order; a set as its
members sorted, by what lowering.proto says; and None as a message or an
optional field left unset.

The way there refuses what a record holds that its message can't, before
the message is set: a word that its enum doesn't hold
(`graph_messages.Unheld`), and a whole number past the 64 bits in which its
message holds it, and a str that doesn't encode to UTF-8, of each value of
the caller's that a request's message sets, a first request's, a drawing
request's and a room's (`graph_messages.held`), each a LayoutError that
names the field.

The caller's unhooked two-stage transaction may supply its private,
already validated first message to `drawing_with_first`; every new field
still takes this conversion. `message_of` always converts freshly.

The way back refuses, with a ValueError that names the field, what the
records can't hold: a message that a record requires left unset; an enum
UNSPECIFIED or of a value that the file doesn't know; a key of a mapping,
or a member of a set, that comes twice; a rectangle unset or empty; a
shape's source that cell.proto doesn't know; and, after the field that
holds it, what the statements', the graph's and the rows' own conversions
refuse. It refuses too what the lowering would read wrongly or fail on: a
choice of cuts with no option, or an option with no cut or with other cuts
than the first's; a chosen option that is none of its choice's every way,
or a way that its options leave out, or a choice with none chosen; a layer
that the arrays' rule reads without its gaps; native rows whose names of
rows and frames, or whose gaps' lists, don't hold together (`_rows_of`); a
drawing request whose first request places no native rows, or whose rows
and frames aren't its first request's, in their order, or whose decision
gives an offset of a row or a frame that they don't hold
(`_check_offsets`); a conflict's factors that aren't one for each row, or a
factor that isn't an integer in decimal, as `str` writes it; a row whose
axes or edges aren't what its terms give (`metric.Row.axes`, `Row.edges`,
cached properties that the message holds for its readers); a drawing's kept
statement that is no spacing, width or statement of the same metal, or an
order found that is no order; a relation of a pair ruled out whose order or
conflict is unset; a failure whose kind, or an unproven's lacking, or a work
limit's limit, is unset; a work limit whose
`out_of_budget` gainsays its limit, which picks its class, or whose pass's
open choices name a kind of item that is none, or a group of two kinds
twice; a conflict's
failure that holds neither its kind nor a conflict, which its text would
read; a program's result that names no limits; a conflict whose text can't
be written, a failure's that its text describes, each of an unproven's pair
ruled out, or a room's that a text
describes (`_check_text`): its factors' excess past a float's range in um,
or a choice's binary that it numbers without its option's number; and an
unanchored's points that aren't what its names give (`metric.point_of`).

A failure holds the fields of those that the lowering holds as records
(decisions/routing.md, "A lowering's failure holds as records
..."), and of the others their text and kind: a refusal of the request
(LayoutError), geometry left undetermined (UnspecifiedGeometry) or a fault
(`metric.Fault`), and a cell's or the PDK descriptor's error of the
request's values (CellError, TechError). A failure raised again is of the
class that the lowering raised, its text rendered from its fields as the
lowering renders it."""

from __future__ import annotations

import re
from collections.abc import Iterable, Mapping, Sequence
from typing import overload

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, statements_messages, statements_pb2
from ledare.layout.cell import CellError, Edge, NamedCut, Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.routing import graph_messages, graph_pb2
from ledare.layout.routing.graph_messages import held
from ledare.layout.routing.lowering import lowering_pb2, rows_messages
from ledare.layout.routing.lowering.failures import (
    KINDS,
    By,
    Call,
    Corner,
    Held,
    Kind,
    Lacking,
    Lead,
    Limit,
    Met,
    OpenChoices,
    OpenPair,
    OrderKinds,
    Pass,
    Spent,
    Undetermined,
    Unfilled,
    Unseparated,
)
from ledare.layout.routing.lowering.message_parts import (
    members,
    nested,
    number_of,
    present,
    rect_of,
    required,
    shape_of,
    unique,
    value_of,
)
from ledare.layout.routing.lowering.metric import (
    CHOICE,
    DIGITS,
    Axis,
    BoxDependent,
    Conflict,
    ConstraintError,
    Fault,
    FrameGap,
    OutOfBudget,
    Room,
    Row,
    RowGap,
    Unanchored,
    UnspecifiedGeometry,
    WorkLimit,
    option_number,
    point_of,
)
from ledare.layout.routing.lowering.metric import Edge as RowEdge
from ledare.layout.routing.lowering.request import (
    Circuit,
    Drawing,
    Placed,
    Request,
    RoomRequest,
    Rule,
)
from ledare.layout.routing.lowering.results import (
    Band,
    Before,
    Candidates,
    Choices,
    Clusters,
    Crossing,
    CutChoice,
    DecidedBounds,
    DecidedLevels,
    Decision,
    Discovery,
    Drawn,
    Found,
    FrameGapTaken,
    GapTaken,
    Lack,
    LandingBound,
    Limits,
    Objective,
    OrderTaken,
    PassWork,
    RoomMode,
    RoomTaken,
    RoomVia,
    Ruled,
    RuledOut,
    SideDecided,
    SideTaken,
    Unproven,
    Work,
    band_unheld,
    every_way,
    in_64_bits,
    way,
)
from ledare.layout.routing.lowering.rows import Object, Rows
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.rows import placed_pb2
from ledare.layout.rows.placed import Gap
from ledare.layout.statements import Ordered, SameMetal, Spaced, Stated, Widened
from ledare.layout.tech import TechError
from ledare.pdk import pdk_pb2

_COMPLETIONS: dict[Rule, lowering_pb2.Request.Completion] = {
    "rule": lowering_pb2.Request.RULE,
    "reversed": lowering_pb2.Request.REVERSED,
}
_EDGES: dict[Edge, circuit_pb2.Port.Edge] = {
    "top": circuit_pb2.Port.TOP,
    "bottom": circuit_pb2.Port.BOTTOM,
    "left": circuit_pb2.Port.LEFT,
    "right": circuit_pb2.Port.RIGHT,
}
# A way of a via's cuts: two along x or y, or one cut (None).
_WAYS: dict[str | None, lowering_pb2.CutChoice.Way] = {
    "x": lowering_pb2.CutChoice.X,
    "y": lowering_pb2.CutChoice.Y,
    None: lowering_pb2.CutChoice.ONE_CUT,
}
# An integer as `str` writes it in decimal, which a conflict's factors are
# (lowering.proto's `Factors`).
_DECIMAL = re.compile(r"0|-?[1-9][0-9]*")
# The most digits that a factor's decimal may have (metric.py's `DIGITS`).
_DIGITS = DIGITS
# The least magnitude of a factor of more than `_DIGITS` digits.
_PAST_DIGITS = 10**_DIGITS
# The way of a room's cuts that a drawing took (`RoomTaken.way`), as
# `two_cuts` and `single_cuts` pin it.
_CHOSEN: dict[str, lowering_pb2.CutChoice.Way] = {
    "x": lowering_pb2.CutChoice.X,
    "y": lowering_pb2.CutChoice.Y,
    "one": lowering_pb2.CutChoice.ONE_CUT,
}
# What narrowed a room's ways before the solve (`RoomTaken.mode`).
_MODES: dict[RoomMode, lowering_pb2.RoomTaken.Mode] = {
    "auto": lowering_pb2.RoomTaken.AUTO,
    "heuristic": lowering_pb2.RoomTaken.HEURISTIC,
    "stated": lowering_pb2.RoomTaken.STATED,
}
# The side that a via's pads stand on of an item's shapes, as an order's
# statement numbers its relation (`SideTaken.relation`).
_RELATIONS: dict[str, statements_pb2.Ordered.Relation] = {
    "left of": statements_pb2.Ordered.LEFT_OF,
    "right of": statements_pb2.Ordered.RIGHT_OF,
    "below": statements_pb2.Ordered.BELOW,
    "above": statements_pb2.Ordered.ABOVE,
}
# A reported side's key: its via, its pads' layer, its item and the item's
# shape, None where the item holds one there.
_SideKey = tuple[str, str, str, int | None]
# The side at which a drawing ended a wire, a boundary's.
_SIDES: dict[str, circuit_pb2.Port.Edge] = {k: v for k, v in _EDGES.items()}
_AXES: dict[Axis, lowering_pb2.ConflictRow.Axis] = {
    "": lowering_pb2.ConflictRow.AXIS_NONE,
    "x": lowering_pb2.ConflictRow.X,
    "y": lowering_pb2.ConflictRow.Y,
}
_ROW_EDGES: dict[RowEdge, lowering_pb2.ConflictRow.Edge] = {
    "": lowering_pb2.ConflictRow.EDGE_NONE,
    "top": lowering_pb2.ConflictRow.TOP,
    "bottom": lowering_pb2.ConflictRow.BOTTOM,
    "left": lowering_pb2.ConflictRow.LEFT,
    "right": lowering_pb2.ConflictRow.RIGHT,
}
_HELD: dict[Held, lowering_pb2.ConstraintFailure.Held] = {
    "unheld": lowering_pb2.ConstraintFailure.UNHELD,
    "reflection_grid": lowering_pb2.ConstraintFailure.REFLECTION_GRID,
    "own_image": lowering_pb2.ConstraintFailure.OWN_IMAGE,
    "off_grid": lowering_pb2.ConstraintFailure.OFF_GRID,
    "not_where": lowering_pb2.ConstraintFailure.NOT_WHERE,
    "run_cycle": lowering_pb2.ConstraintFailure.RUN_CYCLE,
}
_LEADS: dict[Lead, lowering_pb2.ConstraintFailure.Lead] = {
    "conflict": lowering_pb2.ConstraintFailure.CONFLICT,
    "rows": lowering_pb2.ConstraintFailure.ROWS,
    "frames": lowering_pb2.ConstraintFailure.FRAMES,
}
_CORNERS: dict[str, lowering_pb2.Corner.Kind] = {
    "width": lowering_pb2.Corner.WIDTH,
    "space": lowering_pb2.Corner.SPACE,
}
_BY: dict[By, lowering_pb2.Unseparated.By] = {
    "": lowering_pb2.Unseparated.BY_NONE,
    "top_plate": lowering_pb2.Unseparated.TOP_PLATE,
    "bottom_plate": lowering_pb2.Unseparated.BOTTOM_PLATE,
    "spacing": lowering_pb2.Unseparated.SPACING,
    "array": lowering_pb2.Unseparated.ARRAY,
    "reserved": lowering_pb2.Unseparated.RESERVED,
}
_PASSES: dict[Pass, lowering_pb2.Pass] = {
    "single_cut": lowering_pb2.SINGLE_CUT,
    "decide": lowering_pb2.DECIDE,
    "draw": lowering_pb2.DRAW,
    "room": lowering_pb2.ROOM,
}
_CALLS: dict[Call, lowering_pb2.Spent.Call] = {
    "solve": lowering_pb2.Spent.SOLVE,
    "minimum": lowering_pb2.Spent.MINIMUM,
    "anchored": lowering_pb2.Spent.ANCHORED,
    "narrow": lowering_pb2.Spent.NARROW,
}
# The failures that stay text, by their class, each exactly that class.
_REFUSED: dict[type[LayoutError], lowering_pb2.Refused.Kind] = {
    LayoutError: lowering_pb2.Refused.REQUEST,
    UnspecifiedGeometry: lowering_pb2.Refused.GEOMETRY,
    Fault: lowering_pb2.Refused.FAULT,
}
# The other errors of the request's values. Any other ValueError is a bug's.
_INVALID: dict[type[ValueError], lowering_pb2.Invalid.Kind] = {
    CellError: lowering_pb2.Invalid.CELL_ERROR,
    TechError: lowering_pb2.Invalid.TECH_ERROR,
}
# Every class of the lowering's failures, which a request's result holds.
_FAILURES: frozenset[type[Exception]] = frozenset(
    {
        ConstraintError,
        Unanchored,
        BoxDependent,
        Unproven,
        WorkLimit,
        OutOfBudget,
        *_REFUSED,
        *_INVALID,
    }
)


@overload
def message_of(value: Request) -> lowering_pb2.Request: ...


@overload
def message_of(value: Drawing) -> lowering_pb2.Drawing: ...


@overload
def message_of(value: Decision) -> lowering_pb2.Decision: ...


@overload
def message_of(value: RoomRequest) -> lowering_pb2.RoomRequest: ...


@overload
def message_of(value: Conflict) -> lowering_pb2.Conflict: ...


@overload
def message_of(value: Room) -> lowering_pb2.Room: ...


@overload
def message_of(value: Drawn) -> lowering_pb2.Drawn: ...


@overload
def message_of(value: Limits) -> lowering_pb2.Limits: ...


def message_of(
    value: Request
    | Drawing
    | Decision
    | RoomRequest
    | Conflict
    | Room
    | Drawn
    | Limits,
) -> (
    lowering_pb2.Request
    | lowering_pb2.Drawing
    | lowering_pb2.Decision
    | lowering_pb2.RoomRequest
    | lowering_pb2.Conflict
    | lowering_pb2.Room
    | lowering_pb2.Drawn
    | lowering_pb2.Limits
):
    """``value`` as its message, every field, its mappings' entries in
    their order and its sets' members sorted. A word that its enum doesn't
    hold (a completion's rule, an edge, a way of cuts, an axis) is a
    ValueError."""
    if isinstance(value, Request):
        return _request_message(value)
    if isinstance(value, Drawing):
        return _drawing_message(value)
    if isinstance(value, RoomRequest):
        return _room_request_message(value)
    if isinstance(value, Conflict):
        return _conflict_message(value)
    if isinstance(value, Room):
        return _room_message(value)
    if isinstance(value, Drawn):
        return _drawn_message(value)
    if isinstance(value, Limits):
        if not (1 <= value.workers < 2**31):
            raise ValueError(
                f"limits.workers: {value.workers} is not a whole number from 1 to "
                f"{2**31 - 1}"
            )
        return lowering_pb2.Limits(
            work=value.work,
            conflicts=value.conflicts,
            budget=value.budget,
            workers=value.workers if value.workers > 1 else 0,
        )
    return _decision_message(value)


def request_of_message(message: lowering_pb2.Request) -> Request:
    """The first request that ``message`` holds, refused as the module
    says."""
    return _request_of(message, "request")


def drawing_of_message(message: lowering_pb2.Drawing) -> Drawing:
    """The drawing request that ``message`` holds, refused as the module
    says."""
    return _drawing_of(message, "drawing")


def decision_of_message(message: lowering_pb2.Decision) -> Decision:
    """The decision that ``message`` holds, refused as the module says."""
    return _decision_of(message, "decision")


def room_request_of_message(message: lowering_pb2.RoomRequest) -> RoomRequest:
    """The room's request that ``message`` holds, refused as the module
    says."""
    return _room_request_of(message, "room")


def conflict_of_message(message: lowering_pb2.Conflict) -> Conflict:
    """The conflict that ``message`` holds, refused as the module says."""
    return _conflict_of(message, "conflict")


def room_of_message(message: lowering_pb2.Room) -> Room:
    """The room that ``message`` holds, refused as the module says."""
    return _room_of(message, "room")


def drawn_of_message(message: lowering_pb2.Drawn) -> Drawn:
    """What a drawing drew that ``message`` holds, refused as the module
    says."""
    return _drawn_of(message, "drawn")


def limits_of_message(message: lowering_pb2.Limits) -> Limits:
    """The limits that ``message`` holds; refused where its workers are
    negative."""
    if message.workers < 0:
        raise ValueError(f"limits.workers: {message.workers} is negative")
    return Limits(
        message.work,
        message.conflicts,
        message.budget,
        message.workers if message.workers > 0 else 1,
    )


def result_limits(result: lowering_pb2.Result) -> Limits:
    """The limits that the program's ``result`` names, which it names on
    every result; refused where it names none."""
    required(result, "limits", "result")
    return limits_of_message(result.limits)


def failure_of(error: Exception) -> lowering_pb2.Failure:
    """The failure that ``error``, which a request of the lowering raised,
    is, as its message: by its fields where the lowering holds it as
    records, else by its kind and its text. A TypeError for an exception of
    another class than the lowering's failures (an AssertionError, a bug's,
    among them), and for a failure that holds what its caller adds alone, a
    ConstraintError's room (`ConstraintError.plain`) or any failure's names
    placed by a client or its notes (``plain``, as diagram.py's `located`
    adds them), which the message would drop."""
    if type(error) not in _FAILURES:
        raise TypeError(f"not a failure of the lowering's: {type(error).__name__}")
    if (
        isinstance(error, (Unanchored, BoxDependent, Unproven, WorkLimit))
        and not error.plain
    ):
        raise TypeError(
            f"a {type(error).__name__} that names its graph's things by a client's "
            "places or holds a client's notes, which its caller adds, not the "
            "lowering"
        )
    message = lowering_pb2.Failure()
    if isinstance(error, ConstraintError):
        if not error.plain:
            raise TypeError(
                "a ConstraintError with a room or what names its routing "
                "objects, which its caller adds, not the lowering"
            )
        past = _constraint_unheld(error)
        if past:
            refused = lowering_pb2.Refused(kind=_REFUSED[LayoutError], text=past)
            present(message.refused, refused)
            return message
        present(message.conflict, _constraint_failure_message(error))
    elif isinstance(error, Unanchored):
        points = [
            lowering_pb2.Point(point=p, axis=number_of(_AXES, a, "axis"))
            for p, a in error.points
        ]
        present(
            message.unanchored,
            lowering_pb2.Unanchored(names=error.names, points=points),
        )
    elif isinstance(error, BoxDependent):
        present(message.box_dependent, lowering_pb2.Names(names=error.names))
    elif isinstance(error, Unproven):
        present(message.unproven, _unproven_message(error))
    elif isinstance(error, WorkLimit):
        present(message.work_limit, _work_limit_message(error))
    elif isinstance(error, LayoutError):
        refused = lowering_pb2.Refused(kind=_REFUSED[type(error)], text=str(error))
        present(message.refused, refused)
    elif isinstance(error, ValueError):
        invalid = lowering_pb2.Invalid(kind=_INVALID[type(error)], text=str(error))
        present(message.invalid, invalid)
    return message


def error_of_message(message: lowering_pb2.Failure) -> ValueError:
    """The failure that ``message`` holds, as the exception of the class
    that the lowering raised, with the same fields, its text rendered from
    them as the lowering renders it; refused as the module says."""
    return _error_of(message, "failure")


# The record's fields that a message holds as wide as they are, in decimal.
_FACTORS = frozenset({(Conflict, "factors")})


def _request_message(request: Request) -> lowering_pb2.Request:
    # What the message holds of the caller's values, each str and whole
    # number checked before the message is set (`graph_messages.held`):
    # the graph's in its own conversion; the statements are held to what
    # their messages take as they are stated (statements_messages.py); the
    # rules and the schematic's module are messages already.
    held(request.pins, "pins")
    held(request.objects, "objects")
    held(request.placed, "placed")
    held(request.circuit.name, "circuit.name")
    held(request.circuit.edges, "circuit.edges")
    message = lowering_pb2.Request(
        stated=[statements_messages.message_of(s) for s in request.stated],
        pins=[
            placed_pb2.Pin(name=n, shape=rows_messages.shape_message(s))
            for n, s in request.pins.items()
        ],
        widen=request.widen,
        completion=number_of(_COMPLETIONS, request.completion, "completion"),
    )
    present(message.rules, request.rules)
    present(message.circuit, _circuit_message(request.circuit))
    present(message.placed, _placed_message(request.placed))
    present(message.graph, graph_messages.message_of(request.graph))
    if request.objects is not None:
        present(message.objects, _objects_message(request.objects))
    return message


def _request_of(message: lowering_pb2.Request, field: str) -> Request:
    for name in ("rules", "circuit", "placed", "graph"):
        required(message, name, field)
    rules = pdk_pb2.Pdk()
    rules.CopyFrom(message.rules)
    objects = None
    if message.HasField("objects"):
        objects = unique(
            f"{field}.objects",
            (
                (o.name, _object_of(o, f"{field}.objects.objects[{i}]"))
                for i, o in enumerate(message.objects.objects)
            ),
        )
    return Request(
        rules=rules,
        circuit=_circuit_of(message.circuit, f"{field}.circuit"),
        stated=tuple(
            nested(f"{field}.stated[{i}]", statements_messages.statement_of_message, s)
            for i, s in enumerate(message.stated)
        ),
        placed=_placed_of(message.placed, f"{field}.placed"),
        graph=nested(f"{field}.graph", graph_messages.graph_of_message, message.graph),
        pins=unique(
            f"{field}.pins",
            (
                (p.name, _pin_shape(p, f"{field}.pins[{i}]"))
                for i, p in enumerate(message.pins)
            ),
        ),
        objects=objects,
        widen=message.widen,
        completion=value_of(_COMPLETIONS, message.completion, f"{field}.completion"),
    )


def _circuit_message(circuit: Circuit) -> lowering_pb2.Circuit:
    message = lowering_pb2.Circuit(
        name=circuit.name,
        cut=circuit.cut,
        edges=[
            lowering_pb2.PortEdge(
                port=p, edge=number_of(_EDGES, e, f"port {p!r}'s edge")
            )
            for p, e in circuit.edges.items()
        ],
    )
    present(message.module, circuit.module)
    return message


def _circuit_of(message: lowering_pb2.Circuit, field: str) -> Circuit:
    required(message, "module", field)
    module = circuit_pb2.Module()
    module.CopyFrom(message.module)
    edges = unique(
        f"{field}.edges",
        (
            (e.port, value_of(_EDGES, e.edge, f"{field}.edges[{i}].edge"))
            for i, e in enumerate(message.edges)
        ),
    )
    return Circuit(message.name, module, edges, message.cut)


def _placed_message(placed: Placed) -> lowering_pb2.Placed:
    message = lowering_pb2.Placed(
        shapes=[rows_messages.shape_message(s) for s in placed.shapes],
        abutting=sorted(number_of(_EDGES, e, "abutting edge") for e in placed.abutting),
        pin_positions=[
            lowering_pb2.PinPosition(port=p, at=at)
            for p, at in placed.pin_positions.items()
        ],
        matched_terminals=[
            rows_messages.shape_message(s)
            for s in sorted(placed.matched_terminals, key=_shape_key)
        ],
        frozen=placed.frozen,
    )
    if placed.extent is not None:
        present(message.extent, placed.extent.proto())
    if placed.native_rows is not None:
        present(message.native_rows, rows_messages.message_of(placed.native_rows))
    return message


def _placed_of(message: lowering_pb2.Placed, field: str) -> Placed:
    native_rows = None
    if message.HasField("native_rows"):
        native_rows = _rows_of(message.native_rows, f"{field}.native_rows")
    return Placed(
        shapes=_shapes_of(message.shapes, f"{field}.shapes"),
        extent=_extent_of(message, field),
        abutting=members(
            f"{field}.abutting",
            (
                value_of(_EDGES, e, f"{field}.abutting[{i}]")
                for i, e in enumerate(message.abutting)
            ),
        ),
        pin_positions=unique(
            f"{field}.pin_positions", ((p.port, p.at) for p in message.pin_positions)
        ),
        matched_terminals=members(
            f"{field}.matched_terminals",
            _shapes_of(message.matched_terminals, f"{field}.matched_terminals"),
        ),
        frozen=message.frozen,
        native_rows=native_rows,
    )


def _objects_message(objects: Mapping[str, Object]) -> lowering_pb2.Objects:
    return lowering_pb2.Objects(
        objects=[rows_messages.object_message(n, o) for n, o in objects.items()]
    )


def _object_of(message: placed_pb2.Object, field: str) -> Object:
    required(message, "rect", field)
    rect_of(message.rect, f"{field}.rect")
    return nested(field, rows_messages.object_of_message, message)


def drawing_with_first(
    drawing: Drawing, first: lowering_pb2.Request
) -> lowering_pb2.Drawing:
    """Encode every new drawing field, using its already validated first
    message. Only the caller's private, unhooked two-stage transaction
    supplies this: public conversions still encode the first freshly."""
    return _drawing_message(drawing, first)


def _drawing_message(
    drawing: Drawing, first: lowering_pb2.Request | None = None
) -> lowering_pb2.Drawing:
    # Its first request's values are checked as the first request's.
    held(drawing.decision, "drawing.decision")
    held(drawing.native_rows, "drawing.native_rows")
    held(drawing.shapes, "drawing.shapes")
    held(drawing.extent, "drawing.extent")
    message = lowering_pb2.Drawing(
        shapes=[rows_messages.shape_message(s) for s in drawing.shapes]
    )
    present(message.first, _request_message(drawing.first) if first is None else first)
    present(message.decision, _decision_message(drawing.decision))
    present(message.native_rows, rows_messages.message_of(drawing.native_rows))
    if drawing.extent is not None:
        present(message.extent, drawing.extent.proto())
    return message


def _drawing_of(message: lowering_pb2.Drawing, field: str) -> Drawing:
    for name in ("first", "decision", "native_rows"):
        required(message, name, field)
    first = _request_of(message.first, f"{field}.first")
    given = first.placed.native_rows
    # passes.rs's `drawing` expects the first request's native rows.
    if given is None:
        raise ValueError(
            f"{field}.first.placed.native_rows: unset, where a drawing request's "
            "first request places native rows"
        )
    native_rows = _rows_of(message.native_rows, f"{field}.native_rows")
    # row_places.rs's `moved`: zip(placed.frames, moved.frames, strict=True) and
    # the rows alike, which pairs the drawing's with the first request's by
    # their order and moves what stands on each by the other's offset.
    for what, again, before in (
        ("rows", native_rows.rows, given.rows),
        ("frames", native_rows.frames, given.frames),
    ):
        if [r.name for r in again] != [r.name for r in before]:
            raise ValueError(
                f"{field}.native_rows.{what}: {[r.name for r in again]}, where the "
                f"first request's are {[r.name for r in before]}, in their order"
            )
    decision = _decision_of(message.decision, f"{field}.decision")
    _check_offsets(decision, given, f"{field}.decision")
    return Drawing(
        first=first,
        decision=decision,
        native_rows=native_rows,
        shapes=_shapes_of(message.shapes, f"{field}.shapes"),
        extent=_extent_of(message, field),
    )


def _check_offsets(decision: Decision, rows: Rows, field: str) -> None:
    """Refuse an offset of ``decision``'s of a row or a frame that
    ``rows``, the first request's, don't hold: the decision names the
    client's rows and frames, and the drawing reads each of its own rows'
    and frames' offsets by its name (row_places.rs's `strays`), so that it
    would pass over such an offset without a word."""
    for what, offsets, word, names in (
        ("row_offsets", decision.row_offsets, "row", {r.name for r in rows.rows}),
        (
            "frame_offsets",
            decision.frame_offsets,
            "frame",
            {f.name for f in rows.frames},
        ),
    ):
        for i, name in enumerate(offsets):
            if name not in names:
                raise ValueError(
                    f"{field}.{what}[{i}].{word}: {name!r} names no {word}"
                )


def _rows_of(message: placed_pb2.Rows, field: str) -> Rows:
    """The native rows that ``message`` holds, refused as rows_messages.py
    refuses them, and where the lowering would read them wrongly or fail
    on them, each check no stricter than the read that its comment names:
    a row's frame, a frame's first and last rows, an anchor's, an owner's,
    a reach's, a step's and, where frames stand, the alignment's rows,
    each naming none; and ``least``, ``stated`` unless empty, and, where
    frames stand, ``frame_gaps``, each of another length than the gaps
    that it lists. What the lowering doesn't read so is taken: an object's
    row and a step's row, a frame's other rows, an edge's rows, and the
    alignment and the frames' gaps where no frames stand; the rows'
    frames where none stand, which only the solve's span and a room's solve
    read, refusing rows of two where they move them (row_places.rs's
    `span_held`, least_gaps.rs's `lowest_room`); and a frame's rows that
    don't stand together, and a frame's first and last rows that aren't
    its top and bottom ones by the rows' frames, which the lowering refuses
    where its solve moves them, the latter where it can move the two apart
    (row_places.rs's `free_rows`, graph_rows.rs's `listed_end`); each as a
    drawing of rows that it doesn't move draws them."""
    rows = nested(field, rows_messages.rows_of_message, message)
    names = {r.name for r in rows.rows}
    frames = {f.name for f in rows.frames}
    for i, r in enumerate(rows.rows):
        # row_places.rs's `frame_of`: "$frame." + r.frame, where frames stand.
        if frames and r.frame not in frames:
            raise ValueError(f"{field}.rows[{i}].frame: {r.frame!r} names no frame")
    named = [
        # graph_rows.rs's `frames_edge`: "$row." + f.rows[0] and f.rows[-1], a
        # frame's top and bottom rows; it reads no other. An empty list is
        # taken, which it refuses where it runs: most requests never read
        # it.
        *(
            (f"frames[{i}].rows", n)
            for i, f in enumerate(message.frames)
            for n in ((f.rows[0], f.rows[-1]) if f.rows else ())
        ),
        # row_places.rs's `row_of`: placed.anchors[name], which `moved` reads as
        # by[row].
        *((f"anchors[{i}].row", a.row) for i, a in enumerate(message.anchors)),
        # reading.rs: "$row." + r of each owner; row_places.rs's `shape_frames`:
        # frame_of[r].
        *((f"owners[{i}].row", o.row) for i, o in enumerate(message.owners)),
        # least_gaps.rs: "$row." + reach.upper and reach.lower.
        *(
            (f"reaches[{i}]", n)
            for i, r in enumerate(message.reaches)
            for n in (r.lower, r.upper)
        ),
        # row_places.rs's `stepped_limits`: _reached(step.reach) and
        # "$row." + a.lower, a.upper of each step's apart.
        *(
            (f"stepped[{i}].steps[{j}]", n)
            for i, s in enumerate(message.stepped)
            for j, step in enumerate(s.steps)
            for n in (
                step.reach.lower,
                step.reach.upper,
                *(x for a in step.apart for x in (a.lower, a.upper)),
            )
        ),
        # rows/placed.rs:185, `aligned` (Rows.aligned, through _core), which
        # least_gaps.rs's `framing` and row_places.rs's `frame_rows` read where
        # frames stand alone: the first entry per frame, each a row of its
        # frame; it reads none past them.
        *(
            (f"align.rows[{k}]", n)
            for k, n in enumerate(
                rows.align[: len(rows.frames)]
                if frames and isinstance(rows.align, tuple)
                else ()
            )
        ),
    ]
    for where, name in named:
        if name not in names:
            raise ValueError(f"{field}.{where}: {name!r} names no row")
    for what, listed, gaps, read in (
        # row_places.rs: zip(placed.adjacent, placed.least, strict=True).
        ("least", rows.least, len(rows.adjacent), True),
        # row_places.rs's `stated_gaps`: placed.free or (False,) * len(adjacent),
        # zipped strictly with adjacent: none reads as every gap pinned.
        ("stated", rows.stated, len(rows.adjacent), bool(rows.stated)),
        # row_places.rs: zip(pairwise(frames), placed.frame_gaps, ...,
        # strict=True), where frames stand.
        ("frame_gaps", rows.frame_gaps, max(len(rows.frames) - 1, 0), bool(frames)),
    ):
        if read and len(listed) != gaps:
            raise ValueError(
                f"{field}.{what}: holds {len(listed)}, where the rows have {gaps} gaps"
            )
    return rows


def _decision_message(decision: Decision) -> lowering_pb2.Decision:
    message = lowering_pb2.Decision(
        chosen=[
            lowering_pb2.Chosen(choice=c, option=o) for c, o in decision.chosen.items()
        ],
        row_offsets=[
            lowering_pb2.RowOffset(row=r, offset=x)
            for r, x in decision.row_offsets.items()
        ],
        frame_offsets=[
            lowering_pb2.FrameOffset(frame=f, offset=x)
            for f, x in decision.frame_offsets.items()
        ],
        gaps=decision.gaps,
        orders=[graph_messages.order_message(o) for o in decision.orders],
        apart=decision.apart,
        crossings=_crossings_message(decision.crossings),
        choices=[_choice_message(c) for c in decision.choices],
        targets=[
            lowering_pb2.Target(via=v, cuts=sorted(cuts))
            for v, cuts in decision.targets.items()
        ],
        stated=sorted(decision.stated),
        sides=[
            lowering_pb2.SideDecided(side=_side_message(d.side), open=d.open)
            for d in decision.sides
        ],
        point=[
            lowering_pb2.Coordinate(variable=v, value=x)
            for v, x in decision.point.items()
        ],
    )
    present(message.clusters, _clusters_message(decision.clusters))
    present(message.discovery, _discovery_message(decision.discovery))
    present(message.work, _work_message(decision.work))
    present(message.levels, _levels_message(decision.levels))
    present(message.bounds, _bounds_message(decision.bounds))
    return message


def _decision_of(message: lowering_pb2.Decision, field: str) -> Decision:
    for name in ("clusters", "discovery", "work", "levels", "bounds"):
        required(message, name, field)
    choices = tuple(
        _choice_of(c, f"{field}.choices[{i}]") for i, c in enumerate(message.choices)
    )
    chosen = unique(f"{field}.chosen", ((c.choice, c.option) for c in message.chosen))
    _check_chosen(choices, chosen, field)
    return Decision(
        chosen=chosen,
        row_offsets=unique(
            f"{field}.row_offsets", ((o.row, o.offset) for o in message.row_offsets)
        ),
        frame_offsets=unique(
            f"{field}.frame_offsets",
            ((o.frame, o.offset) for o in message.frame_offsets),
        ),
        gaps=tuple(message.gaps),
        orders=_orders_of(message.orders, f"{field}.orders"),
        apart=tuple(message.apart),
        clusters=_clusters_of(message.clusters, f"{field}.clusters"),
        crossings=members(
            f"{field}.crossings",
            (
                _crossing_of(c, f"{field}.crossings[{i}]")
                for i, c in enumerate(message.crossings)
            ),
        ),
        choices=choices,
        targets=unique(
            f"{field}.targets",
            (
                (t.via, members(f"{field}.targets[{i}].cuts", t.cuts))
                for i, t in enumerate(message.targets)
            ),
        ),
        stated=members(f"{field}.stated", message.stated),
        discovery=_discovery_of(message.discovery, f"{field}.discovery"),
        work=_work_of(message.work, f"{field}.work"),
        levels=_levels_of(message.levels),
        bounds=_bounds_of(message.bounds, f"{field}.bounds"),
        sides=_sides_decided_of(message.sides, f"{field}.sides"),
        point=unique(f"{field}.point", ((c.variable, c.value) for c in message.point)),
    )


def _side_message(side: SideTaken) -> lowering_pb2.SideTaken:
    """A side as a drawing reports it and a decision carries it, its
    relation as an order's statement numbers it."""
    return lowering_pb2.SideTaken(
        via=side.via,
        layer=side.layer,
        other=side.other,
        relation=number_of(_RELATIONS, side.relation, "relation"),
        shape=side.shape,
    )


def _side_of(t: lowering_pb2.SideTaken, at: str) -> tuple[_SideKey, SideTaken]:
    """A side as a drawing reports it and a decision carries it, with its
    key: refused where its relation is UNSPECIFIED or unknown."""
    relation = value_of(_RELATIONS, t.relation, f"{at}.relation")
    shape = t.shape if t.HasField("shape") else None
    return (t.via, t.layer, t.other, shape), SideTaken(
        t.via, t.layer, t.other, relation, shape
    )


def _sides_decided_of(
    message: Iterable[lowering_pb2.SideDecided], field: str
) -> tuple[SideDecided, ...]:
    """The sides that a decision's decide pass took (messages.rs's
    `sides_decided_of`), each read in its fields' order: refused where its
    side is unset, as a drawing's side is read, or its key comes twice."""

    def decided(d: lowering_pb2.SideDecided, at: str) -> tuple[_SideKey, SideDecided]:
        required(d, "side", at)
        key, side = _side_of(d.side, f"{at}.side")
        return key, SideDecided(side, d.open)

    found = unique(field, (decided(d, f"{field}[{i}]") for i, d in enumerate(message)))
    return tuple(found.values())


def _bounds_message(bounds: DecidedBounds) -> lowering_pb2.DecidedBounds:
    return lowering_pb2.DecidedBounds(
        landings=[
            lowering_pb2.LandingBound(
                bound=graph_messages.access_bound_message(b.bound),
                row=b.row,
                row_offset=b.row_offset,
                frame=b.frame,
                frame_offset=b.frame_offset,
            )
            for b in bounds.landings
        ],
        rooms=[
            lowering_pb2.Owned(owner=o, shape=rows_messages.shape_message(s))
            for o, s in bounds.rooms
        ],
    )


def _bounds_of(message: lowering_pb2.DecidedBounds, field: str) -> DecidedBounds:
    """The bounds that a decide pass read (messages.rs's `bounds_of`): each
    landing's bound as a drawing's is read, its variables as they are, which
    the drawing request checks against what it draws, and each room's
    shape."""
    landings = []
    for i, b in enumerate(message.landings):
        at = f"{field}.landings[{i}]"
        required(b, "bound", at)
        landings.append(
            LandingBound(
                nested(f"{at}.bound", graph_messages.access_bound_of_message, b.bound),
                b.row,
                b.row_offset,
                b.frame,
                b.frame_offset,
            )
        )
    rooms = []
    for i, o in enumerate(message.rooms):
        at = f"{field}.rooms[{i}]"
        required(o, "shape", at)
        rooms.append((o.owner, shape_of(o.shape, f"{at}.shape")))
    return DecidedBounds(tuple(landings), tuple(rooms))


def _levels_message(levels: DecidedLevels) -> lowering_pb2.DecidedLevels:
    return lowering_pb2.DecidedLevels(
        wire_length=levels.wire_length, bounded_edges=levels.bounded_edges
    )


def _levels_of(message: lowering_pb2.DecidedLevels) -> DecidedLevels:
    return DecidedLevels(
        wire_length=message.wire_length, bounded_edges=message.bounded_edges
    )


def _work_message(work: Work) -> lowering_pb2.Work:
    message = lowering_pb2.Work(units=work.units)
    for p in work.passes:
        passed = message.passes.add(
            spent=[
                lowering_pb2.Spent(
                    call=number_of(_CALLS, s.call, "call"), calls=s.calls, units=s.units
                )
                for s in p.spent
            ],
            units=p.units,
        )
        # Its field's name, `pass`, is a keyword of Python's.
        setattr(passed, "pass", number_of(_PASSES, p.pass_, "pass"))
    return message


def _work_of(message: lowering_pb2.Work, field: str) -> Work:
    """A request's work, each pass read in the order pass, spent: refused
    where its pass or a call's kind is UNSPECIFIED or unknown, and where a
    kind of call comes twice."""
    passes = []
    for i, p in enumerate(message.passes):
        at = f"{field}.passes[{i}]"
        pass_ = value_of(_PASSES, getattr(p, "pass"), f"{at}.pass")
        spent = unique(
            f"{at}.spent",
            (_spent_of(s, f"{at}.spent[{j}]") for j, s in enumerate(p.spent)),
        )
        passes.append(PassWork(pass_, tuple(spent.values()), p.units))
    return Work(tuple(passes), message.units)


def _objective_message(objective: Objective) -> lowering_pb2.Objective:
    return lowering_pb2.Objective(
        connections_by_one_cut=objective.connections_by_one_cut,
        line_ends=objective.line_ends,
        box_height=objective.box_height,
        box_width=objective.box_width,
        wire_length=objective.wire_length,
        bounded_edges=objective.bounded_edges,
        choices_not_preferred=objective.choices_not_preferred,
    )


def _objective_of(message: lowering_pb2.Objective) -> Objective:
    return Objective(
        connections_by_one_cut=message.connections_by_one_cut,
        line_ends=message.line_ends,
        box_height=message.box_height if message.HasField("box_height") else None,
        box_width=message.box_width if message.HasField("box_width") else None,
        wire_length=message.wire_length,
        bounded_edges=message.bounded_edges,
        choices_not_preferred=message.choices_not_preferred,
    )


def choices_message(choices: Choices) -> lowering_pb2.Choices:
    """A drawing's choices' values as their message: each room's vias in
    its order, each via's cuts sorted, each order as `order` states it,
    each side's relation as an order's statement numbers it, and each gap's
    statement as the rows' message holds one. A drawing's result holds it
    (`Result.choices`), and a stick diagram's report of its choices each
    record of it (ledare/layout/stick/diagram_choices.py)."""
    return lowering_pb2.Choices(
        rooms=[
            lowering_pb2.RoomTaken(
                choice=r.choice,
                vias=[
                    lowering_pb2.RoomVia(via=v.via, net=v.net, cuts=sorted(v.cuts))
                    for v in r.vias
                ],
                way=number_of(_CHOSEN, r.way, "way"),
                mode=number_of(_MODES, r.mode, "mode"),
                free=r.free,
                stated=r.stated,
            )
            for r in choices.rooms
        ],
        orders=[
            lowering_pb2.OrderTaken(
                order=statements_messages.message_of(o.order).ordered,
                open=o.open,
                stated=o.stated,
            )
            for o in choices.orders
        ],
        sides=[_side_message(t) for t in choices.sides],
        gaps=[
            lowering_pb2.GapTaken(
                upper=g.upper,
                lower=g.lower,
                frame=g.frame,
                nm=g.nm,
                stated=rows_messages.gap_message(g.stated),
            )
            for g in choices.gaps
        ],
        frame_gaps=[
            lowering_pb2.FrameGapTaken(
                left=g.left,
                right=g.right,
                nm=g.nm,
                stated=rows_messages.gap_message(g.stated),
            )
            for g in choices.frame_gaps
        ],
    )


def _choices_of(message: lowering_pb2.Choices, field: str) -> Choices:
    """A drawing's choices' values, each read in its fields' order: a room
    refused where a via's cut comes twice, its way or its mode is
    UNSPECIFIED or unknown, or its choice's name comes twice, after the room
    is read, as it keys the rooms; an order refused where it is unset, and
    as its statement's decoding refuses it; a side refused where its
    relation is UNSPECIFIED or unknown, or its via, layer, item and shape
    come twice, after the side is read, as they key the sides; and a gap, between
    rows or frames, refused where its statement is unset, or as the rows'
    decoding refuses a gap. A gap's names aren't held apart, as a room's
    gaps' aren't, nor an order's."""

    def room(r: lowering_pb2.RoomTaken, at: str) -> tuple[str, RoomTaken]:
        vias = tuple(
            RoomVia(v.via, v.net, members(f"{at}.vias[{j}].cuts", v.cuts))
            for j, v in enumerate(r.vias)
        )
        taken = RoomTaken(
            r.choice,
            vias,
            value_of(_CHOSEN, r.way, f"{at}.way"),
            value_of(_MODES, r.mode, f"{at}.mode"),
            r.free,
            r.stated,
        )
        return r.choice, taken

    def order(o: lowering_pb2.OrderTaken, at: str) -> OrderTaken:
        required(o, "order", at)
        statement = statements_pb2.Statement()
        statement.ordered.CopyFrom(o.order)
        found = nested(
            f"{at}.order", statements_messages.statement_of_message, statement
        )
        assert isinstance(found, Ordered), "an order's statement is an order"
        return OrderTaken(found, o.open, o.stated)

    def stated(g: lowering_pb2.GapTaken | lowering_pb2.FrameGapTaken, at: str) -> Gap:
        required(g, "stated", at)
        return nested(f"{at}.stated", rows_messages.gap_of_message, g.stated)

    rooms = unique(
        f"{field}.rooms",
        (room(r, f"{field}.rooms[{i}]") for i, r in enumerate(message.rooms)),
    )
    orders = tuple(
        order(o, f"{field}.orders[{i}]") for i, o in enumerate(message.orders)
    )
    sides = unique(
        f"{field}.sides",
        (_side_of(t, f"{field}.sides[{i}]") for i, t in enumerate(message.sides)),
    )
    return Choices(
        rooms=tuple(rooms.values()),
        orders=orders,
        sides=tuple(sides.values()),
        gaps=tuple(
            GapTaken(g.upper, g.lower, g.frame, g.nm, stated(g, f"{field}.gaps[{i}]"))
            for i, g in enumerate(message.gaps)
        ),
        frame_gaps=tuple(
            FrameGapTaken(g.left, g.right, g.nm, stated(g, f"{field}.frame_gaps[{i}]"))
            for i, g in enumerate(message.frame_gaps)
        ),
    )


def _check_chosen(
    choices: Sequence[CutChoice], chosen: Mapping[str, int], field: str
) -> None:
    """Refuse ``chosen`` unless it takes, for each of ``choices`` and no
    other, an option of its every way (`every_way`), as the draw pass reads
    it, that the choice doesn't leave out, as the decide pass takes none."""
    by_name: dict[str, CutChoice] = {}
    for i, c in enumerate(choices):
        # via_rows.rs: st.out[c.name] and the binaries
        # "$binary.cuts.<name>.<k>", keyed by the choice's name.
        if c.name in by_name:
            raise ValueError(f"{field}.choices[{i}].name: {c.name!r} comes twice")
        by_name[c.name] = c
    for name, option in chosen.items():
        choice = by_name.get(name)
        if choice is None:
            continue  # read by no choice
        every = every_way(choice)
        # passes.rs's `draw_pass`: c.options[chosen[c.name]] of every_way(c): an
        # index past them fails, and one below 0 takes another option.
        if not 0 <= option < len(every.options):
            raise ValueError(
                f"{field}.chosen: {name!r}'s option {option}, where its every way "
                f"has {len(every.options)}"
            )
        taken = way(every.options[option])
        # via_rows.rs: an option whose way its choice leaves out gives no
        # room (`keep`), and the draw pass's choice of that one alone none.
        if taken in every.left_out:
            raise ValueError(
                f"{field}.chosen: {name!r}'s option {option}, {taken or 'one cut'}, "
                "a way that its options leave out"
            )
    for name in by_name:
        # passes.rs's `draw_pass`: chosen[c.name] for each choice.
        if name not in chosen:
            raise ValueError(f"{field}.chosen: none for choice {name!r}")


def _crossings_message(crossings: Iterable[Crossing]) -> list[lowering_pb2.Crossing]:
    """``crossings``' messages, sorted (`_crossing_key`)."""
    return [
        lowering_pb2.Crossing(
            owner=c.owner,
            layer=c.layer,
            band=lowering_pb2.Band(
                statement=c.band.statement,
                row=c.band.row,
                y0=c.band.y0,
                y1=c.band.y1,
                frame=c.band.frame,
            ),
        )
        for c in sorted(crossings, key=_crossing_key)
    ]


def _crossings_of(
    messages: Iterable[lowering_pb2.Crossing], field: str
) -> frozenset[Crossing]:
    return members(
        field, (_crossing_of(c, f"{field}[{i}]") for i, c in enumerate(messages))
    )


def _crossing_of(message: lowering_pb2.Crossing, field: str) -> Crossing:
    required(message, "band", field)
    band = message.band
    return Crossing(
        message.owner,
        message.layer,
        Band(band.statement, band.row, band.y0, band.y1, band.frame),
    )


def _clusters_message(clusters: Clusters) -> lowering_pb2.Clusters:
    pairs = sorted((layer, sorted(vias)) for layer, vias in clusters.pairs)
    return lowering_pb2.Clusters(
        pairs=[lowering_pb2.ClusterPair(layer=layer, vias=v) for layer, v in pairs],
        gaps=[
            lowering_pb2.LayerGap(layer=layer, space=space, past=past)
            for layer, (space, past) in clusters.gaps.items()
        ],
        tight=[
            lowering_pb2.ViaLayer(via=via, layer=layer)
            for via, layer in sorted(clusters.tight)
        ],
        before=[
            lowering_pb2.HeldBefore(
                via=via, layer=layer, holders=sorted(b.holders), crowded=b.crowded
            )
            for (via, layer), b in clusters.before.items()
        ],
    )


def _clusters_of(message: lowering_pb2.Clusters, field: str) -> Clusters:
    """The arrays' rule that ``message`` holds: refused also where a layer
    of a pair of two vias, or of a via held apart from some holders' cuts
    drawn before, has no gaps, which the rule reads there (`Clusters.gap`,
    `Clusters.before_gap`). A pair of other than two vias holds no two
    cuts apart, nor a via of no holders, and each is taken."""
    layers = {g.layer for g in message.gaps}
    read = [
        # results.rs's `Clusters::gap`: self.gaps[a.layer], for a pair of two
        # vias alone.
        *(
            (f"pairs[{i}]", p.layer)
            for i, p in enumerate(message.pairs)
            if len(set(p.vias)) == 2
        ),
        # results.rs's `Clusters::before_gap`: self.gaps[a.layer], where the
        # via is held apart from some holder's cuts; from none it reads no
        # gap.
        *((f"before[{i}]", b.layer) for i, b in enumerate(message.before) if b.holders),
    ]
    for where, layer in read:
        if layer not in layers:
            raise ValueError(
                f"{field}.{where}.layer: {layer!r}, of which gaps holds none"
            )
    return Clusters(
        pairs=members(
            f"{field}.pairs",
            (
                (p.layer, members(f"{field}.pairs[{i}].vias", p.vias))
                for i, p in enumerate(message.pairs)
            ),
            _pair_text,
        ),
        gaps=unique(
            f"{field}.gaps", ((g.layer, (g.space, g.past)) for g in message.gaps)
        ),
        tight=members(f"{field}.tight", ((t.via, t.layer) for t in message.tight)),
        before=unique(
            f"{field}.before",
            (
                (
                    (b.via, b.layer),
                    Before(
                        members(f"{field}.before[{i}].holders", b.holders), b.crowded
                    ),
                )
                for i, b in enumerate(message.before)
            ),
        ),
    )


def _pair_text(pair: tuple[str, frozenset[str]]) -> str:
    """A pair of the arrays' rule as a refusal names it: its layer and its
    vias sorted, which the set's repr would order by their hashes, which
    differ from one process to another."""
    layer, vias = pair
    return repr((layer, sorted(vias)))


def _choice_message(choice: CutChoice) -> lowering_pb2.CutChoice:
    what = f"choice {choice.name!r}'s way"
    message = lowering_pb2.CutChoice(
        name=choice.name,
        members=[
            lowering_pb2.Member(via=via, cuts=sorted(cuts))
            for via, cuts in choice.members
        ],
        options=[
            lowering_pb2.CutOption(
                ways=[
                    lowering_pb2.CutWay(cut=cut, way=number_of(_WAYS, way, what))
                    for cut, way in option
                ]
            )
            for option in choice.options
        ],
        left_out=sorted(number_of(_WAYS, way, what) for way in choice.left_out),
        free=choice.free,
    )
    if choice.axis is not None:
        message.axis = choice.axis
    if choice.line is not None:
        message.line = choice.line
    return message


def _choice_of(message: lowering_pb2.CutChoice, field: str) -> CutChoice:
    """The choice that ``message`` holds: refused also where it has no
    option, or an option has no cut or other cuts than the first's, which
    the decide pass reads as every option's, each option's way its first
    cut's (`every_way`, `way`). Its options' cuts in another order, or ways
    that differ at an option's cuts, are taken: `every_way` reads them so."""
    # `every_way`: choice.options[0].
    if not message.options:
        raise ValueError(f"{field}.options: none, where a choice has one or more")
    cuts = [w.cut for w in message.options[0].ways]
    # `way`: option[0][1], of every option, which have the first's
    # cuts.
    if not cuts:
        raise ValueError(f"{field}.options[0].ways: none, where an option has one")
    for i, o in enumerate(message.options):
        # Stricter than the drawing, which reads the first option's cuts
        # and each option's way alone (`every_way`): options that disagree
        # on their cuts are no decision that the lowering makes, and to
        # read them so would ignore part of what was sent.
        if sorted(w.cut for w in o.ways) != sorted(cuts):
            raise ValueError(
                f"{field}.options[{i}]: its cuts {[w.cut for w in o.ways]}, where "
                f"the first option's are {cuts}"
            )
    return CutChoice(
        message.name,
        tuple(
            (m.via, members(f"{field}.members[{i}].cuts", m.cuts))
            for i, m in enumerate(message.members)
        ),
        tuple(
            tuple(
                (w.cut, value_of(_WAYS, w.way, f"{field}.options[{i}].ways[{j}].way"))
                for j, w in enumerate(o.ways)
            )
            for i, o in enumerate(message.options)
        ),
        message.axis if message.HasField("axis") else None,
        message.line if message.HasField("line") else None,
        members(
            f"{field}.left_out",
            (
                value_of(_WAYS, w, f"{field}.left_out[{i}]")
                for i, w in enumerate(message.left_out)
            ),
        ),
        message.free,
    )


def _discovery_message(discovery: Discovery) -> lowering_pb2.Discovery:
    message = lowering_pb2.Discovery(
        groups=[lowering_pb2.Group(vias=g) for g in discovery.groups]
    )
    for found in discovery.passes:
        passed = message.passes.add()
        # Its field's name, `pass`, is a keyword of Python's.
        setattr(passed, "pass", number_of(_PASSES, found.pass_, "pass"))
        if found.clusters is not None:
            present(passed.clusters, _clusters_message(found.clusters))
        if found.candidates is not None:
            c = found.candidates
            present(
                passed.candidates,
                lowering_pb2.Candidates(
                    forced=[graph_messages.order_message(o) for o in c.forced],
                    pairs=[
                        lowering_pb2.Relations(
                            relations=[graph_messages.order_message(o) for o in p]
                        )
                        for p in c.pairs
                    ],
                    ruled_out=[_ruled_out_message(r) for r in c.ruled_out],
                ),
            )
    return message


def _ruled_out_message(ruled_out: RuledOut) -> lowering_pb2.RuledOut:
    return lowering_pb2.RuledOut(
        items=ruled_out.items,
        relations=[
            lowering_pb2.Ruled(
                order=graph_messages.order_message(r.order),
                conflict=_conflict_message(r.conflict),
            )
            for r in ruled_out.relations
        ],
    )


def _ruled_out_of(
    message: lowering_pb2.RuledOut, field: str, text: bool = False
) -> RuledOut:
    """A pair whose every relation the differences ruled out: refused where
    a relation's order or its conflict is unset, or where the order's or
    the conflict's own conversion refuses it; and where an error's text
    says it (``text``), a conflict whose text can't be written
    (`_check_text`)."""
    relations: list[Ruled] = []
    for i, r in enumerate(message.relations):
        at = f"{field}.relations[{i}]"
        required(r, "order", at)
        order = graph_messages.order_of_message(r.order, f"{at}.order")
        required(r, "conflict", at)
        conflict = _conflict_of(r.conflict, f"{at}.conflict")
        if text:
            _check_text(conflict, f"{at}.conflict")
        relations.append(Ruled(order, conflict))
    return RuledOut(tuple(message.items), tuple(relations))


def _discovery_of(message: lowering_pb2.Discovery, field: str) -> Discovery:
    return Discovery(
        groups=tuple(tuple(g.vias) for g in message.groups),
        passes=tuple(
            _found_of(f, f"{field}.passes[{i}]") for i, f in enumerate(message.passes)
        ),
    )


def _found_of(message: lowering_pb2.Found, field: str) -> Found:
    clusters = None
    if message.HasField("clusters"):
        clusters = _clusters_of(message.clusters, f"{field}.clusters")
    candidates: Candidates | None = None
    if message.HasField("candidates"):
        given = message.candidates
        candidates = Candidates(
            _orders_of(given.forced, f"{field}.candidates.forced"),
            tuple(
                _orders_of(p.relations, f"{field}.candidates.pairs[{i}].relations")
                for i, p in enumerate(given.pairs)
            ),
            tuple(
                _ruled_out_of(r, f"{field}.candidates.ruled_out[{i}]")
                for i, r in enumerate(given.ruled_out)
            ),
        )
    return Found(
        clusters=clusters,
        candidates=candidates,
        pass_=value_of(_PASSES, getattr(message, "pass"), f"{field}.pass"),
    )


def _orders_of(
    messages: Iterable[graph_pb2.SpatialOrder], field: str
) -> tuple[SpatialOrder, ...]:
    return tuple(
        graph_messages.order_of_message(o, f"{field}[{i}]")
        for i, o in enumerate(messages)
    )


def _shapes_of(messages: Iterable[cell_pb2.Shape], field: str) -> tuple[Shape, ...]:
    return tuple(shape_of(s, f"{field}[{i}]") for i, s in enumerate(messages))


def _pin_shape(message: placed_pb2.Pin, field: str) -> Shape:
    required(message, "shape", field)
    return shape_of(message.shape, f"{field}.shape")


def _shape_key(s: Shape) -> tuple[str, str, int, int, int, int, int, bool]:
    """The order of a set's shapes: by layer, net, rectangle, source and
    strip."""
    r = s.rect
    return (s.layer, s.net, r.x0, r.y0, r.x1, r.y1, s.source, s.relaxed_strip)


def _crossing_key(c: Crossing) -> tuple[str, str, str, str, int, int, str]:
    """The order of a decision's crossings: by owner, layer and band."""
    b = c.band
    return (c.owner, c.layer, b.statement, b.row, b.y0, b.y1, b.frame)


def _extent_of(
    message: lowering_pb2.Placed | lowering_pb2.Drawing, field: str
) -> Rect | None:
    """``message``'s extent, None where it is unset."""
    if not message.HasField("extent"):
        return None
    return rect_of(message.extent, f"{field}.extent")


def _room_request_message(room: RoomRequest) -> lowering_pb2.RoomRequest:
    # Its request's values are checked as a first request's; a conflict's
    # factors are decimal, as wide as they are (`_factor_text`).
    held(room.conflict, "room.conflict", unbounded=_FACTORS)
    held(room.orders, "room.orders")
    held(room.crossings, "room.crossings")
    message = lowering_pb2.RoomRequest(
        orders=[graph_messages.order_message(o) for o in room.orders],
        crossings=_crossings_message(room.crossings),
    )
    present(message.request, _request_message(room.request))
    present(message.conflict, _conflict_message(room.conflict))
    return message


def _room_request_of(message: lowering_pb2.RoomRequest, field: str) -> RoomRequest:
    required(message, "request", field)
    required(message, "conflict", field)
    return RoomRequest(
        _request_of(message.request, f"{field}.request"),
        _conflict_of(message.conflict, f"{field}.conflict"),
        _orders_of(message.orders, f"{field}.orders"),
        _crossings_of(message.crossings, f"{field}.crossings"),
    )


def _conflict_message(conflict: Conflict) -> lowering_pb2.Conflict:
    message = lowering_pb2.Conflict(
        rows=[_row_message(r) for r in conflict.rows],
        grid=conflict.grid,
        of=conflict.of,
        stopped=conflict.stopped,
        off_grid=conflict.off_grid,
        chooses=conflict.chooses,
    )
    if conflict.factors is not None:
        factors = lowering_pb2.Factors(
            factors=[_factor_text(f, i) for i, f in enumerate(conflict.factors)]
        )
        present(message.factors, factors)
    return message


def _factor_text(factor: int, i: int) -> str:
    """``factor``, a conflict's ``i``th, in decimal, as `str` writes it:
    refused, before `str()` is asked, where it has more than `_DIGITS`
    digits, which `str()` can't write under CPython's default limit and
    the decoding wouldn't take (`_integer`)."""
    if abs(factor) >= _PAST_DIGITS:
        raise ValueError(
            f"a conflict's factor {i}: more than the {_DIGITS} digits that a "
            "factor may have"
        )
    return str(factor)


def _conflict_of(message: lowering_pb2.Conflict, field: str) -> Conflict:
    rows = tuple(_row_of(r, f"{field}.rows[{i}]") for i, r in enumerate(message.rows))
    factors = None
    if message.HasField("factors"):
        factors = tuple(
            _integer(f, f"{field}.factors.factors[{i}]")
            for i, f in enumerate(message.factors.factors)
        )
        if len(factors) != len(rows):
            raise ValueError(
                f"{field}.factors: {len(factors)} for {len(rows)} rows, one each"
            )
    return Conflict(
        rows,
        message.grid,
        factors,
        message.of,
        message.stopped,
        message.off_grid,
        message.chooses,
    )


def _integer(text: str, field: str) -> int:
    """The integer that ``text`` writes in decimal, as `str` writes it:
    refused where it writes none, or another way, or more digits than
    `_DIGITS`."""
    if not _DECIMAL.fullmatch(text):
        raise ValueError(f"{field}: {text!r}, not an integer in decimal")
    digits = len(text.removeprefix("-"))
    if digits > _DIGITS:
        raise ValueError(
            f"{field}: an integer of {digits} digits, past the {_DIGITS} that a "
            "factor may have"
        )
    return int(text)


def _row_message(row: Row) -> lowering_pb2.ConflictRow:
    message = lowering_pb2.ConflictRow(
        terms=[lowering_pb2.Term(variable=n, coefficient=c) for n, c in row.terms],
        lower=row.lower,
        reason=row.reason,
        names=row.names,
        unit=row.unit,
        source=row.source,
        # Cached properties, which dataclasses.fields() omits: read by name.
        axes=[number_of(_AXES, a, "axis") for a in row.axes],
        edges=[number_of(_ROW_EDGES, e, "edge") for e in row.edges],
    )
    if row.upper is not None:
        message.upper = row.upper
    return message


def _row_of(message: lowering_pb2.ConflictRow, field: str) -> Row:
    row = Row(
        tuple((t.variable, t.coefficient) for t in message.terms),
        message.lower,
        message.upper if message.HasField("upper") else None,
        message.reason,
        tuple(message.names),
        message.unit,
        message.source,
    )
    axes = tuple(
        value_of(_AXES, a, f"{field}.axes[{i}]") for i, a in enumerate(message.axes)
    )
    edges = tuple(
        value_of(_ROW_EDGES, e, f"{field}.edges[{i}]")
        for i, e in enumerate(message.edges)
    )
    # The row's own, which its terms give (`Row.axes`, `Row.edges`).
    if axes != row.axes:
        raise ValueError(
            f"{field}.axes: {list(axes)}, but its terms give {list(row.axes)}"
        )
    if edges != row.edges:
        raise ValueError(
            f"{field}.edges: {list(edges)}, but its terms give {list(row.edges)}"
        )
    return row


def _room_message(room: Room) -> lowering_pb2.Room:
    message = lowering_pb2.Room(
        of=room.of,
        frames=[
            lowering_pb2.FrameGap(
                left=g.left, right=g.right, placed=g.placed, least=g.least, free=g.free
            )
            for g in room.frames
        ],
        framed=room.framed,
    )
    if room.gaps is not None:
        gaps = [
            lowering_pb2.RowGap(
                upper=g.upper,
                lower=g.lower,
                placed=g.placed,
                least=g.least,
                free=g.free,
                frame=g.frame,
            )
            for g in room.gaps
        ]
        present(message.gaps, lowering_pb2.RowGaps(gaps=gaps))
    if room.conflict is not None:
        present(message.conflict, _conflict_message(room.conflict))
    if room.undetermined is not None:
        undetermined = lowering_pb2.Undetermined()
        if room.undetermined.names is not None:
            names = lowering_pb2.Names(names=room.undetermined.names)
            present(undetermined.unanchored, names)
        present(message.undetermined, undetermined)
    return message


def _room_of(message: lowering_pb2.Room, field: str) -> Room:
    gaps = None
    if message.HasField("gaps"):
        gaps = tuple(
            RowGap(g.upper, g.lower, g.placed, g.least, g.free, g.frame)
            for g in message.gaps.gaps
        )
    undetermined = None
    if message.HasField("undetermined"):
        u = message.undetermined
        names = tuple(u.unanchored.names) if u.HasField("unanchored") else None
        undetermined = Undetermined(names)
    room = Room(
        gaps,
        of=message.of,
        conflict=_conflict_of(message.conflict, f"{field}.conflict")
        if message.HasField("conflict")
        else None,
        frames=tuple(
            FrameGap(g.left, g.right, g.placed, g.least, g.free) for g in message.frames
        ),
        framed=message.framed,
        undetermined=undetermined,
    )
    if room.conflict is not None and _described(room):
        _check_text(room.conflict, f"{field}.conflict")
    return room


def _drawn_message(drawn: Drawn) -> lowering_pb2.Drawn:
    shape = rows_messages.shape_message
    message = lowering_pb2.Drawn(
        points=[lowering_pb2.DrawnPoint(name=n, x=x, y=y) for n, x, y in drawn.points],
        shapes=[lowering_pb2.Owned(owner=o, shape=shape(s)) for o, s in drawn.shapes],
        constraints=drawn.constraints,
        runs=[lowering_pb2.Run(name=n, segments=s) for n, s in drawn.runs],
        access_bounds=[
            graph_messages.access_bound_message(b) for b in drawn.access_bounds
        ],
        orders=[graph_messages.order_message(o) for o in drawn.orders],
        pins=[lowering_pb2.NetShape(net=n, shape=shape(s)) for n, s in drawn.pins],
        to_edges=[
            lowering_pb2.ToEdge(
                segment=g, side=number_of(_SIDES, side, "side"), shape=shape(s)
            )
            for g, side, s in drawn.to_edges
        ],
        meeting=[
            lowering_pb2.Meeting(side=number_of(_SIDES, side, "side"), shape=shape(s))
            for side, s in drawn.meeting
        ],
        kept=[statements_messages.message_of(s) for s in drawn.kept],
        cuts_kept=[lowering_pb2.CutKept(choice=c, why=w) for c, w in drawn.cuts_kept],
        vias_found=sorted(drawn.vias_found),
        named_cuts=[
            cell_pb2.NamedCut(via=c.via, cut=shape(c.cut)) for c in drawn.named_cuts
        ],
        orders_found=[statements_messages.message_of(o) for o in drawn.orders_found],
        end_rooms=[
            lowering_pb2.Owned(owner=o, shape=shape(s)) for o, s in drawn.end_rooms
        ],
    )
    present(message.discovery, _discovery_message(drawn.discovery))
    present(message.objective, _objective_message(drawn.objective))
    if drawn.decided is not None:
        present(message.decided, _levels_message(drawn.decided))
    message.decided_points.extend(
        lowering_pb2.DrawnPoint(name=n, x=x, y=y) for n, x, y in drawn.decided_points
    )
    present(message.work, _work_message(drawn.work))
    present(message.choices, choices_message(drawn.choices))
    return message


def _drawn_of(message: lowering_pb2.Drawn, field: str) -> Drawn:
    for name in ("discovery", "objective", "work", "choices"):
        required(message, name, field)

    def statements(name: str) -> list[Stated]:
        return [
            nested(f"{field}.{name}[{i}]", statements_messages.statement_of_message, s)
            for i, s in enumerate(getattr(message, name))
        ]

    def ordered(name: str) -> tuple[Ordered, ...]:
        found: list[Ordered] = []
        for i, s in enumerate(statements(name)):
            if not isinstance(s, Ordered):
                raise ValueError(
                    f"{field}.{name}[{i}]: {type(s).__name__}, not an order"
                )
            found.append(s)
        return tuple(found)

    kept: list[Spaced | Widened | SameMetal] = []
    for i, s in enumerate(statements("kept")):
        if not isinstance(s, (Spaced, Widened, SameMetal)):
            raise ValueError(
                f"{field}.kept[{i}]: {type(s).__name__}, not a spacing, a width "
                "or a statement of the same metal"
            )
        kept.append(s)

    def held(
        m: lowering_pb2.Owned
        | lowering_pb2.NetShape
        | lowering_pb2.ToEdge
        | lowering_pb2.Meeting,
        at: str,
    ) -> Shape:
        required(m, "shape", at)
        return shape_of(m.shape, f"{at}.shape")

    return Drawn(
        points=tuple((p.name, p.x, p.y) for p in message.points),
        shapes=tuple(
            (o.owner, held(o, f"{field}.shapes[{i}]"))
            for i, o in enumerate(message.shapes)
        ),
        constraints=message.constraints,
        runs=tuple((r.name, tuple(r.segments)) for r in message.runs),
        access_bounds=tuple(
            nested(
                f"{field}.access_bounds[{i}]", graph_messages.access_bound_of_message, b
            )
            for i, b in enumerate(message.access_bounds)
        ),
        orders=_orders_of(message.orders, f"{field}.orders"),
        pins=tuple(
            (p.net, held(p, f"{field}.pins[{i}]")) for i, p in enumerate(message.pins)
        ),
        to_edges=tuple(
            (
                e.segment,
                value_of(_SIDES, e.side, f"{field}.to_edges[{i}].side"),
                held(e, f"{field}.to_edges[{i}]"),
            )
            for i, e in enumerate(message.to_edges)
        ),
        meeting=tuple(
            (
                value_of(_EDGES, m.side, f"{field}.meeting[{i}].side"),
                held(m, f"{field}.meeting[{i}]"),
            )
            for i, m in enumerate(message.meeting)
        ),
        kept=tuple(kept),
        cuts_kept=tuple((c.choice, c.why) for c in message.cuts_kept),
        vias_found=members(f"{field}.vias_found", message.vias_found),
        named_cuts=tuple(
            NamedCut(c.via, _named_cut_shape(c, f"{field}.named_cuts[{i}]"))
            for i, c in enumerate(message.named_cuts)
        ),
        orders_found=ordered("orders_found"),
        end_rooms=tuple(
            (o.owner, held(o, f"{field}.end_rooms[{i}]"))
            for i, o in enumerate(message.end_rooms)
        ),
        discovery=_discovery_of(message.discovery, f"{field}.discovery"),
        objective=_objective_of(message.objective),
        decided=(_levels_of(message.decided) if message.HasField("decided") else None),
        decided_points=tuple((p.name, p.x, p.y) for p in message.decided_points),
        work=_work_of(message.work, f"{field}.work"),
        choices=_choices_of(message.choices, f"{field}.choices"),
    )


def _named_cut_shape(message: cell_pb2.NamedCut, field: str) -> Shape:
    """A named cut's shape, required."""
    required(message, "cut", field)
    return shape_of(message.cut, f"{field}.cut")


def _error_of(message: lowering_pb2.Failure, field: str) -> ValueError:
    which = message.WhichOneof("failure")
    if which == "conflict":
        return _constraint_error_of(message.conflict, f"{field}.conflict")
    if which == "unanchored":
        return _unanchored_of(message.unanchored, f"{field}.unanchored")
    if which == "box_dependent":
        return BoxDependent(tuple(message.box_dependent.names))
    if which == "unproven":
        return _unproven_of(message.unproven, f"{field}.unproven")
    if which == "work_limit":
        return _work_limit_of(message.work_limit, f"{field}.work_limit")
    if which == "refused":
        refused = message.refused
        kind = value_of(_REFUSED, refused.kind, f"{field}.refused.kind")
        return kind(refused.text)
    if which == "invalid":
        invalid = message.invalid
        kind = value_of(_INVALID, invalid.kind, f"{field}.invalid.kind")
        return kind(invalid.text)
    raise ValueError(f"{field}: its failure is unset")


def _work_limit_message(error: WorkLimit) -> lowering_pb2.WorkLimit:
    """``error``'s record as its message: whether it is the budget's, of the
    limit that it met, which the message holds beside it; what met it; the
    limit, in its field of the oneof; the pass; what each kind of the calls
    spent, in its order; and what the pass left open, where it holds it."""
    limit = error.limit
    message = lowering_pb2.WorkLimit(
        out_of_budget=limit.met == "budget",
        what=error.what,
        spent=[
            lowering_pb2.Spent(
                call=number_of(_CALLS, s.call, "call"), calls=s.calls, units=s.units
            )
            for s in error.spent
        ],
    )
    # Its field's name, `pass`, is a keyword of Python's.
    setattr(message, "pass", number_of(_PASSES, error.pass_, "pass"))
    if limit.met == "work":
        message.work = limit.value
    elif limit.met == "conflicts":
        message.conflicts = int(limit.value)
    else:
        message.budget = limit.value
    if error.open_ is not None:
        present(message.open, _open_choices_message(error.open_))
    return message


def _open_choices_message(open_: OpenChoices) -> lowering_pb2.OpenChoices:
    """What a pass left open as its message, each field as the record holds
    it."""
    return lowering_pb2.OpenChoices(
        rooms=open_.rooms,
        heuristic_rooms=open_.heuristic_rooms,
        order_kinds=[
            lowering_pb2.OrderKinds(
                first=g.first, second=g.second, pairs=g.pairs, relations=g.relations
            )
            for g in open_.order_kinds
        ],
        pairs=[
            lowering_pb2.OpenPair(items=p.items, relations=p.relations)
            for p in open_.pairs
        ],
        row_gaps=open_.row_gaps,
        frame_gaps=open_.frame_gaps,
        pad_sides=open_.pad_sides,
        frame_sides=open_.frame_sides,
        same_metal=open_.same_metal,
        latch_up_steps=open_.latch_up_steps,
    )


# The limit that a work limit's message holds, by its field of the oneof,
# as its words name it where `out_of_budget` gainsays it.
_LIMITS: dict[str, tuple[Met, str]] = {
    "work": ("work", "a solve's work limit"),
    "conflicts": ("conflicts", "a solve's conflict limit"),
    "budget": ("budget", "the budget"),
}


def _work_limit_of(message: lowering_pb2.WorkLimit, field: str) -> WorkLimit:
    """The work limit that ``message`` holds, of its class (`WorkLimit.of`),
    read in the order limit, out of budget, pass, spent, open: refused where
    its limit is unset, where ``out_of_budget`` gainsays the limit, where its
    pass or a call's kind is UNSPECIFIED or unknown, where a kind of call
    comes twice, and as its open choices are (`_open_choices_of`)."""
    which = message.WhichOneof("limit")
    if which is None:
        raise ValueError(f"{field}: its limit is unset")
    met, said = _LIMITS[which]
    if message.out_of_budget != (met == "budget"):
        flag = "true" if message.out_of_budget else "false"
        raise ValueError(f"{field}.out_of_budget: {flag}, but its limit is {said}")
    limit = Limit(met, getattr(message, which))
    pass_ = value_of(_PASSES, getattr(message, "pass"), f"{field}.pass")
    spent = unique(
        f"{field}.spent",
        (_spent_of(s, f"{field}.spent[{i}]") for i, s in enumerate(message.spent)),
    )
    open_ = (
        _open_choices_of(message.open, f"{field}.open")
        if message.HasField("open")
        else None
    )
    return WorkLimit.of(pass_, message.what, limit, tuple(spent.values()), open_)


def _open_choices_of(message: lowering_pb2.OpenChoices, field: str) -> OpenChoices:
    """What a pass left open, each field as ``message`` holds it, its
    groups' kinds by their words: refused where a word names no kind of
    item, first then second, group by group, and where a group of two kinds
    comes twice, either way round, as a group is of its two kinds
    unordered, which the refusal names in their order (``KINDS``)."""
    groups = unique(
        f"{field}.order_kinds",
        (
            _order_kinds_of(g, f"{field}.order_kinds[{i}]")
            for i, g in enumerate(message.order_kinds)
        ),
    )
    return OpenChoices(
        rooms=tuple(message.rooms),
        heuristic_rooms=message.heuristic_rooms,
        order_kinds=tuple(groups.values()),
        pairs=tuple(OpenPair(tuple(p.items), p.relations) for p in message.pairs),
        row_gaps=message.row_gaps,
        frame_gaps=message.frame_gaps,
        pad_sides=message.pad_sides,
        frame_sides=message.frame_sides,
        same_metal=message.same_metal,
        latch_up_steps=message.latch_up_steps,
    )


def _order_kinds_of(
    message: lowering_pb2.OrderKinds, field: str
) -> tuple[tuple[Kind, Kind], OrderKinds]:
    """A group of pairs keyed by its two kinds in their order, either way
    round as the message gives them: refused where a word names no kind of
    item, the first's first."""
    first = _kind_of(message.first, f"{field}.first")
    second = _kind_of(message.second, f"{field}.second")
    low, high = sorted((first, second), key=KINDS.index)
    return (low, high), OrderKinds(first, second, message.pairs, message.relations)


def _kind_of(word: str, field: str) -> Kind:
    """The kind of item that ``word`` names: refused where it names none."""
    for kind in KINDS:
        if kind == word:
            return kind
    raise ValueError(f"{field}: {word!r} names no kind of item")


def _spent_of(message: lowering_pb2.Spent, field: str) -> tuple[Call, Spent]:
    """What one kind of calls spent, by its kind: refused where the kind is
    UNSPECIFIED or unknown."""
    call = value_of(_CALLS, message.call, f"{field}.call")
    return call, Spent(call, message.calls, message.units)


def _constraint_unheld(error: ConstraintError) -> str:
    """Why ``error``'s message can't hold it, in the order in which the
    message takes its values: a row of its conflict whose bound passes the
    64 bits in which a conflict's message holds it, as a conflict that the
    keep-off's choices explain may hold one (keep_off.rs's `Rounds::explained`),
    or a crossing whose band passes them (`band_unheld`); "" where each
    fits. A value derived from the request that the lowering doesn't take
    (decisions/routing.md, "The lowering's requests and its results
    ... are messages ..."), refused where the message would take it, so
    that a caller that catches the error and reads only its crossings, as
    a room's search does, reads them as before."""
    for row in error.conflict.rows if error.conflict is not None else ():
        for bound in (row.lower, row.upper):
            if bound is not None and not in_64_bits(bound):
                return (
                    f"{row.reason}: a bound of {bound} grid steps, past the 64 bits "
                    "in which a conflict's message holds it"
                )
    return band_unheld(error.crossings) if error.crossings is not None else ""


def _constraint_failure_message(
    error: ConstraintError,
) -> lowering_pb2.ConstraintFailure:
    message = lowering_pb2.ConstraintFailure(
        reason=error.reason,
        lead=number_of(_LEADS, error.lead, "lead"),
        notes=error.notes,
        orders=[graph_messages.order_message(o) for o in error.orders],
    )
    if error.kind is not None:
        message.held = number_of(_HELD, error.kind, "kind")
    if error.conflict is not None:
        present(message.conflict, _conflict_message(error.conflict))
    if error.crossings is not None:
        crossings = lowering_pb2.Crossings(
            crossings=_crossings_message(error.crossings)
        )
        present(message.crossings, crossings)
    return message


def _constraint_error_of(
    message: lowering_pb2.ConstraintFailure, field: str
) -> ConstraintError:
    kind = None
    if message.HasField("held"):
        kind = value_of(_HELD, message.held, f"{field}.held")
    conflict = None
    if message.HasField("conflict"):
        conflict = _conflict_of(message.conflict, f"{field}.conflict")
    if kind is None and conflict is None:
        # Its text is its conflict's, or with none its kind's.
        raise ValueError(f"{field}: neither held nor conflict is set")
    lead = value_of(_LEADS, message.lead, f"{field}.lead")
    if kind is None and conflict is not None:
        _check_text(conflict, f"{field}.conflict")
    error = ConstraintError(
        kind,
        conflict,
        reason=message.reason,
        lead=lead,
        notes=tuple(message.notes),
    )
    error.orders = _orders_of(message.orders, f"{field}.orders")
    if message.HasField("crossings"):
        error.crossings = _crossings_of(
            message.crossings.crossings, f"{field}.crossings.crossings"
        )
    return error


def _check_text(conflict: Conflict, field: str) -> None:
    """Refuse ``conflict`` where the text that describes it can't be
    written (`Conflict.describe`), in the order that the text reads it:
    where the excess that its factors add up to, which its head says, is
    past a float's range in um (metric.py's `_um`); then where, of each row
    that the text shows, a choice's binary whose option the text numbers
    ends with no number (`_option`, which `_relation` reads: of a row of a
    choice's binaries alone, its first and its last; of a row of an option,
    the one)."""
    says_excess = conflict.factors is not None and not (
        conflict.stopped or conflict.chooses or conflict.off_grid
    )
    if says_excess:
        try:
            conflict.excess * conflict.grid / 1000
        except OverflowError:
            raise ValueError(
                f"{field}.factors: they add up to an excess past a float's range "
                "in um, in which the error's text says it"
            ) from None
    for i, row in enumerate(conflict.rows[: conflict.shown]):
        chosen = [j for j, (n, _) in enumerate(row.terms) if n.startswith(CHOICE)]
        if chosen and len(chosen) == len(row.terms):
            read = [chosen[0], chosen[-1]]
        elif len(chosen) == 1:
            read = chosen
        else:
            read = []
        for j in read:
            name = row.terms[j][0]
            if option_number(name) is None:
                raise ValueError(
                    f"{field}.rows[{i}].terms[{j}].variable: {name!r}, a choice's "
                    "binary without its option's number, which the error's text "
                    "reads"
                )


def _described(room: Room) -> bool:
    """Whether a text describes ``room``'s conflict: an error led by it,
    where the room has no gaps (`ConstraintError.whatever_the_gaps`), or the
    room's own, where it is determined and no gap widens (`Room.describe`:
    of the frames too, where they stand side by side)."""
    if room.gaps is None:
        return True
    if room.undetermined is not None:
        return False
    gaps = (*room.gaps, *(room.frames if room.framed else ()))
    return not any(g.least > g.placed for g in gaps)


def _unanchored_of(message: lowering_pb2.Unanchored, field: str) -> Unanchored:
    points = tuple(
        (p.point, value_of(_AXES, p.axis, f"{field}.points[{i}].axis"))
        for i, p in enumerate(message.points)
    )
    # Their own, which the names give (`point_of`).
    given = tuple(point_of(n) for n in message.names)
    if points != given:
        raise ValueError(
            f"{field}.points: {list(points)}, but its names give {list(given)}"
        )
    return Unanchored(tuple(message.names))


def _unproven_message(error: Unproven) -> lowering_pb2.Unproven:
    message = lowering_pb2.Unproven(
        lacks=[
            lowering_pb2.Lack(
                first=k.first,
                first_layer=k.first_layer,
                second=k.second,
                second_layer=k.second_layer,
                first_fill=k.first_fill,
                second_fill=k.second_fill,
                ruled_out=k.ruled_out,
            )
            for k in error.lacks
        ],
        others=error.others,
    )
    if error.ruled_out is not None:
        present(message.ruled_out, _ruled_out_message(error.ruled_out))
    lacking = error.lacking
    if isinstance(lacking, Corner):
        corner = lowering_pb2.Corner(
            first=lacking.first,
            second=lacking.second,
            layer=lacking.layer,
            net=lacking.net,
            distance=lacking.distance,
            kind=number_of(_CORNERS, lacking.kind, "corner's kind"),
            figure=lacking.figure,
        )
        present(message.corner, corner)
    elif isinstance(lacking, Unfilled):
        unfilled = lowering_pb2.Unfilled(
            first=lacking.first,
            first_net=lacking.first_net,
            second=lacking.second,
            second_net=lacking.second_net,
            layer=lacking.layer,
            gap=lacking.gap,
            space=lacking.space,
            fill=lacking.fill,
            least=lacking.least,
        )
        if lacking.across is not None:
            unfilled.across = lacking.across
        present(message.unfilled, unfilled)
    else:
        unseparated = lowering_pb2.Unseparated(
            first=lacking.first,
            first_layer=lacking.first_layer,
            first_net=lacking.first_net,
            second=lacking.second,
            second_layer=lacking.second_layer,
            second_net=lacking.second_net,
            by=number_of(_BY, lacking.by, "separation's by"),
            gap=lacking.gap,
            statement=lacking.statement,
            one_net=lacking.one_net,
            cell=lacking.cell,
        )
        present(message.unseparated, unseparated)
    return message


def _unproven_of(message: lowering_pb2.Unproven, field: str) -> Unproven:
    which = message.WhichOneof("lacking")
    lacking: Lacking
    if which == "corner":
        c = message.corner
        lacking = Corner(
            c.first,
            c.second,
            c.layer,
            c.net,
            c.distance,
            value_of(_CORNERS, c.kind, f"{field}.corner.kind"),
            c.figure,
        )
    elif which == "unfilled":
        u = message.unfilled
        lacking = Unfilled(
            u.first,
            u.first_net,
            u.second,
            u.second_net,
            u.layer,
            u.gap,
            u.space,
            u.fill,
            u.across if u.HasField("across") else None,
            u.least,
        )
    elif which == "unseparated":
        s = message.unseparated
        lacking = Unseparated(
            s.first,
            s.first_layer,
            s.first_net,
            s.second,
            s.second_layer,
            s.second_net,
            value_of(_BY, s.by, f"{field}.unseparated.by"),
            s.gap,
            s.statement,
            s.one_net,
            s.cell,
        )
    else:
        raise ValueError(
            f"{field}: its lacking (corner, unfilled or unseparated) is unset"
        )
    lacks = tuple(
        Lack(
            k.first,
            k.first_layer,
            k.second,
            k.second_layer,
            k.first_fill,
            k.second_fill,
            k.ruled_out,
        )
        for k in message.lacks
    )
    ruled_out = None
    if message.HasField("ruled_out"):
        ruled_out = _ruled_out_of(message.ruled_out, f"{field}.ruled_out", text=True)
    return Unproven(lacking, lacks, message.others, ruled_out)
