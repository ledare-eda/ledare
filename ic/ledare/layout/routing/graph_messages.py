"""The routing IR as messages (graph.proto), both ways: a graph
(`message_of`, `graph_of_message`), an access's bound
(`access_bound_message`, `access_bound_of_message`) and an order
(`order_message`, `order_of_message`), each of the same
frozen records that graph.py and orders.py hold, a node's class its
oneof's case, each tuple a repeated field in its order and each `Literal`
an enum (ic/ledare/docs/proposals/lowering.md, "The messages and the
program").

The way back refuses, with a ValueError that names the field, what the
records can't hold or what the lowering would read wrongly: a oneof or a
required message left unset, an enum UNSPECIFIED or of a value that the
file doesn't know, and a name repeated where the lowering asks for unique
names (the nodes' and segments' together, and each of the
correspondences', accesses', spacings', widths' and same metals')."""

from __future__ import annotations

from collections.abc import Iterable, Mapping
from typing import Literal, TypeVar

from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing import graph_pb2
from ic.ledare.layout.routing.graph import (
    AccessBound,
    Boundary,
    Correspondence,
    Direction,
    Export,
    Graph,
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
)
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.transforms import Transform

_L = TypeVar("_L", bound=str)
_E = TypeVar("_E", bound=int)

# The Literals of graph.py's and orders.py's records that have no name there.
_Axis = Literal["x", "y"]
_AccessSide = Literal["up", "down"]
_BoundSide = Literal["above", "below"]
_OrderDirection = Literal["left_to_right", "bottom_to_top", "top_to_bottom"]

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


def message_of(graph: Graph) -> graph_pb2.Graph:
    """``graph`` as a message, each of its tuples in its order. A
    ValueError where a field holds what its message can't, as a same
    metal's coverage other than "none" and "equal"."""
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
            )
            for s in graph.segments
        ],
        orders=[order_message(o) for o in graph.orders],
        exports=[
            graph_pb2.Export(net=e.net, segment=e.segment, run=e.run)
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
                name=s.name, a=list(s.a), b=list(s.b), times=s.times, label=s.label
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
    )


def graph_of_message(message: graph_pb2.Graph) -> Graph:
    """The graph that ``message`` holds, each repeated field a tuple in its
    order: refused with a ValueError naming the field where a oneof or a
    required message is unset, an enum is UNSPECIFIED or unknown, or a
    name repeats where the lowering asks for unique ones."""
    nodes = tuple(_node_of(n, f"graph.nodes[{i}]") for i, n in enumerate(message.nodes))
    segments = tuple(
        Segment(
            s.name,
            s.layer,
            s.start,
            s.end,
            _back(_DIRECTIONS, s.direction, f"graph.segments[{i}].direction"),
            s.width,
            s.continues,
        )
        for i, s in enumerate(message.segments)
    )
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
    for field, named in (
        ("correspondences", correspondences),
        ("accesses", accesses),
        ("spacings", spacings),
        ("widths", widths),
        ("same_metals", same_metals),
    ):
        _unique([item.name for item in named], field)
    return Graph(
        nodes,
        segments,
        tuple(
            order_of_message(o, f"graph.orders[{i}]")
            for i, o in enumerate(message.orders)
        ),
        tuple(Export(e.net, e.segment, e.run) for e in message.exports),
        correspondences,
        accesses,
        spacings,
        widths,
        same_metals,
    )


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
            raise ValueError(f"pin {node.name}: native_area {node.native_area!r}")
        return graph_pb2.Node(
            pin=graph_pb2.Pin(name=node.name, source=node.source, native_area=area)
        )
    if isinstance(node, Junction):
        return graph_pb2.Node(
            junction=graph_pb2.Junction(
                name=node.name, layer=node.layer, reaching=node.reaching
            )
        )
    if isinstance(node, Via):
        via = graph_pb2.Via(name=node.name, bottom=node.bottom, top=node.top)
        if node.at is not None:
            via.at = node.at
        if node.on is not None:
            via.on.CopyFrom(graph_pb2.Landing(first=node.on[0], second=node.on[1]))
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
        return Pin(pin.name, pin.source, _AREAS[pin.native_area])
    if kind == "junction":
        return Junction(
            message.junction.name, message.junction.layer, message.junction.reaching
        )
    if kind == "via":
        via = message.via
        on = (via.on.first, via.on.second) if via.HasField("on") else None
        return Via(
            via.name, via.bottom, via.top, via.at if via.HasField("at") else None, on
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
    )


def _pair(pair: tuple[str, str]) -> graph_pb2.Pair:
    return graph_pb2.Pair(first=pair[0], second=pair[1])


def _pair_of(
    message: graph_pb2.Correspondence, name: str, field: str
) -> tuple[str, str]:
    if not message.HasField(name):
        raise ValueError(f"{field}: unset")
    pair = getattr(message, name)
    return (pair.first, pair.second)


def _to(mapping: Mapping[_L, _E], value: _L, what: str) -> _E:
    """``value``'s number in ``mapping``, its enum's."""
    if value not in mapping:
        raise ValueError(f"{what} {value!r}: not one of {', '.join(mapping)}")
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
