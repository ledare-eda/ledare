"""Edits of the lowering's hand-written messages, testdata/drawing.txtpb's
drawing request and testdata/rows.txtpb's rows, that their decoding
refuses, each with words of its refusal, or takes: messages_test and
rows_messages_test hold the Python's decoding to them (messages.py,
rows_messages.py), and message_cases records what the Python's decoding
says of each edited message, which the Rust's (the crate `messages`) is
held to word for word. The refusals name the field and come in the
Python's order: a message left unset that a record requires, an enum
UNSPECIFIED or unknown, a key or a member that comes twice, a rectangle
unset or empty and a shape's source unknown, and after the field that holds
it what the statements', the graph's and the rows' own conversions refuse,
and what the lowering would read wrongly or fail on (`misread`). Of two
refusals, the first that the decoding meets is the one that it makes;
some edits make two to show which."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from ic.ledare.layout import cell_pb2, statements_pb2
from ic.ledare.layout.routing import graph_pb2
from ic.ledare.layout.routing.lowering import lowering_pb2
from ic.ledare.layout.rows import placed_pb2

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
            lambda m: m.decision.offsets.add(variable="$row.upper"),
            f"{decision}.offsets: '$row.upper' comes twice",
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
            "a second row, its gap pinned",
            both(
                lambda r: (
                    r.rows.add(name="lower", offset=0, envelope=_RECT),
                    r.least.append(0),
                    r.stated.add(nm=0),
                )
            ),
        ),
    ]


def rows_refused() -> list[tuple[str, RowsEdit, str]]:
    """Edits of the written rows that no rows give, each with words of its
    refusal: a gap, an alignment, a contact's kind, an object's role or a
    shape's source of no value, a shape's index outside ``shapes``, a name
    or a shape that a mapping holds twice, and an empty rectangle."""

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
    ]


def room_taken() -> list[tuple[str, ConflictEdit]]:
    """Edits of the written room that the way back takes: gaps unset or
    none, no conflict, every gap that it widens free, and undetermined by
    its box or not at all."""
    return [
        ("as written", lambda m: None),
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
    with words of its refusal: its discovery unset; a kept statement of
    another kind, an order chosen or found that is no order, and what a
    statement's own decoding refuses; a shape unset or refused; what an
    access's bound's decoding refuses; a side or a way UNSPECIFIED or
    unknown; a via found twice; what the discovery's decoding refuses; and
    of two refusals, the first, the kept statements before every field but
    the discovery's presence."""
    ordered = statements_pb2.Statement(
        ordered=statements_pb2.Ordered(
            first="p", second="q", relation=statements_pb2.Ordered.LEFT_OF
        )
    )
    cleared = statements_pb2.Statement(cleared=statements_pb2.Cleared(rows=["r"]))
    return [
        (lambda m: m.ClearField("discovery"), "drawn.discovery: unset"),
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
            lambda m: setattr(m.cuts_chosen[1], "way", 0),
            "drawn.cuts_chosen[1].way: unspecified",
        ),
        (
            lambda m: m.orders_chosen.add().CopyFrom(m.kept[0]),
            "drawn.orders_chosen[1]: Spaced, not an order",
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
            lambda m: m.orders_chosen[0].Clear(),
            "drawn.orders_chosen[0]: statement: its kind is unset",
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
    ]


def drawn_taken() -> list[tuple[str, DrawnEdit]]:
    """Edits of the written drawing's result that the way back takes."""
    return [
        ("as written", lambda m: None),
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
                    "orders_chosen",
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
    ]
