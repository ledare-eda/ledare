# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The routing IR as messages (graph.proto), both ways: a graph
(`message_of`, `graph_of_message`), an access's bound
(`access_bound_message`, `access_bound_of_message`) and an order
(`order_message`, `order_of_message`), each of the same
frozen records that graph.py and orders.py hold, a node's class its
oneof's case, each tuple a repeated field in its order and each `Literal`
an enum (docs/proposals/done/lowering.md, "The messages and the
program").

The way there refuses what a record holds that its message can't: a word
that its enum doesn't hold (`Unheld`), and a whole number past the 64 bits
in which its message holds it or a str that doesn't encode to UTF-8 (`held`,
a LayoutError that names the field), each before the message is set; and a
within that holds its item's points at an end or on layers, which the
lowering's reading refuses, a LayoutError in its words
(`_within_message`).

The way back refuses, with a ValueError that names the field, what the
records can't hold or what the lowering would read wrongly: a oneof or a
required message left unset, an enum UNSPECIFIED or of a value that the
file doesn't know, and a name repeated where the lowering asks for unique
names (the nodes' and segments' together, and each of the
correspondences', accesses', spacings', widths', same metals', withins'
and distances')."""

from __future__ import annotations

import dataclasses
from collections.abc import Iterable, Mapping
from typing import Literal, TypeVar

from ledare.layout import cell_pb2
from ledare.layout.cell import Pin as CellPin
from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.graph import (
    AccessBound,
    Boundary,
    Correspondence,
    Direction,
    Distance,
    Export,
    Graph,
    HeadPairs,
    Junction,
    NativeAccess,
    Node,
    Pin,
    SameMetal,
    Segment,
    Side,
    Spacing,
    Via,
    Width,
    Within,
)
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.routing.transforms import Transform

_L = TypeVar("_L", bound=str)
_E = TypeVar("_E", bound=int)

# The Literals of graph.py's and orders.py's records that have no name there.
_Axis = Literal["x", "y"]
_AccessSide = Literal["up", "down"]
_BoundSide = Literal["above", "below", "left", "right"]
_OrderDirection = Literal["left_to_right", "bottom_to_top", "top_to_bottom"]
_End = Literal["neither", "left", "right"]

_SIDES: dict[Side, graph_pb2.Boundary.Side] = {
    "top": graph_pb2.Boundary.TOP,
    "bottom": graph_pb2.Boundary.BOTTOM,
    "left": graph_pb2.Boundary.LEFT,
    "right": graph_pb2.Boundary.RIGHT,
}
_DIRECTIONS: dict[Direction, graph_pb2.Segment.Direction] = {
    "right": graph_pb2.Segment.RIGHT,
    "left": graph_pb2.Segment.LEFT,
    "up": graph_pb2.Segment.UP,
    "down": graph_pb2.Segment.DOWN,
}
_ORDERS: dict[_OrderDirection, graph_pb2.SpatialOrder.Direction] = {
    "left_to_right": graph_pb2.SpatialOrder.LEFT_TO_RIGHT,
    "bottom_to_top": graph_pb2.SpatialOrder.BOTTOM_TO_TOP,
    "top_to_bottom": graph_pb2.SpatialOrder.TOP_TO_BOTTOM,
}
_TRANSFORMS: dict[Transform, graph_pb2.Correspondence.Transform] = {
    "mirror_x": graph_pb2.Correspondence.MIRROR_X,
    "mirror_y": graph_pb2.Correspondence.MIRROR_Y,
    "half_turn": graph_pb2.Correspondence.HALF_TURN,
}
_AXES: dict[_Axis, graph_pb2.Correspondence.Axis] = {
    "x": graph_pb2.Correspondence.X,
    "y": graph_pb2.Correspondence.Y,
}
_ACCESS_SIDES: dict[_AccessSide, graph_pb2.NativeAccess.Side] = {
    "up": graph_pb2.NativeAccess.UP,
    "down": graph_pb2.NativeAccess.DOWN,
}
_BOUND_SIDES: dict[_BoundSide, graph_pb2.AccessBound.Side] = {
    "above": graph_pb2.AccessBound.ABOVE,
    "below": graph_pb2.AccessBound.BELOW,
    "left": graph_pb2.AccessBound.LEFT,
    "right": graph_pb2.AccessBound.RIGHT,
}
# A pin's native area, by its enum number.
_AREAS: dict[int, bool | Literal["auto"]] = {
    graph_pb2.Pin.OFF: False,
    graph_pb2.Pin.REQUIRED: True,
    graph_pb2.Pin.AUTO: "auto",
}
_COVERAGES: dict[str, graph_pb2.SameMetal.Coverage] = {
    "none": graph_pb2.SameMetal.NONE,
    "equal": graph_pb2.SameMetal.EQUAL,
}
_ENDS: dict[_End, graph_pb2.Within.End] = {
    "neither": graph_pb2.Within.NEITHER,
    "left": graph_pb2.Within.LEFT,
    "right": graph_pb2.Within.RIGHT,
}


# The least and the most of a message's 64-bit whole number.
LEAST_64, MOST_64 = -(2**63), 2**63 - 1


class Unheld(ValueError):
    """A word of a record's that its message's enum doesn't hold, refused
    where the record is encoded: one that contradicts its field's
    annotation, or a same metal's coverage other than "none" and "equal".
    The lowering's caller refuses the request that holds it for it, a
    LayoutError in its words (routing/lowered.py)."""


def held_64(value: int, field: str) -> int:
    """``value``, which ``field``, a message's 64-bit whole number, holds:
    refused, a LayoutError that names the field and its bound, where it
    is past those 64 bits, before the message is set. A value that is no
    whole number is the message's to refuse, as its type is."""
    if isinstance(value, int) and not LEAST_64 <= value <= MOST_64:
        bound = "below" if value < LEAST_64 else "past"
        raise LayoutError(
            f"{field}: {value}, {bound} the 64 bits in which its message holds it"
        )
    return value


# A place within a value that `held` walks: the field's name at the root,
# and below it the place above and the step to it, a field's name, an
# index or a key, which a refusal alone writes out.
type _Place = str | tuple[_Place, str, object]


def held(
    value: object, field: str, *, unbounded: frozenset[tuple[type, str]] = frozenset()
) -> None:
    """Refuse what ``value``, which ``field`` names, holds that a message
    can't, before the message is set, each a LayoutError that names the
    field: a str that doesn't encode to UTF-8, as a lone surrogate, and a
    whole number past the 64 bits in which a message holds it (`held_64`),
    each within the records, tuples, sets and mappings that it holds, keys
    and members among them, but a record's fields that ``unbounded``
    names by its class, as a conflict's factors, which a message holds in
    decimal. Every whole number of the lowering's requests is a 64-bit
    field of its message's, or its message's own index of it."""
    _held(value, field, unbounded)


def _held(value: object, place: _Place, unbounded: frozenset[tuple[type, str]]) -> None:
    kind = type(value)
    if kind is Rect:
        # The most common record, whose edges are 64 bits, as `Rect` holds
        # them: nothing of it to refuse.
        return
    if kind is Shape or kind is CellPin:
        # The extension's records, by the fields that they match by, their
        # strs to be refused.
        assert isinstance(value, Shape | CellPin)
        for name in value.__match_args__:
            if (kind, name) not in unbounded:
                _held(getattr(value, name), (place, "field", name), unbounded)
        return
    if kind is str:
        assert isinstance(value, str)
        if not value.isascii():
            _utf_8(value, place)
        return
    if value is None or isinstance(value, (bool, float)):
        return
    if isinstance(value, str):
        if not value.isascii():
            _utf_8(value, place)
    elif isinstance(value, int):
        if not LEAST_64 <= value <= MOST_64:
            held_64(value, _written(place))
    elif isinstance(value, (tuple, list)):
        for i, item in enumerate(value):
            _held(item, (place, "index", i), unbounded)
    elif isinstance(value, (set, frozenset)):
        for i, item in enumerate(sorted(value, key=repr)):
            _held(item, (place, "member", i), unbounded)
    elif isinstance(value, Mapping):
        for key, item in value.items():
            _held(key, (place, "key", key), unbounded)
            _held(item, (place, "index", key), unbounded)
    elif dataclasses.is_dataclass(value) and not isinstance(value, type):
        names = _FIELDS.get(kind)
        if names is None:
            names = _FIELDS[kind] = tuple(f.name for f in dataclasses.fields(value))
        for name in names:
            if (kind, name) not in unbounded:
                _held(getattr(value, name), (place, "field", name), unbounded)


# The names of each record class's fields, as `held` reads them.
_FIELDS: dict[type, tuple[str, ...]] = {}


def _utf_8(text: str, place: _Place) -> None:
    try:
        text.encode("utf-8")
    except UnicodeEncodeError:
        if isinstance(place, tuple) and place[1] == "key":
            above = _written(place[0])
            raise LayoutError(f"{above}: the key {text!r}, which isn't UTF-8") from None
        raise LayoutError(f"{_written(place)}: {text!r}, which isn't UTF-8") from None


def _written(place: _Place) -> str:
    """``place`` as a refusal names it: ``graph.segments[0].width``,
    ``pins['R0.a'].rect.x1``, a set's member by its place in the order of
    its members' reprs, a mapping's key as its entry's."""
    if isinstance(place, str):
        return place
    above, step, part = place
    if step == "field":
        return f"{_written(above)}.{part}"
    if step == "index" and isinstance(part, int):
        return f"{_written(above)}[{part}]"
    if step == "index":
        return f"{_written(above)}[{part!r}]"
    if step == "member":
        return f"{_written(above)} member {part}"
    return f"{_written(above)}'s key"


def message_of(graph: Graph) -> graph_pb2.Graph:
    """``graph`` as a message, each of its tuples in its order. An `Unheld`
    where a field holds a word that its enum doesn't, as a same metal's
    coverage other than "none" and "equal", or a pair other than two
    names, and a LayoutError where a whole number is past the 64 bits
    that its message holds or a str doesn't encode to UTF-8 (`held`), or
    where a within holds its item's points at an end or on layers
    (`_within_message`), each before the message is set."""
    held(graph, "graph")
    return graph_pb2.Graph(
        nodes=[_node_message(n) for n in graph.nodes],
        segments=[
            graph_pb2.Segment(
                name=s.name,
                layer=s.layer,
                start=s.start,
                end=s.end,
                direction=_to(_DIRECTIONS, s.direction, "segment direction"),
                width=s.width,
                continues=s.continues,
                start_overhang=s.start_overhang,
                end_overhang=s.end_overhang,
            )
            for s in graph.segments
        ],
        orders=[order_message(o) for o in graph.orders],
        exports=[
            graph_pb2.Export(
                net=e.net, segment=e.segment, run=e.run, parts=list(e.parts)
            )
            for e in graph.exports
        ],
        correspondences=[
            graph_pb2.Correspondence(
                name=c.name,
                pairs=[_pair(p) for p in c.pairs],
                about=_pair(c.about),
                transform=_to(_TRANSFORMS, c.transform, "transform"),
                free=[_to(_AXES, axis, "free axis") for axis in c.free],
            )
            for c in graph.correspondences
        ],
        accesses=[
            graph_pb2.NativeAccess(
                name=a.name,
                pin=a.pin,
                landing=a.landing,
                side=_to(_ACCESS_SIDES, a.side, "access side"),
                envelope=list(a.envelope),
            )
            for a in graph.accesses
        ],
        spacings=[
            graph_pb2.Spacing(
                name=s.name,
                a=list(s.a),
                b=list(s.b),
                times=s.times,
                label=s.label,
            )
            for s in graph.spacings
        ],
        widths=[
            graph_pb2.Width(
                name=w.name,
                nets=list(w.nets),
                nm=w.nm,
                layers=list(w.layers),
                label=w.label,
            )
            for w in graph.widths
        ],
        same_metals=[
            graph_pb2.SameMetal(
                name=m.name,
                members=list(m.members),
                coverage=_to(_COVERAGES, m.coverage, "coverage"),
            )
            for m in graph.same_metals
        ],
        withins=[_within_message(w) for w in graph.withins],
        distances=[
            graph_pb2.Distance(
                name=d.name,
                first=d.first,
                second=d.second,
                most=d.most,
                label=d.label,
                across_y=d.across_y,
            )
            for d in graph.distances
        ],
        head_pairs=[
            graph_pb2.HeadPairs(name=h.name, heads=[_pair(p) for p in h.heads])
            for h in graph.head_pairs
        ],
        copper_groups=list(graph.copper_groups),
        sites=list(graph.sites),
    )


def _within_message(within: Within) -> graph_pb2.Within:
    """``within`` as a message: an `Unheld` where its end is no word of
    the enum's, and a LayoutError where it holds its item's points at an
    end or on layers, which the lowering's reading refuses
    (proofs/relations.rs, `withins_checked`), in its words, at the within's
    label: a point flush with an edge would put half the item past it, and a
    point has no layer. A client meets it before its request is set."""
    end = _to(_ENDS, within.end, "within end")
    if within.points:
        label = within.label or f"within {within.name}"
        if within.end != "neither":
            raise LayoutError(
                f"{label}: a within by its points takes no end, {within.end}, "
                f"as a point flush with {within.object}'s {within.end} edge "
                f"would put half of {within.item} past it"
            )
        if within.layers:
            raise LayoutError(
                f"{label}: a within by its points names no layers, "
                f"{', '.join(within.layers)}, as it holds no shape whose "
                "layer they would choose"
            )
    return graph_pb2.Within(
        name=within.name,
        item=within.item,
        object=within.object,
        end=end,
        layers=list(within.layers),
        label=within.label,
        points=within.points,
    )


def graph_of_message(message: graph_pb2.Graph) -> Graph:
    """The graph that ``message`` holds, each repeated field a tuple in its
    order: refused with a ValueError naming the field where a oneof or a
    required message is unset, an enum is UNSPECIFIED or unknown, or a
    name repeats where the lowering asks for unique ones."""
    nodes = tuple(_node_of(n, f"graph.nodes[{i}]") for i, n in enumerate(message.nodes))
    segments_list: list[Segment] = []
    for i, s in enumerate(message.segments):
        segments_list.append(
            Segment(
                s.name,
                s.layer,
                s.start,
                s.end,
                _back(_DIRECTIONS, s.direction, f"graph.segments[{i}].direction"),
                s.width,
                s.continues,
                s.start_overhang,
                s.end_overhang,
            )
        )
    segments = tuple(segments_list)
    _unique(
        [*(n.name for n in nodes), *(s.name for s in segments)], "nodes", "segments"
    )
    correspondences = tuple(
        Correspondence(
            c.name,
            tuple((p.first, p.second) for p in c.pairs),
            _pair_of(c, "about", f"graph.correspondences[{i}].about"),
            _back(_TRANSFORMS, c.transform, f"graph.correspondences[{i}].transform"),
            tuple(
                _back(_AXES, axis, f"graph.correspondences[{i}].free[{k}]")
                for k, axis in enumerate(c.free)
            ),
        )
        for i, c in enumerate(message.correspondences)
    )
    accesses = tuple(
        NativeAccess(
            a.name,
            a.pin,
            a.landing,
            _back(_ACCESS_SIDES, a.side, f"graph.accesses[{i}].side"),
            tuple(a.envelope),
        )
        for i, a in enumerate(message.accesses)
    )
    spacings = tuple(
        Spacing(s.name, tuple(s.a), tuple(s.b), s.times, s.label)
        for s in message.spacings
    )
    widths = tuple(
        Width(w.name, tuple(w.nets), w.nm, tuple(w.layers), w.label)
        for w in message.widths
    )
    same_metals = tuple(
        SameMetal(
            m.name,
            tuple(m.members),
            _back(_COVERAGES, m.coverage, f"graph.same_metals[{i}].coverage"),
        )
        for i, m in enumerate(message.same_metals)
    )
    withins = tuple(
        Within(
            w.name,
            w.item,
            w.object,
            _back(_ENDS, w.end, f"graph.withins[{i}].end"),
            tuple(w.layers),
            w.label,
            w.points,
        )
        for i, w in enumerate(message.withins)
    )
    distances = tuple(
        Distance(d.name, d.first, d.second, d.most, d.label, d.across_y)
        for d in message.distances
    )
    for field, named in (
        ("correspondences", correspondences),
        ("accesses", accesses),
        ("spacings", spacings),
        ("widths", widths),
        ("same_metals", same_metals),
        ("withins", withins),
        ("distances", distances),
    ):
        _unique([item.name for item in named], field)
    return Graph(
        nodes,
        segments,
        tuple(
            order_of_message(o, f"graph.orders[{i}]")
            for i, o in enumerate(message.orders)
        ),
        tuple(Export(e.net, e.segment, e.run, tuple(e.parts)) for e in message.exports),
        correspondences,
        accesses,
        spacings,
        widths,
        same_metals,
        withins,
        distances,
        tuple(
            HeadPairs(h.name, tuple((p.first, p.second) for p in h.heads))
            for h in message.head_pairs
        ),
        tuple(_copied(g, graph_pb2.CopperGroup) for g in message.copper_groups),
        tuple(_copied(s, graph_pb2.Site) for s in message.sites),
    )


def _copied[M: (graph_pb2.CopperGroup, graph_pb2.Site)](message: M, kind: type[M]) -> M:
    """A copy of ``message``, of its own, which no change of the message
    that held it reaches."""
    found = kind()
    found.CopyFrom(message)
    return found


def access_bound_message(bound: AccessBound) -> graph_pb2.AccessBound:
    """``bound`` as a message, its obstacle cell.proto's `Shape`."""
    shape = bound.obstacle
    return graph_pb2.AccessBound(
        access=bound.access,
        obstacle=cell_pb2.Shape(
            layer=shape.layer,
            net=shape.net,
            rect=shape.rect.proto(),
            source=_source(shape.source),
            relaxed_strip=shape.relaxed_strip,
        ),
        side=_to(_BOUND_SIDES, bound.side, "bound side"),
        limit=bound.limit,
    )


def access_bound_of_message(message: graph_pb2.AccessBound) -> AccessBound:
    """The bound that ``message`` holds: refused with a ValueError naming
    the field where its obstacle or the obstacle's rectangle is unset, the
    rectangle empty, the obstacle's source of a value that cell.proto
    doesn't know, or its side UNSPECIFIED or unknown."""
    if not message.HasField("obstacle"):
        raise ValueError("access bound obstacle: unset")
    shape = message.obstacle
    if not shape.HasField("rect"):
        raise ValueError("access bound obstacle.rect: unset")
    try:
        rect = Rect.of(shape.rect)
    except ValueError as error:
        raise ValueError(f"access bound obstacle.rect: {error}") from None
    if shape.source not in cell_pb2.Shape.Source.values():
        raise ValueError(f"access bound obstacle.source: unknown value {shape.source}")
    return AccessBound(
        message.access,
        Shape(shape.layer, rect, shape.net, shape.source, shape.relaxed_strip),
        _back(_BOUND_SIDES, message.side, "access bound side"),
        message.limit,
    )


def _source(source: int) -> str:
    """A shape's source by its name in cell.proto's `Shape.Source`: refused
    with a ValueError where it is none of them."""
    if source not in cell_pb2.Shape.Source.values():
        known = ", ".join(cell_pb2.Shape.Source.keys())
        raise ValueError(f"obstacle source {source}: not one of {known}")
    return cell_pb2.Shape.Source.Name(source)


def _node_message(node: Node) -> graph_pb2.Node:
    if isinstance(node, Pin):
        if node.native_area == "auto":
            area = graph_pb2.Pin.AUTO
        elif node.native_area is True:
            area = graph_pb2.Pin.REQUIRED
        elif node.native_area is False:
            area = graph_pb2.Pin.OFF
        else:
            raise Unheld(f"pin {node.name}: native_area {node.native_area!r}")
        return graph_pb2.Node(
            pin=graph_pb2.Pin(
                name=node.name,
                source=node.source,
                native_area=area,
                continues=node.continues,
            )
        )
    if isinstance(node, Junction):
        return graph_pb2.Node(
            junction=graph_pb2.Junction(
                name=node.name,
                layer=node.layer,
                reaching=node.reaching,
            )
        )
    if isinstance(node, Via):
        via = graph_pb2.Via(name=node.name, bottom=node.bottom, top=node.top)
        if node.at is not None:
            via.at = node.at
        on = _two(node.on, f"via {node.name}: on")
        if on is not None:
            via.on.CopyFrom(
                graph_pb2.Landing(first=on[0], second=on[1], layer=node.on_layer)
            )
        return graph_pb2.Node(via=via)
    return graph_pb2.Node(
        boundary=graph_pb2.Boundary(
            name=node.name,
            layer=node.layer,
            side=_to(_SIDES, node.side, "boundary side"),
        )
    )


def _node_of(message: graph_pb2.Node, field: str) -> Node:
    kind = message.WhichOneof("kind")
    if kind == "pin":
        pin = message.pin
        if pin.native_area not in _AREAS:
            raise ValueError(
                f"{field}.pin.native_area: {_unspecified(pin.native_area)}"
            )
        return Pin(pin.name, pin.source, _AREAS[pin.native_area], pin.continues)
    if kind == "junction":
        junction = message.junction
        return Junction(junction.name, junction.layer, junction.reaching)
    if kind == "via":
        via = message.via
        on = (via.on.first, via.on.second) if via.HasField("on") else None
        return Via(
            via.name,
            via.bottom,
            via.top,
            via.at if via.HasField("at") else None,
            on,
            via.on.layer if via.HasField("on") else "",
        )
    if kind == "boundary":
        boundary = message.boundary
        return Boundary(
            boundary.name,
            boundary.layer,
            _back(_SIDES, boundary.side, f"{field}.boundary.side"),
        )
    raise ValueError(f"{field}: its kind (pin, junction, via or boundary) is unset")


def order_message(order: SpatialOrder) -> graph_pb2.SpatialOrder:
    """``order`` as a message, which the lowering's decision carries too
    (lowering/messages.py)."""
    return graph_pb2.SpatialOrder(
        direction=_to(_ORDERS, order.direction, "order direction"),
        items=list(order.items),
        name=order.name,
        layers=list(order.layers),
        own=order.own,
        label=order.label,
        meets=order.meets,
    )


def order_of_message(message: graph_pb2.SpatialOrder, field: str) -> SpatialOrder:
    """The order that ``message`` holds, `order_message`'s inverse: refused
    with a ValueError naming ``field`` where its direction is UNSPECIFIED or
    unknown."""
    return SpatialOrder(
        _back(_ORDERS, message.direction, f"{field}.direction"),
        tuple(message.items),
        message.name,
        tuple(message.layers),
        message.own,
        message.label,
        message.meets,
    )


def _pair(pair: tuple[str, str]) -> graph_pb2.Pair:
    return graph_pb2.Pair(first=_two(pair, "pair")[0], second=pair[1])


def _two[T: tuple[str, str] | None](pair: T, what: str) -> T:
    """``pair``, which a message holds as two names: an `Unheld` where it
    is a tuple of other than two."""
    if isinstance(pair, tuple) and len(pair) != 2:
        raise Unheld(f"{what} {pair!r}: not two names")
    return pair


def _pair_of(
    message: graph_pb2.Correspondence, name: str, field: str
) -> tuple[str, str]:
    if not message.HasField(name):
        raise ValueError(f"{field}: unset")
    pair = getattr(message, name)
    return (pair.first, pair.second)


def _to(mapping: Mapping[_L, _E], value: _L, what: str) -> _E:
    """``value``'s number in ``mapping``, its enum's: an `Unheld` where
    it holds none."""
    if value not in mapping:
        raise Unheld(f"{what} {value!r}: not one of {', '.join(mapping)}")
    return mapping[value]


def _back(mapping: Mapping[_L, _E], number: int, field: str) -> _L:
    """The value of ``mapping`` whose enum number is ``number``: refused
    where it is UNSPECIFIED (0) or unknown."""
    for value, known in mapping.items():
        if known == number:
            return value
    raise ValueError(f"{field}: {_unspecified(number)}")


def _unspecified(number: int) -> str:
    return "unspecified" if number == 0 else f"unknown value {number}"


def _unique(names: Iterable[str], *fields: str) -> None:
    """Refuse a name that ``names`` repeats, of the graph's ``fields``."""
    seen: set[str] = set()
    for name in names:
        if name in seen:
            raise ValueError(
                f"graph.{' and '.join(fields)}: the name {name!r} repeats, "
                "where the lowering asks for unique names"
            )
        seen.add(name)
