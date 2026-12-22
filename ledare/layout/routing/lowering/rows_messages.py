# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The lowering's rows (`rows.Rows`) as the message that the rows'
placement gives and the lowering's request imports (rows/placed.proto,
`ledare.rows.Rows`), and back: `message_of` and `rows_of_message`, each the
other's inverse, and a gap, which a drawing's choices' values hold too
(`gap_message`, `gap_of_message`). A mapping is the message's entries in its order, and a
shape that ``owners`` and ``edges`` key an index into ``shapes``, the first
there that is equal to it and of its source, so that the rows come back
equal, their mappings in the same order and their keys of the same
sources."""

from __future__ import annotations

from collections.abc import Iterable, Mapping
from types import MappingProxyType
from typing import Literal

from ledare.layout import cell_pb2
from ledare.layout.cell import DeviceRectRecord, Shape
from ledare.layout.geometry import Rect
from ledare.layout.routing.graph_messages import Unheld
from ledare.layout.routing.lowering.rows import (
    Contact,
    Frame,
    Object,
    Role,
    Row,
    Rows,
)
from ledare.layout.rows import placed_pb2
from ledare.layout.rows.facing import Edges
from ledare.layout.rows.placed import (
    Align,
    AlignLink,
    Apart,
    AtLeast,
    Gap,
    MatchedGroup,
    MatchedMember,
    PlacedChannels,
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
                shapes=[shape_message(s) for s in f.shapes],
                device_class=f.device_class,
            )
            for f in rows.frames
        ],
        pins=[
            placed_pb2.Pin(name=n, shape=shape_message(s)) for n, s in rows.pins.items()
        ],
        objects=[object_message(n, o) for n, o in rows.objects.items()],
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
        beyond=[
            placed_pb2.Apart(
                lower=a.lower, upper=a.upper, least=a.least, reason=a.reason
            )
            for a in rows.beyond
        ],
        marker_bounds=[
            placed_pb2.Apart(
                lower=a.lower, upper=a.upper, least=a.least, reason=a.reason
            )
            for a in rows.marker_bounds
        ],
        viewed=[
            placed_pb2.Viewed(shape=at(s), rows=list(names))
            for s, names in rows.viewed.items()
        ],
        stated=[gap_message(g) for g in rows.stated],
        frame_gaps=[gap_message(g) for g in rows.frame_gaps],
        align=_align(rows.align),
        shapes=[shape_message(s) for s in rows.shapes],
        matched_groups=[
            placed_pb2.MatchedGroup(
                group=g.group,
                members=g.members,
                no_unrelated_conductors=g.no_unrelated_conductors,
                equal_metal_coverage=g.equal_metal_coverage,
                held=[
                    placed_pb2.MatchedMember(
                        member=m.member,
                        nets=m.nets,
                        instance=m.instance,
                        row=m.row,
                        channels=[r.proto() for r in m.channels],
                    )
                    for m in g.held
                ],
            )
            for g in rows.matched_groups
        ],
        placed_channels=[
            placed_pb2.PlacedChannels(
                instance=c.instance,
                row=c.row,
                channels=[r.proto() for r in c.channels],
            )
            for c in rows.placed_channels
        ],
        fingers=[
            cell_pb2.DeviceRect(device=f.device, rect=f.rect.proto())
            for f in rows.fingers
        ],
    )


def rows_of_message(message: placed_pb2.Rows) -> Rows:
    """The rows that ``message`` holds, as `message_of` gives them. A
    message that no rows give is a ValueError that names its field: a gap,
    an alignment, a contact's kind, an object's role or a shape's source of
    no value; an empty rectangle, a record's channel among them; a shape's
    index outside ``shapes``; or a name, or a shape, that a mapping holds
    twice. It reads no field against another: a row's frame, a name of a
    row, or a record's row or cell, may name none (messages.py checks what
    the lowering reads so)."""
    shapes = tuple(
        shape_of_message(s, f"shapes[{i}]") for i, s in enumerate(message.shapes)
    )

    def shape(field: str, index: int) -> Shape:
        # The message's own reference: `owners` and `edges` key a shape by
        # its index in `shapes`, which must name one of them (below 0,
        # Python's index would take another).
        if not 0 <= index < len(shapes):
            raise ValueError(
                f"{field}: shape {index} of {len(shapes)} shapes is none of them"
            )
        return shapes[index]

    return Rows(
        rows=tuple(_row_of(r, f"rows[{i}]") for i, r in enumerate(message.rows)),
        frames=tuple(
            Frame(
                f.name,
                tuple(f.rows),
                f.offset,
                _rect_of(f.envelope, f"frames[{i}].envelope"),
                _rect_of(f.extent, f"frames[{i}].extent"),
                tuple(
                    shape_of_message(s, f"frames[{i}].shapes[{j}]")
                    for j, s in enumerate(f.shapes)
                ),
                f.device_class,
            )
            for i, f in enumerate(message.frames)
        ),
        pins=_unique(
            "pins",
            (
                (p.name, shape_of_message(p.shape, f"pins[{i}].shape"))
                for i, p in enumerate(message.pins)
            ),
        ),
        objects=_unique(
            "objects",
            (
                (o.name, object_of_message(o, f"objects[{i}]"))
                for i, o in enumerate(message.objects)
            ),
        ),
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
        beyond=tuple(
            Apart(a.lower, a.upper, a.least, a.reason) for a in message.beyond
        ),
        marker_bounds=tuple(
            Apart(a.lower, a.upper, a.least, a.reason) for a in message.marker_bounds
        ),
        viewed=_unique(
            "viewed",
            ((shape("viewed", v.shape), tuple(v.rows)) for v in message.viewed),
        ),
        stated=tuple(gap_of_message(g) for g in message.stated),
        frame_gaps=tuple(gap_of_message(g) for g in message.frame_gaps),
        align=_align_of(message) if message.HasField("align") else None,
        shapes=shapes,
        matched_groups=tuple(
            MatchedGroup(
                g.group,
                tuple(g.members),
                g.no_unrelated_conductors,
                g.equal_metal_coverage,
                tuple(
                    MatchedMember(
                        m.member,
                        tuple(m.nets),
                        m.instance,
                        m.row,
                        tuple(
                            _rect_of(r, f"matched_groups[{i}].held[{j}].channels[{k}]")
                            for k, r in enumerate(m.channels)
                        ),
                    )
                    for j, m in enumerate(g.held)
                ),
            )
            for i, g in enumerate(message.matched_groups)
        ),
        placed_channels=tuple(
            PlacedChannels(
                c.instance,
                c.row,
                tuple(
                    _rect_of(r, f"placed_channels[{i}].channels[{k}]")
                    for k, r in enumerate(c.channels)
                ),
            )
            for i, c in enumerate(message.placed_channels)
        ),
        fingers=tuple(
            DeviceRectRecord(f.device, _rect_of(f.rect, f"fingers[{i}]"))
            for i, f in enumerate(message.fingers)
        ),
    )


def shape_message(s: Shape) -> cell_pb2.Shape:
    """``s`` as cell.proto's `Shape`, its source too, which the lowering's
    requests carry (messages.py): an `Unheld` where its source is none of
    cell.proto's `Shape.Source`."""
    if s.source not in cell_pb2.Shape.Source.values():
        known = ", ".join(cell_pb2.Shape.Source.keys())
        raise Unheld(f"shape source {s.source!r}: not one of {known}")
    return cell_pb2.Shape(
        layer=s.layer,
        net=s.net,
        rect=s.rect.proto(),
        source=cell_pb2.Shape.Source.Name(s.source),
        relaxed_strip=s.relaxed_strip,
    )


def shape_of_message(m: cell_pb2.Shape, field: str = "shape") -> Shape:
    """The shape that ``m`` holds, `shape_message`'s inverse: a
    ValueError, naming ``field``, where its source is a value that
    cell.proto doesn't know or its rectangle is empty."""
    if m.source not in cell_pb2.Shape.Source.values():
        raise ValueError(f"{field}.source: unknown value {m.source}")
    return Shape(
        m.layer, _rect_of(m.rect, f"{field}.rect"), m.net, m.source, m.relaxed_strip
    )


def _rect_of(m: cell_pb2.Rect, field: str) -> Rect:
    """The rectangle that ``m`` holds: an empty one refused, naming
    ``field``."""
    try:
        return Rect(m.x0, m.y0, m.x1, m.y1)
    except ValueError as error:
        raise ValueError(f"{field}: {error}") from None


def _contact(c: Contact) -> placed_pb2.Contact:
    message = placed_pb2.Contact(
        name=c.name,
        shape=shape_message(c.shape),
        region=c.region.proto(),
        kind=_KINDS[c.kind],
        matched=c.matched,
        upright=c.upright,
        no_cuts=[placed_pb2.NoCut(cut=cut, why=why) for cut, why in c.no_cuts],
        scope=c.scope,
        device=c.device,
        terminal=c.terminal,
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


def _contact_of(m: placed_pb2.Contact, field: str) -> Contact:
    kind = next((k for k, v in _KINDS.items() if v == m.kind), None)
    if kind is None:
        raise ValueError(f"contact {m.name!r}: kind {m.kind} is none of a contact's")
    if m.upright and kind != "rail":
        raise ValueError(f"contact {m.name!r}: it stands upright, but is no rail")
    return Contact(
        m.name,
        shape_of_message(m.shape, f"{field}.shape"),
        _rect_of(m.region, f"{field}.region"),
        kind,
        m.up if m.HasField("up") else None,
        m.matched,
        m.upright,
        tuple((n.cut, n.why) for n in m.no_cuts),
        m.scope,
        m.device,
        m.terminal,
    )


def _row(r: Row) -> placed_pb2.Row:
    message = placed_pb2.Row(
        name=r.name,
        offset=r.offset,
        envelope=r.envelope.proto(),
        frame=r.frame,
        contacts=[_contact(c) for c in r.contacts],
        clearance=r.clearance,
        markers=list(r.markers),
    )
    if r.rail is not None:
        message.rail.CopyFrom(_contact(r.rail))
    return message


def _row_of(m: placed_pb2.Row, field: str) -> Row:
    # A tap row's rail lies across its row, whatever a contact may say.
    if m.HasField("rail") and m.rail.upright:
        raise ValueError(
            f"contact {m.rail.name!r}: a tap row's rail lies across its row, "
            "so it doesn't stand upright"
        )
    return Row(
        m.name,
        m.offset,
        _rect_of(m.envelope, f"{field}.envelope"),
        m.frame,
        _contact_of(m.rail, f"{field}.rail") if m.HasField("rail") else None,
        tuple(
            _contact_of(c, f"{field}.contacts[{i}]") for i, c in enumerate(m.contacts)
        ),
        m.clearance,
        tuple(m.markers),
    )


def object_message(name: str, o: Object) -> placed_pb2.Object:
    """``o``, keyed ``name``, as placed.proto's `Object`, which the
    lowering's requests carry (messages.py): an `Unheld` where its role is
    none of an object's."""
    if o.role not in _ROLES:
        known = ", ".join(repr(r) for r in _ROLES)
        raise Unheld(f"object {name!r}: role {o.role!r}: not one of {known}")
    return placed_pb2.Object(
        name=name,
        rect=o.rect.proto(),
        layers=o.layers,
        spaces=[placed_pb2.Space(layer=k, nm=v) for k, v in o.spaces.items()],
        row=o.row,
        role=_ROLES[o.role],
        net=o.net,
        no_layers=o.no_layers,
        crosses=[placed_pb2.Cross(layer=a, other=b, nm=nm) for a, b, nm in o.crosses],
        net_spaces=[placed_pb2.Space(layer=k, nm=v) for k, v in o.net_spaces.items()],
    )


def object_of_message(m: placed_pb2.Object, field: str = "object") -> Object:
    """The object that ``m`` holds, `object_message`'s inverse; a
    ValueError where its role is none of an object's, its rectangle,
    ``field``'s, is empty, a space's layer comes twice, or it stands for no
    layer but lists layers or spaces. Its cells (`Object.cells`), which the
    layout view draws, the lowering doesn't read."""
    if m.role not in _ROLES.values():
        raise ValueError(f"object {m.name!r}: role {m.role} is none of an object's")
    if m.no_layers and (m.layers or m.spaces):
        raise ValueError(
            f"object {m.name!r}: it stands for no layer, so it lists no layers "
            "and no spaces of its own"
        )
    role = next(k for k, v in _ROLES.items() if v == m.role)
    return Object(
        _rect_of(m.rect, f"{field}.rect"),
        tuple(m.layers),
        _unique(f"object {m.name!r}'s spaces", ((s.layer, s.nm) for s in m.spaces)),
        m.row,
        role,
        m.net,
        m.no_layers,
        tuple((c.layer, c.other, c.nm) for c in m.crosses),
        _unique(
            f"object {m.name!r}'s spaces from its own net",
            ((s.layer, s.nm) for s in m.net_spaces),
        ),
    )


def _edges_of(m: placed_pb2.Edges) -> Edges:
    return (m.bottom.row, m.bottom.above), (m.top.row, m.top.above)


def _reach(r: Reach) -> placed_pb2.Reach:
    return placed_pb2.Reach(lower=r.lower, upper=r.upper, most=r.most, reason=r.reason)


def _reach_of(m: placed_pb2.Reach) -> Reach:
    return Reach(m.lower, m.upper, m.most, m.reason)


def gap_message(g: Gap) -> placed_pb2.Gap:
    """A gap as its message holds it, the rows' and a drawing's choices'
    (messages.py): pinned at ``nm``, or at least ``at_least``."""
    if isinstance(g, AtLeast):
        return placed_pb2.Gap(at_least=g.nm)
    return placed_pb2.Gap(nm=g)


def gap_of_message(m: placed_pb2.Gap) -> Gap:
    """The gap that ``m`` holds: refused where it is neither, or at least
    a length below 0, as `AtLeast` refuses it."""
    which = m.WhichOneof("gap")
    if which is None:
        raise ValueError("a gap is neither nm nor at_least")
    return AtLeast(m.at_least) if which == "at_least" else m.nm


def _align(align: Align | None) -> placed_pb2.Align | None:
    if align is None:
        return None
    if isinstance(align, str):
        return placed_pb2.Align(side=_SIDES[align])
    if align and isinstance(align[0], AlignLink):
        return placed_pb2.Align(
            links=placed_pb2.Align.Links(
                links=[
                    placed_pb2.Align.Link(
                        frame=link.frame,
                        reference=link.reference,
                        row=link.row,
                        ref_row=link.ref_row,
                    )
                    for link in align
                    if isinstance(link, AlignLink)
                ]
            )
        )
    return placed_pb2.Align(
        rows=placed_pb2.Align.Named(
            rows=[name for name in align if isinstance(name, str)]
        )
    )


def _align_of(message: placed_pb2.Rows) -> Align:
    align = message.align
    which = align.WhichOneof("align")
    if which == "rows":
        return tuple(align.rows.rows)
    if which == "links":
        return tuple(
            AlignLink(link.frame, link.reference, link.row, link.ref_row)
            for link in align.links.links
        )
    if which is None:
        raise ValueError("align is set, but is neither a side nor rows")
    if align.side == placed_pb2.Align.TOP:
        return "top"
    if align.side == placed_pb2.Align.BOTTOM:
        return "bottom"
    raise ValueError(f"align: side {align.side} is neither top nor bottom")
