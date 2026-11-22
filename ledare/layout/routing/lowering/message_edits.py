"""Edits of the lowering's hand-written messages, testdata/drawing.txtpb's
drawing request and testdata/rows.txtpb's rows, that their decoding
refuses, each with words of its refusal, or takes: messages_test and
rows_messages_test hold the caller's side's decoding to them (messages.py,
rows_messages.py). The refusals name the field and come in the decoding's
order: a message left unset that a record requires, an enum
UNSPECIFIED or unknown, a key or a member that comes twice, a rectangle
unset or empty and a shape's source unknown, and after the field that holds
it what the statements', the graph's and the rows' own conversions refuse,
and what the lowering would read wrongly or fail on (`misread`). Of two
refusals, the first that the decoding meets is the one that it makes;
some edits make two to show which."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from ledare.layout import cell_pb2, statements_pb2
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.rows import placed_pb2

Edit = Callable[[lowering_pb2.Drawing], object]
RowsEdit = Callable[[placed_pb2.Rows], object]

_RECT = cell_pb2.Rect(x0=0, y0=0, x1=10, y1=10)


def _number(number: int) -> Any:
    """An enum's number, as a repeated enum field takes it, whatever value
    its type names."""
    return number


def misread(first: str, decision: str) -> list[tuple[Edit, str]]:
    """Edits of the written drawing request that its records could hold but
    that the lowering would read wrongly or fail on, each with its refusal:
    indexes out of range, lists that must hold one or more, names that name
    nothing, and lists of another length than what they list."""
    placed = f"{first}.placed.native_rows"
    rect = _RECT
    return [
        (
            lambda m: setattr(m.decision.chosen[0], "option", -1),
            f"{decision}.chosen: 'v''s option -1, where its every way has 3",
        ),
        (
            lambda m: setattr(m.decision.chosen[0], "option", 3),
            f"{decision}.chosen: 'v''s option 3, where its every way has 3",
        ),
        (
            lambda m: setattr(m.decision.chosen[0], "option", 1),
            f"{decision}.chosen: 'v''s option 1, y, a way that its options leave out",
        ),
        (
            lambda m: m.decision.chosen.__delitem__(1),
            f"{decision}.chosen: none for choice 'u'",
        ),
        (
            lambda m: m.decision.choices.add().CopyFrom(m.decision.choices[0]),
            f"{decision}.choices[2].name: 'v' comes twice",
        ),
        (
            lambda m: m.decision.choices[0].ClearField("options"),
            f"{decision}.choices[0].options: none, where a choice has one",
        ),
        (
            lambda m: m.decision.choices[0].options[0].ClearField("ways"),
            f"{decision}.choices[0].options[0].ways: none",
        ),
        (
            lambda m: setattr(m.decision.choices[0].options[1].ways[0], "cut", "v2"),
            f"{decision}.choices[0].options[1]: its cuts ['v2'], where the "
            "first option's are ['via1']",
        ),
        (
            lambda m: setattr(m.decision.clusters.pairs[0], "layer", "via3"),
            f"{decision}.clusters.pairs[0].layer: 'via3', of which gaps holds none",
        ),
        (
            lambda m: setattr(m.decision.clusters.before[0], "layer", "via2"),
            f"{decision}.clusters.before[0].layer: 'via2'",
        ),
        (
            lambda m: m.decision.discovery.passes[1].clusters.pairs.add(
                layer="via1", vias=["u", "v"]
            ),
            f"{decision}.discovery.passes[1].clusters.pairs[0].layer: 'via1'",
        ),
        (
            lambda m: m.first.placed.ClearField("native_rows"),
            f"{placed}: unset, where a drawing request's first request places",
        ),
        (
            lambda m: setattr(m.native_rows.rows[0], "name", "lower"),
            "drawing.native_rows.rows: ['lower'], where the first request's "
            "are ['upper'], in their order",
        ),
        (
            # The decision's offsets name the first request's rows and
            # frames: a row that it doesn't place, and a frame, of none
            # where its rows stand in none, though a row is so named.
            lambda m: m.decision.row_offsets.add(row="lower"),
            f"{decision}.row_offsets[1].row: 'lower' names no row",
        ),
        (
            lambda m: m.decision.frame_offsets.add(frame="upper", offset=-4000),
            f"{decision}.frame_offsets[0].frame: 'upper' names no frame",
        ),
        (
            lambda m: m.native_rows.owners.add(shape=3, row="upper"),
            "drawing.native_rows: owners: shape 3 of 0 shapes is none of them",
        ),
        (
            lambda m: m.first.placed.native_rows.shapes.add(
                layer="m1", rect=rect, source=99
            ),
            f"{placed}: shapes[0].source: unknown value 99",
        ),
        (
            lambda m: (
                m.first.placed.native_rows.frames.add(
                    name="f", rows=["upper"], envelope=rect, extent=rect
                ),
                setattr(m.first.placed.native_rows.rows[0], "frame", "left"),
            ),
            f"{placed}.rows[0].frame: 'left' names no frame",
        ),
        (
            lambda m: (
                m.first.placed.native_rows.frames.add(
                    name="f", rows=["upper"], envelope=rect, extent=rect
                ),
                setattr(m.first.placed.native_rows.rows[0], "frame", "f"),
                m.first.placed.native_rows.align.rows.rows.append("gone"),
            ),
            f"{placed}.align.rows[0]: 'gone' names no row",
        ),
        (
            lambda m: m.first.placed.native_rows.anchors.add(name="pa", row="no"),
            f"{placed}.anchors[0].row: 'no' names no row",
        ),
        (
            lambda m: m.first.placed.native_rows.reaches.add(
                lower="upper", upper="gone", most=1
            ),
            f"{placed}.reaches[0]: 'gone' names no row",
        ),
        (
            lambda m: m.first.placed.native_rows.least.append(100),
            f"{placed}.least: holds 1, where the rows have 0 gaps",
        ),
        (
            lambda m: (
                m.first.placed.native_rows.frames.add(
                    name="f", rows=["upper"], envelope=rect, extent=rect
                ),
                setattr(m.first.placed.native_rows.rows[0], "frame", "f"),
                m.first.placed.native_rows.frame_gaps.add(nm=0),
            ),
            f"{placed}.frame_gaps: holds 1, where the rows have 0 gaps",
        ),
        *_misread_more(placed),
    ]


def _misread_more(placed: str) -> list[tuple[Edit, str]]:
    """More of what the lowering would misread of the first request's rows,
    each name that it reads and each list's length: an owner's row, a
    step's reach and apart, a frame's last row, a second row's gap that
    ``least`` leaves out, and ``stated`` of another length than the gaps."""

    def at(m: lowering_pb2.Drawing) -> placed_pb2.Rows:
        return m.first.placed.native_rows

    def lower(m: lowering_pb2.Drawing) -> None:
        at(m).rows.add(name="lower", offset=0, envelope=_RECT)

    return [
        (
            lambda m: (
                at(m).shapes.add(layer="m1", rect=_RECT),
                at(m).owners.add(shape=0, row="gone"),
            ),
            f"{placed}.owners[0].row: 'gone' names no row",
        ),
        (
            lambda m: (
                at(m)
                .stepped.add(row="upper")
                .steps.add(
                    reach=placed_pb2.Reach(lower="upper", upper="upper"),
                    apart=[placed_pb2.Apart(lower="upper", upper="no")],
                )
            ),
            f"{placed}.stepped[0].steps[0]: 'no' names no row",
        ),
        (
            lambda m: (
                at(m)
                .stepped.add(row="upper")
                .steps.add(reach=placed_pb2.Reach(lower="none", upper="upper"))
            ),
            f"{placed}.stepped[0].steps[0]: 'none' names no row",
        ),
        (
            lambda m: (
                at(m).frames.add(
                    name="f", rows=["upper", "gone"], envelope=_RECT, extent=_RECT
                ),
                setattr(at(m).rows[0], "frame", "f"),
            ),
            f"{placed}.frames[0].rows: 'gone' names no row",
        ),
        (lower, f"{placed}.least: holds 0, where the rows have 1 gaps"),
        (
            lambda m: (lower(m), at(m).least.append(0), at(m).stated.add(at_least=-5)),
            f"{placed}: at_least(-5): a gap is nonnegative integer nanometres",
        ),
        (
            lambda m: at(m).stated.add(nm=0),
            f"{placed}.stated: holds 1, where the rows have 0 gaps",
        ),
        (
            lambda m: (
                at(m).reaches.add(lower="gone", upper="upper"),
                at(m).anchors.add(name="pa", row="no"),
            ),
            f"{placed}.anchors[0].row: 'no' names no row",
        ),
        (
            lambda m: at(m).pins.add(name="p"),
            f"{placed}: pins[0].shape.rect: empty rectangle (0, 0)-(0, 0) um",
        ),
    ]


# The written decision's first pass's relation ruled out, after the field
# that holds the decision.
_RULED = "{}.discovery.passes[0].candidates.ruled_out[0].relations[0]"


def _ruled(m: lowering_pb2.Drawing) -> lowering_pb2.Ruled:
    """The written decision's first pass's relation ruled out."""
    return m.decision.discovery.passes[0].candidates.ruled_out[0].relations[0]


def _unnumbered_ruled(m: lowering_pb2.Drawing) -> None:
    """The written decision's relation ruled out, its first row's first
    variable a choice's binary without its option's number, of no axis."""
    row = _ruled(m).conflict.rows[0]
    row.terms[0].variable = "$choice.v.x"
    row.axes[0] = lowering_pb2.ConflictRow.AXIS_NONE


def refused(first: str, decision: str) -> list[tuple[Edit, str]]:
    """Edits of the written drawing request that the way back refuses, each
    with words of its refusal, ``first`` and ``decision`` the fields that
    hold the first request and the decision: what the records can't hold,
    then what the lowering would misread (`misread`)."""
    placed = f"{first}.placed"
    graph = f"{first}.graph: graph"
    shape = (
        "Shape(layer='m1', rect=Rect(x0=-100, y0=300, x1=100, y1=600), net='a', "
        "source={}, relaxed_strip=False)"
    )
    return [
        (lambda m: m.ClearField("decision"), "drawing.decision: unset"),
        (lambda m: m.ClearField("native_rows"), "drawing.native_rows: unset"),
        (lambda m: m.first.ClearField("graph"), f"{first}.graph: unset"),
        (lambda m: m.first.ClearField("rules"), f"{first}.rules: unset"),
        (lambda m: m.first.ClearField("circuit"), f"{first}.circuit: unset"),
        (lambda m: m.first.ClearField("placed"), f"{first}.placed: unset"),
        (
            lambda m: (m.first.ClearField("graph"), m.first.ClearField("rules")),
            f"{first}.rules: unset",
        ),
        (
            lambda m: m.first.circuit.ClearField("module"),
            f"{first}.circuit.module: unset",
        ),
        (
            lambda m: m.decision.ClearField("clusters"),
            f"{decision}.clusters: unset",
        ),
        (
            lambda m: m.decision.crossings[0].ClearField("band"),
            f"{decision}.crossings[0].band: unset",
        ),
        (
            lambda m: setattr(m.first, "completion", 0),
            f"{first}.completion: unspecified",
        ),
        (
            lambda m: setattr(m.first, "completion", 7),
            f"{first}.completion: unknown value 7",
        ),
        (
            lambda m: setattr(m.first.circuit.edges[0], "edge", 0),
            f"{first}.circuit.edges[0].edge: unspecified",
        ),
        (
            lambda m: setattr(m.first.circuit.edges[1], "edge", 9),
            f"{first}.circuit.edges[1].edge: unknown value 9",
        ),
        (
            lambda m: m.first.placed.abutting.__setitem__(1, _number(9)),
            f"{placed}.abutting[1]: unknown value 9",
        ),
        (
            lambda m: m.first.placed.abutting.__setitem__(0, _number(0)),
            f"{placed}.abutting[0]: unspecified",
        ),
        (
            lambda m: setattr(m.decision.choices[0].options[0].ways[0], "way", 0),
            f"{decision}.choices[0].options[0].ways[0].way: unspecified",
        ),
        (
            lambda m: m.decision.choices[1].left_out.append(_number(5)),
            f"{decision}.choices[1].left_out[2]: unknown value 5",
        ),
        (
            lambda m: setattr(m.decision.orders[0], "direction", 0),
            f"{decision}.orders[0].direction: unspecified",
        ),
        (
            lambda m: m.first.pins.add().CopyFrom(m.first.pins[0]),
            f"{first}.pins: 'pa' comes twice",
        ),
        (
            lambda m: (
                setattr(m.first, "completion", 0),
                m.first.pins.add().CopyFrom(m.first.pins[0]),
            ),
            f"{first}.pins: 'pa' comes twice",
        ),
        (
            lambda m: m.first.circuit.edges.add(port="a", edge=1),
            f"{first}.circuit.edges: 'a' comes twice",
        ),
        (
            lambda m: m.first.objects.objects.add().CopyFrom(
                m.first.objects.objects[0]
            ),
            f"{first}.objects: 'row.upper' comes twice",
        ),
        (
            # The objects come before the circuit.
            lambda m: (
                m.first.circuit.ClearField("module"),
                m.first.objects.objects.add().CopyFrom(m.first.objects.objects[0]),
            ),
            f"{first}.objects: 'row.upper' comes twice",
        ),
        (
            # An item, read before its key: its refusal first.
            lambda m: (
                m.first.objects.objects.add().CopyFrom(m.first.objects.objects[0]),
                m.first.objects.objects[2].ClearField("rect"),
            ),
            f"{first}.objects.objects[2].rect: unset",
        ),
        (
            lambda m: setattr(m.first.objects.objects[0], "role", 9),
            f"{first}.objects.objects[0]: object 'row.upper': role 9 is none of "
            "an object's",
        ),
        (
            lambda m: setattr(m.first.objects.objects[1].rect, "x1", 2000),
            f"{first}.objects.objects[1].rect: empty rectangle (2, 0)-(2, 0.4) um",
        ),
        (
            lambda m: m.first.objects.objects[1].spaces.add(layer="m1", nm=5),
            f"{first}.objects.objects[1]: object 'R1.a''s spaces: 'm1' comes twice",
        ),
        (
            lambda m: m.decision.row_offsets.add(row="upper"),
            f"{decision}.row_offsets: 'upper' comes twice",
        ),
        (
            # Twice, of no frame: the decision comes to the first.
            lambda m: [m.decision.frame_offsets.add(frame="left") for _ in range(2)],
            f"{decision}.frame_offsets: 'left' comes twice",
        ),
        (
            lambda m: m.decision.clusters.before.add().CopyFrom(
                m.decision.clusters.before[0]
            ),
            f"{decision}.clusters.before: ('v', 'via1') comes twice",
        ),
        (
            lambda m: m.decision.stated.append("v"),
            f"{decision}.stated: 'v' comes twice",
        ),
        (
            # Its vias sorted, which a set's repr orders by their hashes,
            # which differ from one process to another.
            lambda m: m.decision.clusters.pairs.add().CopyFrom(
                m.decision.clusters.pairs[0]
            ),
            f"{decision}.clusters.pairs: ('via1', ['u', 'v']) comes twice",
        ),
        (
            lambda m: m.decision.clusters.pairs[0].vias.append("u"),
            f"{decision}.clusters.pairs[0].vias: 'u' comes twice",
        ),
        (
            lambda m: m.decision.clusters.gaps.add(layer="via1"),
            f"{decision}.clusters.gaps: 'via1' comes twice",
        ),
        (
            lambda m: m.decision.clusters.tight.add(via="u", layer="via1"),
            f"{decision}.clusters.tight: ('u', 'via1') comes twice",
        ),
        (
            lambda m: m.decision.clusters.before[0].holders.append("row.upper"),
            f"{decision}.clusters.before[0].holders: 'row.upper' comes twice",
        ),
        (
            lambda m: m.decision.ClearField("discovery"),
            f"{decision}.discovery: unset",
        ),
        (
            lambda m: m.decision.chosen.add(choice="v", option=0),
            f"{decision}.chosen: 'v' comes twice",
        ),
        (
            lambda m: setattr(m.decision.chosen[1], "option", 2),
            f"{decision}.chosen: 'u''s option 2, one cut, a way that its options "
            "leave out",
        ),
        (
            lambda m: m.decision.choices[1].members[0].cuts.append("via1"),
            f"{decision}.choices[1].members[0].cuts: 'via1' comes twice",
        ),
        (
            lambda m: m.decision.choices[1].left_out.append(
                lowering_pb2.CutChoice.ONE_CUT
            ),
            f"{decision}.choices[1].left_out: None comes twice",
        ),
        (
            lambda m: m.decision.crossings.add().CopyFrom(m.decision.crossings[0]),
            f"{decision}.crossings: Crossing(owner='a', layer='m3', "
            "band=Band(statement='matched M1 M2', row='$row.upper', y0=0, y1=280, "
            "frame='$zero')) comes twice",
        ),
        (
            lambda m: m.decision.targets.add(via="v"),
            f"{decision}.targets: 'v' comes twice",
        ),
        (
            lambda m: m.decision.targets[0].cuts.append("via1"),
            f"{decision}.targets[0].cuts: 'via1' comes twice",
        ),
        (
            lambda m: setattr(
                m.decision.discovery.passes[0].candidates.forced[0], "direction", 0
            ),
            f"{decision}.discovery.passes[0].candidates.forced[0].direction: "
            "unspecified",
        ),
        (
            lambda m: setattr(
                m.decision.discovery.passes[0].candidates.pairs[0].relations[1],
                "direction",
                9,
            ),
            f"{decision}.discovery.passes[0].candidates.pairs[0].relations[1]"
            ".direction: unknown value 9",
        ),
        (
            lambda m: _ruled(m).ClearField("order"),
            f"{_RULED.format(decision)}.order: unset",
        ),
        (
            lambda m: setattr(_ruled(m).order, "direction", 0),
            f"{_RULED.format(decision)}.order.direction: unspecified",
        ),
        (
            # The order before the conflict.
            lambda m: (_ruled(m).ClearField("order"), _ruled(m).ClearField("conflict")),
            f"{_RULED.format(decision)}.order: unset",
        ),
        (
            lambda m: _ruled(m).ClearField("conflict"),
            f"{_RULED.format(decision)}.conflict: unset",
        ),
        (
            lambda m: _ruled(m).conflict.factors.factors.__setitem__(0, "x"),
            f"{_RULED.format(decision)}.conflict.factors.factors[0]: 'x', not an "
            "integer in decimal",
        ),
        (
            lambda m: setattr(m.decision.discovery.passes[1], "pass", 0),
            f"{decision}.discovery.passes[1].pass: unspecified",
        ),
        (
            lambda m: m.decision.ClearField("work"),
            f"{decision}.work: unset",
        ),
        (
            lambda m: setattr(m.decision.work.passes[1], "pass", 0),
            f"{decision}.work.passes[1].pass: unspecified",
        ),
        (
            lambda m: setattr(m.decision.work.passes[0].spent[1], "call", 7),
            f"{decision}.work.passes[0].spent[1].call: unknown value 7",
        ),
        (
            lambda m: m.decision.work.passes[0].spent.add(
                call=lowering_pb2.Spent.SOLVE, calls=1, units=1.0
            ),
            f"{decision}.work.passes[0].spent: 'solve' comes twice",
        ),
        (
            # Every message that the decision requires before what any
            # holds: its work's presence before its discovery's passes.
            lambda m: (
                setattr(m.decision.discovery.passes[0], "pass", 0),
                m.decision.ClearField("work"),
            ),
            f"{decision}.work: unset",
        ),
        (
            # Its discovery before its work.
            lambda m: (
                setattr(m.decision.discovery.passes[0], "pass", 9),
                setattr(m.decision.work.passes[0], "pass", 0),
            ),
            f"{decision}.discovery.passes[0].pass: unknown value 9",
        ),
        (
            lambda m: m.decision.ClearField("levels"),
            f"{decision}.levels: unset",
        ),
        (
            # Its work's presence before its levels'.
            lambda m: (m.decision.ClearField("levels"), m.decision.ClearField("work")),
            f"{decision}.work: unset",
        ),
        (
            lambda m: m.decision.ClearField("bounds"),
            f"{decision}.bounds: unset",
        ),
        (
            # Its levels' presence before its bounds'.
            lambda m: (
                m.decision.ClearField("bounds"),
                m.decision.ClearField("levels"),
            ),
            f"{decision}.levels: unset",
        ),
        (
            lambda m: m.decision.bounds.landings[0].ClearField("bound"),
            f"{decision}.bounds.landings[0].bound: unset",
        ),
        (
            lambda m: setattr(m.decision.bounds.landings[0].bound, "side", 0),
            f"{decision}.bounds.landings[0].bound: access bound side: unspecified",
        ),
        (
            lambda m: m.decision.bounds.rooms[0].ClearField("shape"),
            f"{decision}.bounds.rooms[0].shape: unset",
        ),
        (
            lambda m: m.decision.sides[0].ClearField("side"),
            f"{decision}.sides[0].side: unset",
        ),
        (
            lambda m: setattr(m.decision.sides[1].side, "relation", 0),
            f"{decision}.sides[1].side.relation: unspecified",
        ),
        (
            lambda m: setattr(m.decision.sides[0].side, "relation", 9),
            f"{decision}.sides[0].side.relation: unknown value 9",
        ),
        (
            # Its key twice, whatever its relation and whether it is open.
            lambda m: (
                m.decision.sides[1].CopyFrom(m.decision.sides[0]),
                setattr(m.decision.sides[1].side, "relation", 1),
                setattr(m.decision.sides[1], "open", False),
            ),
            f"{decision}.sides: ('u', 'm2', 'row.upper', 0) comes twice",
        ),
        (
            # Its bounds before its sides.
            lambda m: (
                m.decision.sides[0].ClearField("side"),
                m.decision.bounds.rooms[0].ClearField("shape"),
            ),
            f"{decision}.bounds.rooms[0].shape: unset",
        ),
        (
            # A coordinate of its point twice, whatever its value.
            lambda m: m.decision.point.add(variable="u.x", value=0),
            f"{decision}.point: 'u.x' comes twice",
        ),
        (
            lambda m: m.shapes[0].ClearField("rect"),
            "drawing.shapes[0].rect: unset",
        ),
        (
            lambda m: setattr(m.shapes[0], "source", 5),
            "drawing.shapes[0].source: unknown value 5",
        ),
        (
            lambda m: m.native_rows.rows[0].ClearField("envelope"),
            "drawing.native_rows: rows[0].envelope: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            lambda m: m.first.placed.native_rows.frames.add(
                name="f", rows=["upper"], envelope=_RECT, extent=_RECT
            ),
            f"{first}.placed.native_rows.rows[0].frame: '' names no frame",
        ),
        (
            # The first request comes first, and the rows before the
            # decision.
            lambda m: (m.decision.ClearField("clusters"), m.first.ClearField("rules")),
            f"{first}.rules: unset",
        ),
        (
            lambda m: (
                m.decision.ClearField("clusters"),
                setattr(m.native_rows.rows[0], "name", "lower"),
            ),
            "drawing.native_rows.rows: ['lower'], where the first request's are "
            "['upper'], in their order",
        ),
        (
            # The choices are read before what is chosen of them.
            lambda m: (
                m.decision.chosen.add(choice="v"),
                m.decision.choices[0].ClearField("options"),
            ),
            f"{decision}.choices[0].options: none, where a choice has one or more",
        ),
        (
            # The shapes before the extent.
            lambda m: (setattr(m.extent, "y1", 1450), m.shapes[0].ClearField("rect")),
            "drawing.shapes[0].rect: unset",
        ),
        (
            # The decision whole before the names of its offsets, and they
            # before the shapes.
            lambda m: (
                setattr(m.decision.row_offsets[0], "row", "lower"),
                m.decision.stated.append("v"),
            ),
            f"{decision}.stated: 'v' comes twice",
        ),
        (
            lambda m: (
                setattr(m.decision.row_offsets[0], "row", "lower"),
                m.shapes[0].ClearField("rect"),
            ),
            f"{decision}.row_offsets[0].row: 'lower' names no row",
        ),
        (
            lambda m: m.first.placed.abutting.append(_number(1)),
            f"{placed}.abutting: 'top' comes twice",
        ),
        (
            lambda m: m.first.placed.pin_positions.add(port="b", at=0),
            f"{placed}.pin_positions: 'b' comes twice",
        ),
        (
            # Equal but for its source: the member that comes twice is the
            # second, with its own.
            lambda m: (
                m.first.placed.matched_terminals.add().CopyFrom(
                    m.first.placed.matched_terminals[0]
                ),
                setattr(
                    m.first.placed.matched_terminals[2],
                    "source",
                    cell_pb2.Shape.BLOCK,
                ),
            ),
            f"{placed}.matched_terminals: "
            + shape.format(cell_pb2.Shape.BLOCK)
            + " comes twice",
        ),
        (
            # Every shape read, before a member that comes twice.
            lambda m: (
                m.first.placed.matched_terminals.add().CopyFrom(
                    m.first.placed.matched_terminals[0]
                ),
                m.first.placed.matched_terminals.add(layer="m1"),
            ),
            f"{placed}.matched_terminals[3].rect: unset",
        ),
        (
            lambda m: setattr(m.first.placed.extent, "x1", -700),
            f"{placed}.extent: empty rectangle",
        ),
        (
            lambda m: setattr(m.extent, "y1", 1450),
            "drawing.extent: empty rectangle",
        ),
        (
            lambda m: m.first.placed.shapes[0].ClearField("rect"),
            f"{placed}.shapes[0].rect: unset",
        ),
        (
            lambda m: setattr(m.first.placed.shapes[2].rect, "y1", 50),
            f"{placed}.shapes[2].rect: empty rectangle (-0.7, 0.05)-(0.7, 0.05) um",
        ),
        (
            lambda m: setattr(m.first.placed.shapes[0], "source", 9),
            f"{placed}.shapes[0].source: unknown value 9",
        ),
        (
            # The rows come before the shapes.
            lambda m: (
                m.first.placed.shapes[0].ClearField("rect"),
                m.first.placed.native_rows.rows[0].ClearField("envelope"),
            ),
            f"{placed}.native_rows: rows[0].envelope: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            lambda m: m.first.pins[0].ClearField("shape"),
            f"{first}.pins[0].shape: unset",
        ),
        (
            lambda m: m.first.pins[1].shape.ClearField("rect"),
            f"{first}.pins[1].shape.rect: unset",
        ),
        (
            lambda m: setattr(m.first.pins[1].shape, "source", 9),
            f"{first}.pins[1].shape.source: unknown value 9",
        ),
        (
            lambda m: setattr(m.first.pins[0].shape.rect, "x1", -1200),
            f"{first}.pins[0].shape.rect: empty rectangle (-1.2, -0.8)-(-1.2, 1.2) um",
        ),
        (
            lambda m: m.first.objects.objects[0].ClearField("rect"),
            f"{first}.objects.objects[0].rect: unset",
        ),
        (
            lambda m: m.first.stated[0].Clear(),
            f"{first}.stated[0]: statement: its kind is unset",
        ),
        (
            lambda m: setattr(m.first.stated[1].two_cuts, "along", 9),
            f"{first}.stated[1]: statement.two_cuts.along: unknown value 9",
        ),
        (
            lambda m: setattr(m.first.graph.orders[0], "direction", 0),
            f"{graph}.orders[0].direction: unspecified",
        ),
        (
            lambda m: m.first.graph.nodes.add(),
            f"{graph}.nodes[4]: its kind (pin, junction, via or boundary) is unset",
        ),
        (
            lambda m: setattr(m.first.graph.nodes[0].pin, "native_area", 0),
            f"{graph}.nodes[0].pin.native_area: unspecified",
        ),
        (
            lambda m: m.first.graph.nodes.add().boundary.SetInParent(),
            f"{graph}.nodes[4].boundary.side: unspecified",
        ),
        (
            lambda m: setattr(m.first.graph.segments[0], "direction", 7),
            f"{graph}.segments[0].direction: unknown value 7",
        ),
        (
            lambda m: setattr(m.first.graph.segments[0], "name", "v"),
            f"{graph}.nodes and segments: the name 'v' repeats, where the "
            "lowering asks for unique names",
        ),
        (
            lambda m: m.first.graph.correspondences.add(
                name="c", transform=graph_pb2.Correspondence.MIRROR_X
            ),
            f"{graph}.correspondences[0].about: unset",
        ),
        (
            lambda m: m.first.graph.correspondences.add(
                name="c",
                about=graph_pb2.Pair(first="pa", second="pb"),
                transform=graph_pb2.Correspondence.MIRROR_X,
                free=[graph_pb2.Correspondence.X, 5],
            ),
            f"{graph}.correspondences[0].free[1]: unknown value 5",
        ),
        (
            lambda m: m.first.graph.accesses.add(name="x"),
            f"{graph}.accesses[0].side: unspecified",
        ),
        (
            lambda m: m.first.graph.same_metals.add(name="s"),
            f"{graph}.same_metals[0].coverage: unspecified",
        ),
        (
            lambda m: (
                m.first.graph.spacings.add(name="s"),
                m.first.graph.spacings.add(name="s"),
            ),
            f"{graph}.spacings: the name 's' repeats",
        ),
        (
            # The orders come last.
            lambda m: (
                setattr(m.first.graph.orders[0], "direction", 0),
                m.first.graph.widths.add(name="w"),
                m.first.graph.widths.add(name="w"),
            ),
            f"{graph}.widths: the name 'w' repeats",
        ),
        (
            lambda m: m.first.graph.withins.add(name="c", end=7),
            f"{graph}.withins[0].end: unknown value 7",
        ),
        (
            # A within's end comes with the records, before the names.
            lambda m: (
                m.first.graph.spacings.add(name="s"),
                m.first.graph.spacings.add(name="s"),
                m.first.graph.withins.add(name="c"),
            ),
            f"{graph}.withins[0].end: unspecified",
        ),
        (
            # The withins' names after the same metals', before the orders.
            lambda m: (
                setattr(m.first.graph.orders[0], "direction", 0),
                m.first.graph.withins.add(name="c", end=graph_pb2.Within.LEFT),
                m.first.graph.withins.add(name="c", end=graph_pb2.Within.NEITHER),
            ),
            f"{graph}.withins: the name 'c' repeats",
        ),
        (
            lambda m: (
                m.first.graph.withins.add(name="c", end=graph_pb2.Within.LEFT),
                m.first.graph.withins.add(name="c", end=graph_pb2.Within.NEITHER),
                m.first.graph.same_metals.add(
                    name="s", coverage=graph_pb2.SameMetal.NONE
                ),
                m.first.graph.same_metals.add(
                    name="s", coverage=graph_pb2.SameMetal.NONE
                ),
            ),
            f"{graph}.same_metals: the name 's' repeats",
        ),
        (
            # The distances' names after the withins', before the orders.
            lambda m: (
                setattr(m.first.graph.orders[0], "direction", 0),
                m.first.graph.distances.add(name="d"),
                m.first.graph.distances.add(name="d"),
            ),
            f"{graph}.distances: the name 'd' repeats",
        ),
        (
            lambda m: (
                m.first.graph.distances.add(name="d"),
                m.first.graph.distances.add(name="d"),
                m.first.graph.withins.add(name="c", end=graph_pb2.Within.LEFT),
                m.first.graph.withins.add(name="c", end=graph_pb2.Within.NEITHER),
            ),
            f"{graph}.withins: the name 'c' repeats",
        ),
        (
            lambda m: m.first.placed.native_rows.align.SetInParent(),
            f"{placed}.native_rows: align is set, but is neither",
        ),
        *misread(first, decision),
    ]


def taken() -> list[tuple[str, Edit]]:
    """Edits of the written drawing request that both ways back take, by
    what they show: the lowering reads no more of them. An edit of the
    first request's native rows edits the drawing request's alike, which
    are the first request's at the decision's gaps."""

    def both(edit: RowsEdit) -> Edit:
        return lambda m: (edit(m.first.placed.native_rows), edit(m.native_rows))

    def framed(rows: list[str]) -> RowsEdit:
        return lambda r: (
            r.frames.add(name="f", rows=rows, envelope=_RECT, extent=_RECT),
            setattr(r.rows[0], "frame", "f"),
        )

    return [
        ("as written", lambda m: None),
        (
            "a decision's stated vias out of their order",
            lambda m: m.decision.stated.append("a"),
        ),
        ("no objects", lambda m: m.first.ClearField("objects")),
        ("no extent", lambda m: m.first.placed.ClearField("extent")),
        ("no statements", lambda m: m.first.ClearField("stated")),
        (
            "a statement of cleared rows",
            lambda m: m.first.stated.add(
                cleared=statements_pb2.Cleared(rows=["upper"])
            ),
        ),
        (
            "an alignment past the frames' rows",
            both(
                lambda r: (
                    framed(["upper"])(r),
                    r.align.rows.rows.extend(["upper", "gone"]),
                )
            ),
        ),
        (
            "an alignment and frame gaps with no frames",
            both(lambda r: (r.align.rows.rows.append("gone"), r.frame_gaps.add(nm=5))),
        ),
        (
            "a frame's middle row that names none",
            both(framed(["upper", "gone", "upper"])),
        ),
        (
            "a chosen option of no choice",
            lambda m: m.decision.chosen.add(choice="w", option=9),
        ),
        (
            "an option's cuts in another order",
            lambda m: m.decision.choices[1].options.add(
                ways=[
                    lowering_pb2.CutWay(cut="via2", way=lowering_pb2.CutChoice.X),
                    lowering_pb2.CutWay(cut="via1", way=lowering_pb2.CutChoice.X),
                ]
            ),
        ),
        (
            "ways that differ at an option's cuts",
            lambda m: setattr(
                m.decision.choices[1].options[0].ways[1],
                "way",
                lowering_pb2.CutChoice.X,
            ),
        ),
        (
            "a pair of one via, of a layer of no gaps",
            lambda m: m.decision.clusters.pairs.add(layer="via9", vias=["u"]),
        ),
        (
            "a via held apart from no holders' cuts, of a layer of no gaps",
            lambda m: m.decision.clusters.before.add(via="u", layer="via9"),
        ),
        (
            "a discovery of no passes",
            lambda m: m.decision.discovery.ClearField("passes"),
        ),
        (
            # A discovery's pair ruled out is no failure's, whose text says
            # its rows: its conflict's text is unread.
            "a relation ruled out by a choice's binary of no number",
            _unnumbered_ruled,
        ),
        (
            "a pair ruled out of no relation",
            lambda m: (
                m.decision.discovery.passes[0]
                .candidates.ruled_out[0]
                .ClearField("relations")
            ),
        ),
        (
            "a second row, its gap pinned",
            both(
                lambda r: (
                    r.rows.add(name="lower", offset=0, envelope=_RECT),
                    r.least.append(0),
                    r.stated.add(nm=0),
                )
            ),
        ),
        (
            "a frame's offset, the rows standing in it",
            lambda m: (
                both(framed(["upper"]))(m),
                m.decision.frame_offsets.add(frame="f", offset=-4000),
            ),
        ),
        (
            # Rows of one frame read as one stack, whatever its name, as
            # rows of none do: their gap pairs them, which ``least`` holds.
            "two rows of one frame's name with no frames",
            both(
                lambda r: (
                    setattr(r.rows[0], "frame", "f"),
                    r.rows.add(name="lower", offset=0, envelope=_RECT, frame="f"),
                    r.least.append(0),
                )
            ),
        ),
        (
            # Rows of two frames where none stand, upper of none above f:
            # their gaps pair neighbours of one frame, none, which ``least``
            # lists. Taken, as a drawing that moves no row draws them; the
            # solve's span refuses them where it moves them as one stack.
            "two rows of two frames' names with no frames",
            both(
                lambda r: r.rows.add(name="lower", offset=0, envelope=_RECT, frame="f")
            ),
        ),
    ]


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
            "an empty cell",
            lambda m: m.objects[0].cells.add(),
            "objects[0].cells[0].rect: empty rectangle (0, 0)-(0, 0) um",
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


RoomEdit = Callable[[lowering_pb2.RoomRequest], object]
ConflictEdit = Callable[[lowering_pb2.Room], object]
DrawnEdit = Callable[[lowering_pb2.Drawn], object]


def room_request_refused() -> list[tuple[RoomEdit, str]]:
    """Edits of the written room's request that the way back refuses, each
    with words of its refusal: its request and its conflict unset, what the
    request's and the conflict's own decoding refuse after the field that
    holds them, an order's direction, a crossing's band and a crossing that
    comes twice; and of two refusals, the first."""

    def conflict(m: lowering_pb2.RoomRequest) -> lowering_pb2.Conflict:
        return m.conflict

    def factor(text: str) -> RoomEdit:
        return lambda m: conflict(m).factors.factors.__setitem__(1, text)

    return [
        (lambda m: m.ClearField("request"), "room.request: unset"),
        (lambda m: m.ClearField("conflict"), "room.conflict: unset"),
        (
            lambda m: (m.ClearField("conflict"), m.ClearField("request")),
            "room.request: unset",
        ),
        (lambda m: m.request.ClearField("rules"), "room.request.rules: unset"),
        (
            lambda m: setattr(m.orders[0], "direction", 0),
            "room.orders[0].direction: unspecified",
        ),
        (
            lambda m: m.crossings[0].ClearField("band"),
            "room.crossings[0].band: unset",
        ),
        (
            lambda m: m.crossings.add().CopyFrom(m.crossings[0]),
            "room.crossings: Crossing(owner='a', layer='m3', band=Band("
            "statement='matched M1 M2', row='$row.upper', y0=0, y1=280, "
            "frame='$zero')) comes twice",
        ),
        # A factor as `str` writes an integer, and no other way.
        *(
            (
                factor(text),
                f"room.conflict.factors.factors[1]: {text!r}, not an integer in "
                "decimal",
            )
            for text in ("1.5", "+3", "", "01", " 4", "-0", "1_000", "٣")
        ),
        (
            # Past the digits that `int()` and `str()` take by default.
            factor("1" * 4301),
            "room.conflict.factors.factors[1]: an integer of 4301 digits, past "
            "the 4300 that a factor may have",
        ),
        (
            factor("-" + "9" * 4301),
            "room.conflict.factors.factors[1]: an integer of 4301 digits",
        ),
        (
            lambda m: conflict(m).factors.factors.__delitem__(1),
            "room.conflict.factors: 1 for 2 rows, one each",
        ),
        (
            lambda m: conflict(m).factors.factors.append("1"),
            "room.conflict.factors: 3 for 2 rows, one each",
        ),
        (
            lambda m: conflict(m).rows[0].axes.__setitem__(0, _number(2)),
            "room.conflict.rows[0].axes: ['x', ''], but its terms give ['y', '']",
        ),
        (
            lambda m: conflict(m).rows[0].axes.__delitem__(1),
            "room.conflict.rows[0].axes: ['y'], but its terms give ['y', '']",
        ),
        (
            lambda m: conflict(m).rows[1].edges.__setitem__(2, _number(3)),
            "room.conflict.rows[1].edges: ['', '', 'bottom'], but its terms give "
            "['', '', 'top']",
        ),
        (
            lambda m: conflict(m).rows[0].axes.__setitem__(1, _number(0)),
            "room.conflict.rows[0].axes[1]: unspecified",
        ),
        (
            lambda m: conflict(m).rows[1].edges.__setitem__(0, _number(9)),
            "room.conflict.rows[1].edges[0]: unknown value 9",
        ),
        (
            # The request comes before the conflict.
            lambda m: (
                conflict(m).factors.factors.__setitem__(0, "x"),
                m.request.ClearField("graph"),
            ),
            "room.request.graph: unset",
        ),
        (
            # The rows come before the factors, and the axes before the
            # edges.
            lambda m: (
                conflict(m).factors.factors.__setitem__(0, "x"),
                conflict(m).rows[1].edges.__setitem__(0, _number(9)),
                conflict(m).rows[1].axes.__setitem__(0, _number(9)),
            ),
            "room.conflict.rows[1].axes[0]: unknown value 9",
        ),
        (
            # The conflict comes before the orders.
            lambda m: (
                setattr(m.orders[0], "direction", 0),
                conflict(m).factors.factors.__setitem__(0, "x"),
            ),
            "room.conflict.factors.factors[0]: 'x', not an integer in decimal",
        ),
    ]


def room_request_taken() -> list[tuple[str, RoomEdit]]:
    """Edits of the written room's request that the way back takes, by what
    they show: a conflict without factors, factors past 64 bits, a count
    below 0, which the lowering only writes, and none of the orders or
    crossings."""

    def factors(*texts: str) -> RoomEdit:
        return lambda m: m.conflict.factors.factors.__setitem__(slice(None), texts)

    return [
        ("as written", lambda m: None),
        ("no factors", lambda m: m.conflict.ClearField("factors")),
        ("factors past 64 bits", factors("18446744073709551616", "-" + "9" * 30)),
        ("a factor of 0", factors("0", "-1")),
        ("factors of 4300 digits", factors("1" * 4300, "-" + "9" * 4300)),
        ("a count below 0", lambda m: setattr(m.conflict, "of", -3)),
        (
            "no orders or crossings",
            lambda m: (m.ClearField("orders"), m.ClearField("crossings")),
        ),
        (
            "a conflict of no rows",
            lambda m: (
                m.conflict.ClearField("rows"),
                m.conflict.factors.ClearField("factors"),
            ),
        ),
    ]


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
        # Where a text describes its conflict, what keeps the text from
        # being written: with no gaps, or determined with none that widens,
        # of the frames too where they stand side by side.
        (lambda m: (_unnumbered(m), m.ClearField("gaps")), _UNNUMBERED_REFUSED),
        (
            lambda m: (_unnumbered(m), _unwidened(m), m.ClearField("undetermined")),
            _UNNUMBERED_REFUSED,
        ),
        (
            lambda m: (
                _unnumbered(m),
                _unwidened(m, frames=False),
                m.ClearField("undetermined"),
                setattr(m, "framed", False),
            ),
            _UNNUMBERED_REFUSED,
        ),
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
                least_spaces=cell_pb2.RelaxationStatement(why="as drawn")
            ),
            "drawn.orders_found[1]: LeastSpaces, not an order",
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
            "nothing drawn",
            lambda m: [
                m.ClearField(f)
                for f in (
                    "points",
                    "shapes",
                    "kept",
                    "orders_found",
                    "named_cuts",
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
