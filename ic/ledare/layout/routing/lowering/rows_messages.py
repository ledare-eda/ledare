"""The lowering's rows (`rows.Rows`) as the message that the rows'
placement gives and the lowering's request imports (rows/placed.proto,
`ledare.rows.Rows`), and back: `message_of` and `rows_of_message`, each the
other's inverse. A mapping is the message's entries in its order, and a
shape that ``owners`` and ``edges`` key an index into ``shapes``, the first
there that is equal to it and of its source, so that the rows come back
equal, their mappings in the same order and their keys of the same
sources."""

from __future__ import annotations

from collections.abc import Iterable, Mapping
from types import MappingProxyType
from typing import Literal

from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.lowering.rows import (
    Contact,
    Frame,
    Object,
    Role,
    Row,
    Rows,
)
from ic.ledare.layout.rows import placed_pb2
from ic.ledare.layout.rows.facing import Edges
from ic.ledare.layout.rows.placed import (
    Align,
    Apart,
    AtLeast,
    Gap,
    Reach,
    Stepped,
    StepReach,
)

Kind = Literal["gate", "sd", "rail", "terminal"]

_KINDS: dict[Kind, placed_pb2.Contact.Kind] = {
    "gate": placed_pb2.Contact.GATE,
    "sd": placed_pb2.Contact.SD,
    "rail": placed_pb2.Contact.RAIL,
    "terminal": placed_pb2.Contact.TERMINAL,
}
_ROLES: dict[Role | None, placed_pb2.Object.Role] = {
    None: placed_pb2.Object.NONE,
    "bound": placed_pb2.Object.BOUND,
    "rail": placed_pb2.Object.RAIL,
    "metal": placed_pb2.Object.METAL,
    "support": placed_pb2.Object.SUPPORT,
}
_SIDES = {"top": placed_pb2.Align.TOP, "bottom": placed_pb2.Align.BOTTOM}


def message_of(rows: Rows) -> placed_pb2.Rows:
    """``rows`` as the message: every field, its mappings' entries in their
    order. A shape that ``owners`` or ``edges`` keys that isn't among
    ``shapes``, of its source, is an error."""
    index: dict[tuple[Shape, int], int] = {}
    for i, s in enumerate(rows.shapes):
        index.setdefault((s, s.source), i)

    def at(s: Shape) -> int:
        found = index.get((s, s.source))
        if found is None:
            raise ValueError(f"{s} is keyed but none of the rows' shapes")
        return found

    return placed_pb2.Rows(
        rows=[_row(r) for r in rows.rows],
        frames=[
            placed_pb2.Frame(
                name=f.name,
                rows=f.rows,
                offset=f.offset,
                envelope=f.envelope.proto(),
                extent=f.extent.proto(),
                shapes=[_shape(s) for s in f.shapes],
            )
            for f in rows.frames
        ],
        pins=[placed_pb2.Pin(name=n, shape=_shape(s)) for n, s in rows.pins.items()],
        objects=[_object(n, o) for n, o in rows.objects.items()],
        anchors=[placed_pb2.Anchor(name=n, row=r) for n, r in rows.anchors.items()],
        owners=[placed_pb2.Owner(shape=at(s), row=r) for s, r in rows.owners.items()],
        edges=[
            placed_pb2.Edges(
                shape=at(s),
                bottom=placed_pb2.Edge(row=low[0], above=low[1]),
                top=placed_pb2.Edge(row=high[0], above=high[1]),
            )
            for s, (low, high) in rows.edges.items()
        ],
        reaches=[_reach(r) for r in rows.reaches],
        stepped=[
            placed_pb2.Stepped(
                row=s.row,
                steps=[
                    placed_pb2.StepReach(
                        limit=step.limit,
                        reach=_reach(step.reach),
                        apart=[
                            placed_pb2.Apart(
                                lower=a.lower,
                                upper=a.upper,
                                least=a.least,
                                reason=a.reason,
                            )
                            for a in step.apart
                        ],
                    )
                    for step in s.steps
                ],
            )
            for s in rows.stepped
        ],
        least=rows.least,
        stated=[_gap(g) for g in rows.stated],
        frame_gaps=[_gap(g) for g in rows.frame_gaps],
        align=_align(rows.align),
        shapes=[_shape(s) for s in rows.shapes],
    )


def rows_of_message(message: placed_pb2.Rows) -> Rows:
    """The rows that ``message`` holds, as `message_of` gives them. A
    message that no rows give is a ValueError that names its field: a gap,
    an alignment, a contact's kind or an object's role of no value; a
    shape's index outside ``shapes``; or a name, or a shape, that a mapping
    holds twice."""
    shapes = tuple(_shape_of(s) for s in message.shapes)

    def shape(field: str, index: int) -> Shape:
        if not 0 <= index < len(shapes):
            raise ValueError(
                f"{field}: shape {index} of {len(shapes)} shapes is none of them"
            )
        return shapes[index]

    return Rows(
        rows=tuple(_row_of(r) for r in message.rows),
        frames=tuple(
            Frame(
                f.name,
                tuple(f.rows),
                f.offset,
                _rect_of(f.envelope),
                _rect_of(f.extent),
                tuple(_shape_of(s) for s in f.shapes),
            )
            for f in message.frames
        ),
        pins=_unique("pins", ((p.name, _shape_of(p.shape)) for p in message.pins)),
        objects=_unique("objects", ((o.name, _object_of(o)) for o in message.objects)),
        anchors=_unique("anchors", ((a.name, a.row) for a in message.anchors)),
        owners=_unique(
            "owners", ((shape("owners", o.shape), o.row) for o in message.owners)
        ),
        edges=_unique(
            "edges",
            ((shape("edges", e.shape), _edges_of(e)) for e in message.edges),
        ),
        reaches=tuple(_reach_of(r) for r in message.reaches),
        stepped=tuple(
            Stepped(
                s.row,
                tuple(
                    StepReach(
                        step.limit,
                        _reach_of(step.reach),
                        tuple(
                            Apart(a.lower, a.upper, a.least, a.reason)
                            for a in step.apart
                        ),
                    )
                    for step in s.steps
                ),
            )
            for s in message.stepped
        ),
        least=tuple(message.least),
        stated=tuple(_gap_of(g) for g in message.stated),
        frame_gaps=tuple(_gap_of(g) for g in message.frame_gaps),
        align=_align_of(message) if message.HasField("align") else None,
        shapes=shapes,
    )


def _shape(s: Shape) -> cell_pb2.Shape:
    return cell_pb2.Shape(
        layer=s.layer,
        net=s.net,
        rect=s.rect.proto(),
        source=cell_pb2.Shape.Source.Name(s.source),
        relaxed_strip=s.relaxed_strip,
    )


def _shape_of(m: cell_pb2.Shape) -> Shape:
    return Shape(m.layer, _rect_of(m.rect), m.net, m.source, m.relaxed_strip)


def _rect_of(m: cell_pb2.Rect) -> Rect:
    return Rect(m.x0, m.y0, m.x1, m.y1)


def _contact(c: Contact) -> placed_pb2.Contact:
    message = placed_pb2.Contact(
        name=c.name,
        shape=_shape(c.shape),
        region=c.region.proto(),
        kind=_KINDS[c.kind],
        matched=c.matched,
    )
    if c.up is not None:
        message.up = c.up
    return message


def _unique[K, V](field: str, items: Iterable[tuple[K, V]]) -> Mapping[K, V]:
    """``items`` as a read-only mapping, in their order; a ValueError where
    a key comes twice, as no mapping holds it so."""
    found: dict[K, V] = {}
    for key, value in items:
        if key in found:
            raise ValueError(f"{field}: {key!r} comes twice")
        found[key] = value
    return MappingProxyType(found)


def _contact_of(m: placed_pb2.Contact) -> Contact:
    kind = next((k for k, v in _KINDS.items() if v == m.kind), None)
    if kind is None:
        raise ValueError(f"contact {m.name!r}: kind {m.kind} is none of a contact's")
    return Contact(
        m.name,
        _shape_of(m.shape),
        _rect_of(m.region),
        kind,
        m.up if m.HasField("up") else None,
        m.matched,
    )


def _row(r: Row) -> placed_pb2.Row:
    message = placed_pb2.Row(
        name=r.name,
        offset=r.offset,
        envelope=r.envelope.proto(),
        frame=r.frame,
        contacts=[_contact(c) for c in r.contacts],
        clearance=r.clearance,
    )
    if r.rail is not None:
        message.rail.CopyFrom(_contact(r.rail))
    return message


def _row_of(m: placed_pb2.Row) -> Row:
    return Row(
        m.name,
        m.offset,
        _rect_of(m.envelope),
        m.frame,
        _contact_of(m.rail) if m.HasField("rail") else None,
        tuple(_contact_of(c) for c in m.contacts),
        m.clearance,
    )


def _object(name: str, o: Object) -> placed_pb2.Object:
    return placed_pb2.Object(
        name=name,
        rect=o.rect.proto(),
        layers=o.layers,
        spaces=[placed_pb2.Space(layer=k, nm=v) for k, v in o.spaces.items()],
        row=o.row,
        role=_ROLES[o.role],
        net=o.net,
    )


def _object_of(m: placed_pb2.Object) -> Object:
    if m.role not in _ROLES.values():
        raise ValueError(f"object {m.name!r}: role {m.role} is none of an object's")
    role = next(k for k, v in _ROLES.items() if v == m.role)
    return Object(
        _rect_of(m.rect),
        tuple(m.layers),
        _unique(f"object {m.name!r}'s spaces", ((s.layer, s.nm) for s in m.spaces)),
        m.row,
        role,
        m.net,
    )


def _edges_of(m: placed_pb2.Edges) -> Edges:
    return (m.bottom.row, m.bottom.above), (m.top.row, m.top.above)


def _reach(r: Reach) -> placed_pb2.Reach:
    return placed_pb2.Reach(lower=r.lower, upper=r.upper, most=r.most, reason=r.reason)


def _reach_of(m: placed_pb2.Reach) -> Reach:
    return Reach(m.lower, m.upper, m.most, m.reason)


def _gap(g: Gap) -> placed_pb2.Gap:
    if isinstance(g, AtLeast):
        return placed_pb2.Gap(at_least=g.nm)
    return placed_pb2.Gap(nm=g)


def _gap_of(m: placed_pb2.Gap) -> Gap:
    which = m.WhichOneof("gap")
    if which is None:
        raise ValueError("a gap is neither nm nor at_least")
    return AtLeast(m.at_least) if which == "at_least" else m.nm


def _align(align: Align | None) -> placed_pb2.Align | None:
    if align is None:
        return None
    if isinstance(align, str):
        return placed_pb2.Align(side=_SIDES[align])
    return placed_pb2.Align(rows=placed_pb2.Align.Named(rows=align))


def _align_of(message: placed_pb2.Rows) -> Align:
    align = message.align
    which = align.WhichOneof("align")
    if which == "rows":
        return tuple(align.rows.rows)
    if which is None:
        raise ValueError("align is set, but is neither a side nor rows")
    if align.side == placed_pb2.Align.TOP:
        return "top"
    if align.side == placed_pb2.Align.BOTTOM:
        return "bottom"
    raise ValueError(f"align: side {align.side} is neither top nor bottom")
