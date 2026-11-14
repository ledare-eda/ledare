"""The lowering's requests and its decision as messages (lowering.proto),
both ways: `message_of` a first request (`Request`), a drawing request
(`Drawing`) or a decision (`Decision`), and `request_of_message`,
`drawing_of_message` and `decision_of_message`, each `message_of`'s
inverse (ic/ledare/docs/proposals/lowering.md, "The messages and the
program"). A message holds every value of its record: the PDK's descriptor
and the schematic's module as copies of their messages; the statements,
the graph, its orders and the native rows as their own messages
(statements_messages.py, graph_messages.py, rows_messages.py); each shape
with its source; a mapping as its entries in its order; a set as its
members sorted, by what lowering.proto says; and None as a message or an
optional field left unset.

The way back refuses, with a ValueError that names the field, what the
records can't hold: a message that a record requires left unset; an enum
UNSPECIFIED or of a value that the file doesn't know; a key of a mapping,
or a member of a set, that comes twice; a rectangle unset or empty; a
shape's source that cell.proto doesn't know; and, after the field that
holds it, what the statements', the graph's and the rows' own conversions
refuse. It refuses too what the lowering would read wrongly or fail on: a
choice of cuts with no option, or an option with no cut or with other
cuts than the first's; a chosen option
that is none of its choice's every way, or a way that its options leave
out, or a choice with none chosen; a layer that the arrays' rule reads
without its gaps; native rows whose names of rows and frames, or whose
gaps' lists, don't hold together (`_rows_of`); and a drawing request whose
first request places no native rows, or whose rows and frames aren't its
first request's, in their order."""

from __future__ import annotations

from collections.abc import Iterable, Mapping, Sequence
from typing import overload

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import cell_pb2, statements_messages
from ic.ledare.layout.cell import Edge, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing import graph_messages, graph_pb2
from ic.ledare.layout.routing.lowering import lowering_pb2, rows_messages
from ic.ledare.layout.routing.lowering.message_parts import (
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
from ic.ledare.layout.routing.lowering.request import (
    Circuit,
    Drawing,
    Placed,
    Request,
    Rule,
)
from ic.ledare.layout.routing.lowering.results import (
    Band,
    Before,
    Candidates,
    Clusters,
    Crossing,
    CutChoice,
    Decision,
    Discovery,
    Found,
)
from ic.ledare.layout.routing.lowering.rows import Object, Rows
from ic.ledare.layout.routing.lowering.via_choices import every_way, way
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.rows import placed_pb2
from ic.ledare.pdk import pdk_pb2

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


@overload
def message_of(value: Request) -> lowering_pb2.Request: ...


@overload
def message_of(value: Drawing) -> lowering_pb2.Drawing: ...


@overload
def message_of(value: Decision) -> lowering_pb2.Decision: ...


def message_of(
    value: Request | Drawing | Decision,
) -> lowering_pb2.Request | lowering_pb2.Drawing | lowering_pb2.Decision:
    """``value`` as its message, every field, its mappings' entries in
    their order and its sets' members sorted. A word that its enum doesn't
    hold (a completion's rule, an edge, a way of cuts) is a ValueError."""
    if isinstance(value, Request):
        return _request_message(value)
    if isinstance(value, Drawing):
        return _drawing_message(value)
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


def _request_message(request: Request) -> lowering_pb2.Request:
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
    return Circuit(message.name, module, edges)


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


def _drawing_message(drawing: Drawing) -> lowering_pb2.Drawing:
    message = lowering_pb2.Drawing(
        shapes=[rows_messages.shape_message(s) for s in drawing.shapes]
    )
    present(message.first, _request_message(drawing.first))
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
    # passes.drawing: assert given.placed.native_rows is not None.
    if given is None:
        raise ValueError(
            f"{field}.first.placed.native_rows: unset, where a drawing request's "
            "first request places native rows"
        )
    native_rows = _rows_of(message.native_rows, f"{field}.native_rows")
    # row_places._moved: zip(placed.frames, moved.frames, strict=True) and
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
    return Drawing(
        first=first,
        decision=_decision_of(message.decision, f"{field}.decision"),
        native_rows=native_rows,
        shapes=_shapes_of(message.shapes, f"{field}.shapes"),
        extent=_extent_of(message, field),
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
    alignment and the frames' gaps where no frames stand."""
    rows = nested(field, rows_messages.rows_of_message, message)
    names = {r.name for r in rows.rows}
    frames = {f.name for f in rows.frames}
    for i, r in enumerate(rows.rows):
        # row_places._frame_of: "$frame." + r.frame, where frames stand.
        if frames and r.frame not in frames:
            raise ValueError(f"{field}.rows[{i}].frame: {r.frame!r} names no frame")
    named = [
        # graph_rows._frames_edge: "$row." + f.rows[0] and f.rows[-1], a
        # frame's top and bottom rows; it reads no other. An empty list,
        # which it would fail on where it runs, is taken: most requests
        # never read it.
        *(
            (f"frames[{i}].rows", n)
            for i, f in enumerate(message.frames)
            for n in ((f.rows[0], f.rows[-1]) if f.rows else ())
        ),
        # row_places._row_of: placed.anchors[name], which _moved reads as
        # by[row].
        *((f"anchors[{i}].row", a.row) for i, a in enumerate(message.anchors)),
        # reading.py: "$row." + r of each owner; row_places.shape_frames:
        # frame_of[r].
        *((f"owners[{i}].row", o.row) for i, o in enumerate(message.owners)),
        # least_gaps: "$row." + reach.upper and reach.lower.
        *(
            (f"reaches[{i}]", n)
            for i, r in enumerate(message.reaches)
            for n in (r.lower, r.upper)
        ),
        # row_places._stepped_limits: _reached(step.reach) and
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
        # least_gaps._frames_room and row_places._frame_rows read where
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
        # row_places: zip(placed.adjacent, placed.least, strict=True).
        ("least", rows.least, len(rows.adjacent), True),
        # row_places._stated_gaps: placed.free or (False,) * len(adjacent),
        # zipped strictly with adjacent: none reads as every gap pinned.
        ("stated", rows.stated, len(rows.adjacent), bool(rows.stated)),
        # row_places: zip(pairwise(frames), placed.frame_gaps, ...,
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
        offsets=[
            lowering_pb2.Offset(variable=v, value=x)
            for v, x in decision.offsets.items()
        ],
        gaps=decision.gaps,
        orders=[graph_messages.order_message(o) for o in decision.orders],
        apart=decision.apart,
        crossings=[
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
            for c in sorted(decision.crossings, key=_crossing_key)
        ],
        choices=[_choice_message(c) for c in decision.choices],
        targets=[
            lowering_pb2.Target(via=v, cuts=sorted(cuts))
            for v, cuts in decision.targets.items()
        ],
        stated=sorted(decision.stated),
    )
    present(message.clusters, _clusters_message(decision.clusters))
    present(message.discovery, _discovery_message(decision.discovery))
    return message


def _decision_of(message: lowering_pb2.Decision, field: str) -> Decision:
    for name in ("clusters", "discovery"):
        required(message, name, field)
    choices = tuple(
        _choice_of(c, f"{field}.choices[{i}]") for i, c in enumerate(message.choices)
    )
    chosen = unique(f"{field}.chosen", ((c.choice, c.option) for c in message.chosen))
    _check_chosen(choices, chosen, field)
    return Decision(
        chosen=chosen,
        offsets=unique(
            f"{field}.offsets", ((o.variable, o.value) for o in message.offsets)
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
    )


def _check_chosen(
    choices: Sequence[CutChoice], chosen: Mapping[str, int], field: str
) -> None:
    """Refuse ``chosen`` unless it takes, for each of ``choices`` and no
    other, an option of its every way (`every_way`), as the draw pass reads
    it, that the choice doesn't leave out, as the decide pass takes none."""
    by_name: dict[str, CutChoice] = {}
    for i, c in enumerate(choices):
        # via_rows: st.out[c.name] and the binaries
        # "$binary.cuts.<name>.<k>", keyed by the choice's name.
        if c.name in by_name:
            raise ValueError(f"{field}.choices[{i}].name: {c.name!r} comes twice")
        by_name[c.name] = c
    for name, option in chosen.items():
        choice = by_name.get(name)
        if choice is None:
            continue  # read by no choice
        every = every_way(choice)
        # passes._draw_pass: c.options[chosen[c.name]] of every_way(c): an
        # index past them fails, and one below 0 takes another option.
        if not 0 <= option < len(every.options):
            raise ValueError(
                f"{field}.chosen: {name!r}'s option {option}, where its every way "
                f"has {len(every.options)}"
            )
        taken = way(every.options[option])
        # via_rows: an option whose way its choice leaves out gives no
        # room (`keep`), and the draw pass's choice of that one alone none.
        if taken in every.left_out:
            raise ValueError(
                f"{field}.chosen: {name!r}'s option {option}, {taken or 'one cut'}, "
                "a way that its options leave out"
            )
    for name in by_name:
        # passes._draw_pass: chosen[c.name] for each choice.
        if name not in chosen:
            raise ValueError(f"{field}.chosen: none for choice {name!r}")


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
        # Clusters.gap: self.gaps[a.layer], for a pair of two vias alone.
        *(
            (f"pairs[{i}]", p.layer)
            for i, p in enumerate(message.pairs)
            if len(set(p.vias)) == 2
        ),
        # Clusters.before_gap: self.gaps[a.layer], where the via is held
        # apart from some holder's cuts; from none it reads no gap.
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
    # via_choices.every_way: choice.options[0].
    if not message.options:
        raise ValueError(f"{field}.options: none, where a choice has one or more")
    cuts = [w.cut for w in message.options[0].ways]
    # via_choices.way: option[0][1], of every option, which have the first's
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
        if found.clusters is not None:
            present(passed.clusters, _clusters_message(found.clusters))
        if found.candidates is not None:
            forced, pairs = found.candidates
            present(
                passed.candidates,
                lowering_pb2.Candidates(
                    forced=[graph_messages.order_message(o) for o in forced],
                    pairs=[
                        lowering_pb2.Relations(
                            relations=[graph_messages.order_message(o) for o in p]
                        )
                        for p in pairs
                    ],
                ),
            )
    return message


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
        candidates = (
            _orders_of(given.forced, f"{field}.candidates.forced"),
            tuple(
                _orders_of(p.relations, f"{field}.candidates.pairs[{i}].relations")
                for i, p in enumerate(given.pairs)
            ),
        )
    return Found(clusters=clusters, candidates=candidates)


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
