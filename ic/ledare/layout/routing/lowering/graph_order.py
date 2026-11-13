"""The graph's order, the key that breaks the objective's ties
(decisions/authored_routing.md, "The lowering's objective is
lexicographic: ..."), and the native object that holds a shape drawn
before the routing."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph
from ic.ledare.layout.routing.lowering.placing import Footprint
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.lowering.rows import Object, Role, Rows
from ic.ledare.layout.tech import Tech


@dataclass(frozen=True)
class Places:
    """The graph's order, the key that breaks the objective's ties
    (decisions/authored_routing.md, "The lowering's objective is
    lexicographic: ..."), on the IR's places and roles, never a name's
    spelling: a graph object by its place in the graph's lists, its nodes
    and then its segments; a native object after every graph object, by its
    row's place among the layout's rows from the top, its role (the row's
    bound, its rail, a box of one net's metal, a contact's support), its
    rectangle in its row's frame and its net's place in the schematic's
    nets; one that no row holds after the rows', by its role, its rectangle
    in the layout's frame and its net's place; a layer by the PDK's order,
    bottom up."""

    graph: Mapping[str, int]
    native: Mapping[str, tuple[int, int, tuple[int, int, int, int], int]]
    layers: Mapping[str, int]
    nets: Mapping[str, int]
    # Where each native object's row's frame stands, x and y, in the
    # layout's: its frame's left edge and its row's offset as placed.
    frames: Mapping[str, tuple[int, int]] = field(default_factory=dict)

    def of(self, name: str) -> tuple[object, ...]:
        """An object's key: a graph object's, a native object's, or, after
        both, the name of what neither holds."""
        if name in self.graph:
            return (0, self.graph[name])
        if name in self.native:
            return (1, self.native[name])
        return (2, name)

    def layer(self, layer: str) -> int:
        return self.layers.get(layer, len(self.layers))

    def net(self, net: str) -> int:
        """A net's place, a shape of no net after every net's."""
        return self.nets.get(net, len(self.nets))

    def shape(self, f: Footprint, base: Shape | None) -> tuple[object, ...]:
        """A shape's key: a routing shape's, its owner and its layer, a
        node's pads by layer from the bottom up, a segment's wire after
        every node's; one drawn before the routing (``base``) after every
        routing shape, by its holder (`holder`), its layer, its rectangle
        in its holder's frame, pinned or not, and its net's place."""
        if base is None:
            return (0, self.of(f.owner), self.layer(f.layer))
        (dx, dy), r = self.frames.get(f.owner, (0, 0)), base.rect
        box = (r.x0 - dx, r.y0 - dy, r.x1 - dx, r.y1 - dy)
        return (1, self.of(f.owner), self.layer(base.layer), box, self.net(base.net))


# A native object's role's place in its key: a row's bound first, then its
# rail, its boxes of one net's metal and its contacts' supports, and an
# object that no row holds last.
_ROLES: Mapping[Role | None, int] = {
    "bound": 0,
    "rail": 1,
    "metal": 2,
    "support": 3,
    None: 4,
}


def places(request: Request, graph: Graph, *, tech: Tech) -> Places:
    """The graph's order for ``graph`` lowered on ``request``'s rows."""
    places = {n.name: i for i, n in enumerate(graph.nodes)}
    places.update({s.name: len(graph.nodes) + i for i, s in enumerate(graph.segments)})
    nets = {n: i for i, n in enumerate(request.circuit.module.netlist.nets)}
    layers: dict[str, int] = {}
    for cut in tech.rules.cuts:
        for layer in (*cut.below, cut.name, cut.above):
            layers.setdefault(layer, len(layers))
    native: dict[str, tuple[int, int, tuple[int, int, int, int], int]] = {}
    placed = request.placed.native_rows
    frames = _frames_of(placed)
    if placed is not None:
        rows = {r.name: k for k, r in enumerate(placed.rows)}
        for name, o in placed.objects.items():
            rect = o.rect
            dx, dy = frames[name]
            native[name] = (
                rows.get(o.row, len(placed.rows)),
                _ROLES[o.role],
                (rect.x0 - dx, rect.y0 - dy, rect.x1 - dx, rect.y1 - dy),
                nets.get(o.net, len(nets)),
            )
    return Places(places, native, layers, nets, frames)


def _frames_of(placed: Rows | None) -> dict[str, tuple[int, int]]:
    """Where the frame of each of ``placed``'s objects stands, x and y, in
    the layout's: its row's frame's left edge and the row's offset as
    placed, or the layout's origin where no row holds it."""
    if placed is None:
        return {}
    frames = {f.name: f.envelope.x0 for f in placed.frames}
    rows = {r.name: (frames.get(r.frame, 0), r.offset) for r in placed.rows}
    return {n: rows.get(o.row, (0, 0)) for n, o in placed.objects.items()}


# The holder of a shape drawn before the routing that no placed object holds
# (`holder`), which no order can name.
UNHELD = "existing geometry"


def holder(objects: Mapping[str, Object], rect: Rect, places: Places) -> str:
    """The native object that holds a shape drawn before the routing at
    ``rect``: the smallest whose rectangle contains it, by area, the first
    by the native objects' key among those as small (``places``); `UNHELD`
    where none does."""
    containing: list[tuple[int, tuple[object, ...], str]] = []
    for name, o in objects.items():
        box = o.rect
        if (
            box.x0 <= rect.x0
            and box.y0 <= rect.y0
            and box.x1 >= rect.x1
            and box.y1 >= rect.y1
        ):
            containing.append((box.area, places.of(name), name))
    return min(containing)[2] if containing else UNHELD
