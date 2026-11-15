"""The lowering's proofs: the graph's checks against its request
(`checked`), the separation proof (`separated`, `lacks`,
`_check_separation`), what it takes as one conductor (`one_conductor`,
`native_joints`) and the gaps between such shapes that no fill closes
(`_unfilled`), and the final check of the connections by one cut
(`check_single_cuts`)."""

from __future__ import annotations

from bisect import bisect_right
from collections import defaultdict
from collections.abc import Callable, Collection, Iterator, Mapping, Sequence
from dataclasses import replace
from typing import Literal, NamedTuple

from ic.ledare.layout import cut_connections
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.connectivity import cornered, facing_gap
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect, covered, regions_by
from ic.ledare.layout.routing.graph import (
    Boundary,
    Graph,
    Junction,
    Node,
    Pin,
    Segment,
    Side,
    Via,
)
from ic.ledare.layout.routing.lowering import spacings
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.failures import (
    Corner,
    Lacking,
    Unfilled,
    Unseparated,
)
from ic.ledare.layout.routing.lowering.graph_order import Places, holder
from ic.ledare.layout.routing.lowering.metric import Fault
from ic.ledare.layout.routing.lowering.placing import (
    Expr,
    Footprint,
    fixed,
    rounded_root,
    wide,
    wide_space,
)
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.lowering.results import (
    Clusters,
    Drawn,
    Lack,
)
from ic.ledare.layout.routing.lowering.rows import Object
from ic.ledare.layout.routing.lowering.spacings import Asked, SpacesAsked
from ic.ledare.layout.spacing import capacitor_spaces, layer_space, plate_obstacles
from ic.ledare.layout.statements import single_nets
from ic.ledare.layout.tech import Tech


def proven(
    constraints: Constraints, low: Expr, high: Expr, gap: int, *, metric: bool = True
) -> bool:
    # Most proofs already follow from the cheaper difference-only closure.
    need = high.offset - low.offset + gap
    distance = constraints.distance(high.variable, low.variable)
    if distance is not None and distance >= need:
        return True
    if not metric:
        return False
    distance = constraints.bound(high.variable, low.variable)
    return distance is not None and distance >= need


def separated(
    constraints: Constraints,
    a: Footprint,
    b: Footprint,
    space: int,
    at: tuple[Rect, Rect] | None = None,
) -> bool:
    """Whether ``constraints`` prove ``a`` and ``b`` ``space`` apart, on
    one side of the other. A proof holds at every point that meets them,
    so given their rectangles at one, ``at``, as the solve chose it, only
    the sides on which they are that far apart there are tried: a large
    picture's lowering asks millions of pairs, most of them apart on one
    side alone."""
    directions = ((b.x0, a.x1), (a.x0, b.x1), (b.y0, a.y1), (a.y0, b.y1))
    if at is not None:
        r, s = at
        apart = (s.x0 - r.x1, r.x0 - s.x1, s.y0 - r.y1, r.y0 - s.y1)
        directions = tuple(d for d, by in zip(directions, apart) if by >= space)
    # Try every cheap proof before solving for any bound. The previous eager
    # tuple evaluated all four MILPs even when separation was already proved.
    return any(
        proven(constraints, low, high, space, metric=False) for low, high in directions
    ) or any(proven(constraints, low, high, space) for low, high in directions)


class _Checked(NamedTuple):
    """A graph as `checked` checks it against its request."""

    graph: Graph
    names: list[str]
    nodes: dict[str, Node]
    terminals: dict[str, Shape]
    layers: dict[str, set[str]]
    alias: dict[str, str]
    landings: dict[str, Via]
    continued: dict[str, str]
    boundaries: dict[str, Boundary]
    reaching: dict[str, Junction]
    nets: dict[str, str]


def checked(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object],
    *,
    tech: Tech,
) -> _Checked:
    """``graph`` checked against ``request``, ``pins`` and ``objects``,
    with their layers and spaces of their own, a LayoutError where
    it doesn't hold together: the names of its nodes, segments and
    objects; each node by name; the pins' terminals; the metals that each
    node reaches; each point's alias, a via at a pin or a junction being
    at it; the landings on tracks; the graph with each segment that
    continues a rail as wide as the rail (`_continuing`), and those
    segments; its boundaries and reaching junctions, by name; and each
    node's net."""
    _check_objects(tech, objects)
    names = (
        [n.name for n in graph.nodes] + [s.name for s in graph.segments] + list(objects)
    )
    if len(names) != len(set(names)) or any(not n or n.startswith("$") for n in names):
        raise LayoutError(
            "graph objects need unique, nonempty names without a $ prefix"
        )
    nodes = {n.name: n for n in graph.nodes}
    terminals, layers, links, alias = _nodes_checked(tech, graph, pins, nodes)
    # The landings on tracks (Via.on), by name.
    landings = {n.name: n for n in graph.nodes if isinstance(n, Via) and n.on}
    _check_reaches(tech, graph, layers)
    graph, continued = _continuing(request, graph, nodes, terminals, tech=tech)
    _check_segments(tech, graph, nodes, layers, links)
    boundaries, reaching = _ends_checked(graph)
    nets = _nets(nodes, links, terminals)
    return _Checked(
        graph,
        names,
        nodes,
        terminals,
        layers,
        alias,
        landings,
        continued,
        boundaries,
        reaching,
        nets,
    )


def _check_objects(tech: Tech, objects: Mapping[str, Object]) -> None:
    """Refuse a space of its own of an object on a layer that the object
    doesn't stand for, or not in nonnegative nm (`checked`)."""
    for name, o in objects.items():
        on = o.layers
        for layer, nm in o.spaces.items():
            if (
                (layer not in tech.metals and (nm != 0 or not tech.has(layer)))
                or (on and layer not in on)
                or not isinstance(nm, int)
                or nm < 0
            ):
                raise LayoutError(
                    f"{name}: a space of its own is on a layer that it stands for, "
                    f"in nonnegative nm (positive only on metals), not {nm!r} on {layer}"
                )


def _nodes_checked(
    tech: Tech, graph: Graph, pins: Mapping[str, Shape], nodes: Mapping[str, Node]
) -> tuple[dict[str, Shape], dict[str, set[str]], dict[str, set[str]], dict[str, str]]:
    """The pins' terminals, the metals that each node reaches, each node's
    links to the nodes that it stands at or on, and each point's alias, a
    via at a pin or a junction being at it (`checked`); a LayoutError for a
    pin of no terminal, a via's layers out of order, a via at what is no
    pin or junction, and a landing on no track."""
    terminals: dict[str, Shape] = {}
    layers: dict[str, set[str]] = {}
    links: dict[str, set[str]] = {n: set() for n in nodes}
    # Coordinate co-location also identifies the intended physical joint.
    alias = {n: n for n in nodes}
    for n in graph.nodes:
        if isinstance(n, Pin):
            if n.source not in pins:
                raise LayoutError(f"{n.name}: unknown terminal {n.source}")
            terminals[n.name] = pins[n.source]
            layers[n.name] = {pins[n.source].layer}
        elif isinstance(n, (Junction, Boundary)):
            layers[n.name] = {n.layer}
        else:
            if (
                n.bottom not in tech.metals
                or n.top not in tech.metals
                or tech.metals.index(n.bottom) >= tech.metals.index(n.top)
            ):
                raise LayoutError(f"{n.name}: via needs ordered, distinct metal layers")
            layers[n.name] = set(
                tech.metals[tech.metals.index(n.bottom) : tech.metals.index(n.top) + 1]
            )
            if n.at is not None:
                if n.at not in nodes or not isinstance(nodes[n.at], (Pin, Junction)):
                    raise LayoutError(f"{n.name}: at must name a pin or junction")
                links[n.name].add(n.at)
                links[n.at].add(n.name)
                alias[n.name] = n.at
            if n.on is not None:
                if n.at is not None or any(
                    not isinstance(nodes.get(end), Via) for end in n.on
                ):
                    raise LayoutError(
                        f"{n.name}: a landing stands on a track between two of its "
                        "vias, at no pin or junction"
                    )
                links[n.name].add(n.on[0])
                links[n.on[0]].add(n.name)
    return terminals, layers, links, alias


def _check_reaches(tech: Tech, graph: Graph, layers: Mapping[str, set[str]]) -> None:
    """Refuse a via that doesn't reach the layer of what it stands at, a
    landing on a track of a layer that the track's ends don't reach, and a
    node off the metals (`checked`)."""
    for n in graph.nodes:
        if (
            isinstance(n, Via)
            and n.at is not None
            and not layers[n.at] <= layers[n.name]
        ):
            raise LayoutError(f"{n.name}: via does not reach the layer of {n.at}")
        if isinstance(n, Via) and n.on is not None:
            for end in n.on:
                if n.bottom not in layers[end]:
                    raise LayoutError(
                        f"{n.name}: lands on a track of {n.bottom}, which {end} "
                        "doesn't reach"
                    )
        if not layers[n.name] <= set(tech.metals):
            raise LayoutError(f"{n.name}: routing endpoints must be on metal")


def _check_segments(
    tech: Tech,
    graph: Graph,
    nodes: Mapping[str, Node],
    layers: Mapping[str, set[str]],
    links: Mapping[str, set[str]],
) -> None:
    """Refuse a segment of an unknown direction, under its layer's least
    width, or whose ends don't reach its layer; and link each segment's
    ends (`checked`)."""
    for s in graph.segments:
        if s.direction not in ("right", "left", "up", "down"):
            raise LayoutError(f"{s.name}: unknown direction {s.direction}")
        if s.width and s.layer in tech.metals and s.width < tech.width(s.layer):
            raise LayoutError(
                f"{s.name}: {s.width / 1000:g} um wide, under {s.layer}'s least "
                f"width, {tech.width(s.layer) / 1000:g} um"
            )
        for endpoint in (s.start, s.end):
            if endpoint not in nodes or s.layer not in layers[endpoint]:
                raise LayoutError(
                    f"{s.name}: {endpoint} is not an endpoint on {s.layer}; declare a Via for a layer change"
                )
        links[s.start].add(s.end)
        links[s.end].add(s.start)


def _ends_checked(graph: Graph) -> tuple[dict[str, Boundary], dict[str, Junction]]:
    """``graph``'s boundaries and its reaching junctions, the ends of
    segments at nothing, by name (`checked`); a LayoutError for a boundary
    that doesn't end one segment running out to its edge, and a reaching
    junction that ends more than one segment or has no counterpart."""
    boundaries = {n.name: n for n in graph.nodes if isinstance(n, Boundary)}
    for b in boundaries.values():
        incident = [s for s in graph.segments if b.name in (s.start, s.end)]
        if b.side not in _OUTWARD:
            raise LayoutError(f"{b.name}: unknown side {b.side}")
        if len(incident) != 1 or _towards(incident[0], b.name) != _OUTWARD[b.side]:
            raise LayoutError(
                f"{b.name}: a boundary ends one segment, which runs "
                f"{_OUTWARD[b.side]} to it, at the cell's {b.side} edge"
            )
    # The ends of segments at nothing, which only their counterparts hold.
    reaching = {
        n.name: n for n in graph.nodes if isinstance(n, Junction) and n.reaching
    }
    for r in reaching.values():
        incident = [s for s in graph.segments if r.name in (s.start, s.end)]
        if len(incident) != 1:
            raise LayoutError(f"{r.name}: a reaching junction ends one segment")
        if not any(r.name in pair for c in graph.correspondences for pair in c.pairs):
            raise LayoutError(
                f"{r.name}: a reaching junction needs a counterpart in a "
                "correspondence, which holds it"
            )
    return boundaries, reaching


def _nets(
    nodes: Mapping[str, Node],
    links: Mapping[str, set[str]],
    terminals: Mapping[str, Shape],
) -> dict[str, str]:
    """Each node's net, the one of the terminals that its component of the
    graph's links reaches (`checked`); a LayoutError for a component with
    none, or more than one."""
    nets: dict[str, str] = {}
    for name in sorted(nodes):
        if name in nets:
            continue
        pending, component = [name], set()
        while pending:
            current = pending.pop()
            if current not in component:
                component.add(current)
                pending.extend(links[current] - component)
        found = {terminals[n].net for n in component if n in terminals}
        if len(found) != 1 or not next(iter(found), ""):
            raise LayoutError(
                f"{sorted(component)}: graph component needs terminals on exactly one named net, got {sorted(found)}"
            )
        nets.update(dict.fromkeys(sorted(component), next(iter(found))))
    return nets


def lacks(
    request: Request,
    constraints: Constraints,
    coordinates: Mapping[str, int],
    footprints: Sequence[Footprint],
    base_shapes: tuple[Shape, ...],
    joints: Sequence[frozenset[str]],
    objects: Mapping[str, Object],
    places: Places,
    spaced: Asked,
    clustered: Clusters,
    at: Callable[[Footprint], Shape],
    one: Callable[[Footprint, Footprint], bool],
    *,
    tech: Tech,
) -> tuple[list[tuple[Lack, Lacking]], int]:
    """Every separation that the proof lacks, of two of ``footprints``, and
    of one of them and a shape drawn before the routing, each with its
    ``joints`` (`native_joints`), but those that it takes as one conductor
    (``one``), of one net as of two, or of one of them and a capacitor's
    plate's edge; of two that it takes as one, a gap between them that no
    fill closes (`_unfilled`); and how many pairs lack one, a fill's lack
    being one for each of its objects."""
    lacks: list[tuple[Lack, Lacking]] = []
    # How many pairs lack one: a fill's lack is one for each of its objects.
    pairs = 0
    metal = _Metal(footprints, base_shapes, at)
    for a, b in facing(tech, footprints):
        if one(a, b):
            found = _unfilled(tech, a, b, at, metal)
            pairs += bool(found)
            lacks += found
            continue
        found = _check_separation(
            tech,
            constraints,
            coordinates,
            a,
            b,
            spaced,
            at,
            clustered=clustered,
        )
        pairs += bool(found)
        lacks += found
    base: list[Footprint] = []
    plates: dict[int, int] = {}
    edges: set[int] = set()
    bottom = capacitor_spaces(tech, base_shapes)
    projected = (
        plate_obstacles(tech, base_shapes)
        if any(c.no_straddle for c in tech.rules.capacitors)
        else []
    )
    existing = (
        base_shapes + tuple(o.shape for o in projected) if projected else base_shapes
    )
    for i, shape in enumerate(existing):
        footprint = fixed(holder(objects, shape.rect, places), shape)
        if i >= len(base_shapes):
            edges.add(id(footprint))
        else:
            footprint = replace(footprint, joins=joints[i])
            if shape in bottom:
                plates[id(footprint)] = bottom[shape]
        base.append(footprint)
    for a, b in facing(tech, footprints, base):
        edge = id(b) in edges
        if edge and a.layer != b.layer:
            continue
        # A shape drawn before the routing of the footprint's own net is held
        # apart from it as another routed shape of its net is, the layer's
        # space, unless the proof takes the two as one conductor, where a
        # fill closes a notch that they leave (`_joined_gaps`), or the proof
        # lacks it.
        if not edge and a.net == b.net and one(a, b):
            found = _unfilled(tech, a, b, at, metal)
            pairs += bool(found)
            lacks += found
            continue
        # A MIM capacitor's bottom plate keeps its space from other nets.
        plate = plates.get(id(b), 0) if a.layer == b.layer and a.net != b.net else 0
        # A routed via's cut keeps the arrays' gap from the cuts drawn before
        # the routing that the rule holds it apart from (`Clusters.before`).
        found = _check_separation(
            tech,
            constraints,
            coordinates,
            a,
            b,
            spaced,
            at,
            plate,
            edge,
            clustered,
            drawn_before=True,
        )
        pairs += bool(found)
        lacks += found
    found = _cornered(tech, footprints, base[: len(base_shapes)], at)
    pairs += len({(lack.first, lack.second) for lack, _ in found})
    lacks += found
    return lacks, pairs


def _cornered(
    tech: Tech,
    footprints: Sequence[Footprint],
    base: Sequence[Footprint],
    at: Callable[[Footprint], Shape],
) -> list[tuple[Lack, Lacking]]:
    """What the proof lacks where a net's merged metal on a conductor, its
    routed shapes, the fills among them, and those drawn before the routing
    (``base``, each its holder's), meets itself corner to corner nearer
    than the layer's space outside it or its least width inside it, as the
    decks find it (`connectivity.cornered`), at a corner of a routed shape:
    a lack of the two shapes whose corners meet there, a fill's naming its
    objects, at the point that the solve chose. It reads the merged metal,
    not pairs of shapes, as a third shape can move a corner of the two
    without widening the junction between them; no fill closes such a
    meeting, which would stand beyond the shapes, where nothing of the
    solve's keeps room (decisions/authored_routing.md, "The lowering fills
    the gap between two shapes of one net ..."). Refused, net by net,
    where the layer's width or space passes the 32 bits in which the decks
    take a distance, or a rectangle grown by the larger of them the 32 bits
    in which they take a coordinate, where KLayout's checks would raise,
    give a wrong answer or not return (decisions/authored_routing.md, "The
    lowering's requests and its results ... are messages ...")."""
    by: dict[tuple[str, str], list[tuple[Footprint, Rect]]] = defaultdict(list)
    routed = {id(f) for f in footprints}
    for f in (*footprints, *base):
        if f.net and tech.is_conductor(f.layer):
            by[(f.layer, f.net)].append((f, at(f).rect))
    lacks: list[tuple[Lack, Lacking]] = []
    for (layer, net), shapes in sorted(by.items()):
        if not any(id(f) in routed for f, _ in shapes):
            continue
        space, least = tech.space(layer), tech.width(layer)
        # KLayout, which the decks run, takes a distance in 32 bits
        # unsigned and coordinates in 32 bits, as GDSII does: a layout past
        # them can't be written or checked, refused before its engine takes
        # them. Its checks reach past each box, a space check by its space,
        # a width check by up to its width and by a nm at least, where its
        # answers are wrong or never come once they pass 32 bits.
        for what, figure in (("width", least), ("space", space)):
            if not 0 <= figure < 2**32:
                raise LayoutError(
                    f"{layer} ({net}): its least {what}, {figure} nm, past the 32 bits "
                    "in which the decks take a distance"
                )
        reach = max(least, space, 1)
        for _, r in shapes:
            if not (
                -(2**31) <= min(r.x0, r.y0) - reach and max(r.x1, r.y1) + reach < 2**31
            ):
                raise LayoutError(
                    f"{layer} ({net}): {r}, with the rules' {reach} nm around it, past "
                    "the 32 bits in which the decks take a coordinate"
                )
        for meeting in cornered([r for _, r in shapes], least, space):
            ends = [
                sorted(
                    (f for f, r in shapes if _on_boundary(point, r)),
                    key=lambda f: id(f) not in routed,
                )
                for point in (meeting.first, meeting.second)
            ]
            if not all(ends) or not any(id(f) in routed for e in ends for f in e):
                continue
            a, b = ends[0][0], ends[1][0]
            if a is b:
                # The metal touches itself at a corner of one shape: the
                # other shape there.
                others = [f for f in ends[1] if f is not a]
                if not others:
                    continue
                b = others[0]
            corner = Corner(
                a.owner,
                b.owner,
                layer,
                net,
                rounded_root(_squared(meeting.first, meeting.second)),
                meeting.kind,
                least if meeting.kind == "width" else space,
            )
            lacks += _lacked(a, b, corner)
    return lacks


def _squared(a: tuple[int, int], b: tuple[int, int]) -> int:
    """The square of the distance between points ``a`` and ``b``, exact: the
    corners that a meeting of a net's metal with itself stands between
    (`connectivity.Cornered`), whose distance it gives as a float."""
    return (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2


def _on_boundary(point: tuple[int, int], r: Rect) -> bool:
    """Whether ``point`` is on ``r``'s edge."""
    x, y = point
    inside = r.x0 <= x <= r.x1 and r.y0 <= y <= r.y1
    return inside and (x in (r.x0, r.x1) or y in (r.y0, r.y1))


class _Metal:
    """Each net's metal on each layer as the solve placed it, the routing's
    footprints, fills among them, and the shapes drawn before the routing,
    which `_unfilled` reads only where two shapes of one conductor face
    each other across a gap, and so gathers once, at the first."""

    def __init__(
        self,
        footprints: Sequence[Footprint],
        base_shapes: Sequence[Shape],
        at: Callable[[Footprint], Shape],
    ) -> None:
        self._footprints = footprints
        self._base_shapes = base_shapes
        self._at = at
        self._by: dict[tuple[str, str], list[Rect]] | None = None

    def near(self, layer: str, net: str, strip: Rect) -> list[Rect]:
        """The net's metal on ``layer`` that overlaps ``strip``."""
        if self._by is None:
            self._by = {}
            for shape in (
                *(self._at(f) for f in self._footprints),
                *self._base_shapes,
            ):
                self._by.setdefault((shape.layer, shape.net), []).append(shape.rect)
        return [r for r in self._by.get((layer, net), ()) if r.overlaps(strip)]


def _unfilled(
    tech: Tech,
    a: Footprint,
    b: Footprint,
    at: Callable[[Footprint], Shape],
    metal: _Metal,
) -> list[tuple[Lack, Lacking]]:
    """Nothing, if ``a`` and ``b``, which the proof takes as one conductor,
    leave no gap between them that the fills don't close; else what it
    lacks, with what it says of them (`failures.Unfilled`): where the solve
    put them, on a conductor, they
    face each other along x or y across a gap under the layer's space, or
    the wide metal's, which the net's metal, routed, the fills among it, or
    drawn before the routing (``metal``), doesn't cover. No fill closes a
    gap whose common extent across is under the layer's least width, where
    a fill would be a width violation, nor one beside a fill, which isn't
    filled against other shapes in turn (`realization._joined_gaps`), so
    that the proof refuses the drawing that would leave either open, where
    `Layout.finish` or DRC would find it (decisions/authored_routing.md,
    "The separation proof holds whatever the solve prefers, ...")."""
    layer = a.layer
    if layer != b.layer or a.net != b.net or not tech.is_conductor(layer):
        return []
    r, s = at(a).rect, at(b).rect

    def what(f: Footprint, rect: Rect) -> str:
        # Whose width the rules can't take, refused past 64 bits before
        # they take it.
        return f"the proof of {a.owner} and {b.owner}: {f.owner}'s {f.layer} {rect}"

    space = max(
        tech.space(layer),
        wide_space(tech, layer, min(r.width, r.height), what(a, r)),
        wide_space(tech, layer, min(s.width, s.height), what(b, s)),
    )
    found = facing_gap(r, s, space)
    if found is None or covered(found.strip, metal.near(layer, a.net, found.strip)):
        return []
    least = tech.width(layer)
    unfilled = Unfilled(
        a.owner,
        a.net,
        b.owner,
        b.net,
        layer,
        found.gap,
        space,
        bool(a.of or b.of),
        found.across if found.across < least else None,
        least,
    )
    return _lacked(a, b, unfilled)


def _lacked(a: Footprint, b: Footprint, lacking: Lacking) -> list[tuple[Lack, Lacking]]:
    """What the proof lacks of ``a`` and ``b``, with ``lacking``, what it
    says of them (`failures.Lacking`): a fill's
    lack is its objects', whose shapes it joins (``Footprint.of``), as it
    stands within what they span, so that orders that keep the other shape
    from them give it room."""
    return [
        (
            Lack(
                first,
                a.layer,
                second,
                b.layer,
                a.owner if a.of else "",
                b.owner if b.of else "",
            ),
            lacking,
        )
        for first in a.of or (a.owner,)
        for second in b.of or (b.owner,)
    ]


def native_joints(
    tech: Tech,
    graph: Graph,
    terminals: Mapping[str, Shape],
    footprints: Sequence[Footprint],
    base_shapes: Sequence[Shape],
) -> list[frozenset[str]]:
    """The joints of each of ``base_shapes``, the shapes drawn before the
    routing, by which the proof takes a routed footprint that shares one as
    one conductor with it (`one_conductor`), as it takes two routed
    footprints that share one (decisions/authored_routing.md, "The lowering
    fills the gap between two shapes of one net ..."). They are, of a shape
    of a net on a conductor, connections that the graph states on the
    shape's layer, but for the last, an access's landing:

    - the pins of the routing (``terminals``) whose terminals, on its layer
      and of its net, lie on its native piece: the shapes drawn before the
      routing of its net on its layer that touch it, joined in turn, as
      `Layout.finish`'s connectivity reads them;
    - one hop: the joints of each of ``footprints`` on its layer that
      stands at one of those pins, the pin among its joints or an access's
      landing from it;
    - and the landing of every access from a pin of its net on its layer:
      the access's pad and escape are joined to every piece of their net on
      the landing's layer, not only to the piece that holds the pin, so a
      fill there may join on that layer pieces that the graph joins only
      through another layer. It is one net, never a short, and it is what
      the fill between an access's pad and other native metal of its net
      joins (`_native_notches`).

    Refuses an access from a pin of the routing whose landing names no
    node, as the accesses' bounds do, which come after.

    ``footprints`` are the routing's own, before any fill: a fill joins
    what both its shapes join, so that one beside the piece would carry
    the joints of what it stands beside to the piece, a second hop. The
    proof, the fills and the candidates before the solve read the same
    joints, which the lowering finds once (`graph_footprints.assembled`).

    A shape on a cut layer has none, as no pin is on one: a routed cut
    keeps the cut layer's space from every cut drawn before the routing, of
    its net as of another."""
    alias = {
        n.name: n.at if isinstance(n, Via) and n.at is not None else n.name
        for n in graph.nodes
    }
    # Each access's landing, by its joint, with the pins of the accesses
    # that land there; and the landings by the pins' layer and net.
    landing_pins: dict[str, set[str]] = {}
    landings: dict[tuple[str, str], set[str]] = {}
    for access in graph.accesses:
        terminal = terminals.get(access.pin)
        if terminal is None:
            continue
        if access.landing not in alias:
            # As the accesses' bounds refuse it (graph_rows' `_access_lane`),
            # which come after: a landing that names no node of the graph.
            raise LayoutError(
                f"{access.name}: access needs a native pin, via and vertical side"
            )
        landing_pins.setdefault(alias[access.landing], set()).add(access.pin)
        landings.setdefault((terminal.layer, terminal.net), set()).add(
            alias[access.landing]
        )
    root = _pieces(base_shapes)
    # The pins on each piece, by its root, of a conductor alone.
    by: dict[tuple[str, str], list[int]] = {}
    for i, s in enumerate(base_shapes):
        if s.net and tech.is_conductor(s.layer):
            by.setdefault((s.layer, s.net), []).append(i)
    piece_pins: dict[int, set[str]] = {}
    pin_pieces: dict[str, set[int]] = {}
    for pin, t in terminals.items():
        for i in by.get((t.layer, t.net), ()):
            if base_shapes[i].rect.overlaps(t.rect):
                piece_pins.setdefault(root[i], set()).add(alias[pin])
                pin_pieces.setdefault(alias[pin], set()).add(root[i])
    joints: dict[int, set[str]] = {r: set(found) for r, found in piece_pins.items()}
    # One hop: what stands at a pin of a piece on its layer, or at the
    # landing of an access from it, joins the piece.
    for f in footprints:
        at_pins = {
            j for j in f.joins if j in pin_pieces and terminals[j].layer == f.layer
        } | {
            pin
            for j in f.joins
            for pin in landing_pins.get(j, ())
            if terminals[pin].layer == f.layer
        }
        for pin in at_pins:
            for r in pin_pieces.get(alias[pin], ()):
                if base_shapes[r].net == f.net:
                    joints[r] |= f.joins
    return [
        frozenset((*joints.get(root[i], ()), *landings.get((s.layer, s.net), ())))
        if s.net and tech.is_conductor(s.layer)
        else frozenset()
        for i, s in enumerate(base_shapes)
    ]


def _pieces(shapes: Sequence[Shape]) -> list[int]:
    """Each of ``shapes``' piece, by the index of its first shape: the
    shapes of its net on its layer that touch it, joined in turn
    (`Rect.touches`, as `Layout.finish`'s connectivity joins them)."""
    keys = [(s.layer, s.net) if s.net else None for s in shapes]
    return regions_by([s.rect for s in shapes], keys)


def held(
    request: Request,
    graph: Graph,
    terminals: Mapping[str, Shape],
    sources: Mapping[str, str],
    footprints: Sequence[Footprint],
    continued: Mapping[str, str],
) -> dict[str, tuple[str, str]]:
    """The vias whose pad on a tap row's rail's layer is the rail's metal,
    wherever the via stands along it, each with the rail's source and that
    layer: a via at a pin of the rail, whose window holds what is at the pin
    on the rail's layer within the rail; and a via that a wire continuing
    the rail ends at, whose pad that wire covers, centred on its end, within
    its width across and the half width that it reaches past its end
    along. So is a via at a pin of a resistor row's terminal, whose window
    is the terminal's metal, which holds the pad, as a rail does.
    ``sources`` are the graph's pins' sources."""
    found, covered = holding(request, graph, terminals, sources, continued)
    for end, (source, layer, half) in covered.items():
        pads = [f for f in footprints if f.owner == end and f.layer == layer]
        if pads and all(
            max(-f.x0.offset, f.x1.offset, -f.y0.offset, f.y1.offset) <= half
            for f in pads
        ):
            found.setdefault(end, (source, layer))
    return found


def holding(
    request: Request,
    graph: Graph,
    terminals: Mapping[str, Shape],
    sources: Mapping[str, str],
    continued: Mapping[str, str],
) -> tuple[dict[str, tuple[str, str]], dict[str, tuple[str, str, int]]]:
    """What `held` reads: the vias at a pin of a rail or of a resistor
    row's terminal, whatever their pads, with the rail's or terminal's
    source and layer; and the vias that a wire continuing a rail ends at,
    with the rail's source, its layer and the half width within which the
    wire covers a pad centred on its end."""
    native = request.placed.native_rows
    rails = (
        {r.rail.name: r.rail.shape.layer for r in native.rows if r.rail}
        if native
        else {}
    )
    holding = dict(rails)
    if native is not None:
        holding |= {
            c.name: c.shape.layer
            for r in native.rows
            for c in r.contacts
            if c.kind == "terminal"
        }
    vias = {n.name for n in graph.nodes if isinstance(n, Via)}
    found: dict[str, tuple[str, str]] = {}
    for n in graph.nodes:
        if isinstance(n, Via) and n.at is not None and sources.get(n.at) in holding:
            found[n.name] = (sources[n.at], terminals[n.at].layer)
    covered: dict[str, tuple[str, str, int]] = {}
    for s in graph.segments:
        if s.name not in continued or s.layer != rails.get(continued[s.name]):
            continue
        for end in (s.start, s.end):
            if end in vias and end not in covered:
                covered[end] = (continued[s.name], s.layer, s.width // 2)
    return found, covered


def _continuing(
    request: Request,
    graph: Graph,
    nodes: Mapping[str, Node],
    terminals: Mapping[str, Shape],
    *,
    tech: Tech,
) -> tuple[Graph, dict[str, str]]:
    """``graph`` with each segment that continues a tap row's rail
    (``Segment.continues``) as wide as the rail is tall, and those segments,
    each with the rail's source. Its sides are the rail's, so that whatever
    else touches the rail joins it through the rail's metal, with no gap
    between them that the metal doesn't fill. Nothing but the mark makes a
    segment continue a rail, and nothing but a rail, along it, left or
    right, may be continued, on its own layer: from a pin of the rail, or
    on from the end of a segment that continues it, the same way, beyond a
    via or a junction there (a landing on the rail's continuation). A rail
    taller than 2^63 - 1 nm is refused, as no wire's width, nor any message,
    holds a length past 64 bits."""
    native = request.placed.native_rows
    rails = {r.rail.name for r in native.rows if r.rail} if native else set()
    found: dict[str, str] = {}
    widths: dict[str, int] = {}
    # Where each continuing segment ends: the rail it continues, which way,
    # how tall the rail is and its layer, for a segment that goes on from
    # there.
    ends: dict[str, tuple[str, str, int, str]] = {}
    marked = [s for s in graph.segments if s.continues]
    for s in marked:
        node = nodes.get(s.start)
        if not isinstance(node, Pin) or s.start not in terminals:
            continue
        if node.source not in rails:
            raise LayoutError(
                f"{s.name}: continues {node.source}, which is no tap row's rail: "
                "only a rail is continued, on to the cell's edge"
            )
        if not s.horizontal:
            raise LayoutError(
                f"{s.name}: continues {node.source} {s.direction}, across it: a "
                "rail is continued along it, left or right"
            )
        rail = terminals[s.start]
        if s.layer != rail.layer:
            raise LayoutError(
                f"{s.name}: continues {node.source}, a rail on {rail.layer}, on "
                f"{s.layer}: a rail is continued on its own layer"
            )
        found[s.name] = node.source
        widths[s.name] = rail.rect.height
        ends[s.end] = (node.source, s.direction, rail.rect.height, rail.layer)
    pending = [s for s in marked if s.name not in found]
    while pending:
        following = [s for s in pending if s.start in ends]
        if not following:
            s = pending[0]
            raise LayoutError(
                f"{s.name}: continues a rail, but its start, {s.start}, is no "
                "terminal's pin, nor the end of a segment that continues one"
            )
        for s in following:
            source, direction, across, layer = ends[s.start]
            if s.direction != direction:
                raise LayoutError(
                    f"{s.name}: continues {source} {s.direction}, from the end of "
                    f"a segment that continues it {direction}: a rail is continued "
                    "along it, one way"
                )
            if s.layer != layer:
                raise LayoutError(
                    f"{s.name}: continues {source}, a rail on {layer}, on "
                    f"{s.layer}: a rail is continued on its own layer"
                )
            found[s.name] = source
            widths[s.name] = across
            ends[s.end] = (source, direction, across, layer)
        pending = [s for s in pending if s.name not in found]
    starts = [s.start for s in marked]
    twice = sorted({n for n in starts if starts.count(n) > 1})
    if twice:
        raise LayoutError(
            f"{twice[0]}: starts two segments that continue a rail; a rail is "
            "continued one way from each point"
        )
    segments = []
    for s in graph.segments:
        if s.name not in found:
            segments.append(s)
            continue
        source, across = found[s.name], widths[s.name]
        if s.width and s.width != across:
            raise LayoutError(
                f"{s.name}: continues {source}, which is {across / 1000:g} um "
                f"across it, but is {s.width / 1000:g} um wide"
            )
        if wide(tech, replace(s, width=across)) != across:
            raise LayoutError(
                f"{s.name}: continues {source}, which is {across / 1000:g} um "
                "across it, an odd number of grid steps, which a wire centred on "
                "its points can't be"
            )
        if across > 2**63 - 1:
            raise LayoutError(
                f"{s.name}: continues {source}, which is {across / 1000:g} um "
                "across it, past the 64 bits of a wire's width"
            )
        segments.append(replace(s, width=across))
    return replace(graph, segments=tuple(segments)), found


# The way a segment runs into a boundary on each side.
_OUTWARD: dict[Side, str] = {
    "top": "up",
    "bottom": "down",
    "left": "left",
    "right": "right",
}
_OPPOSITE = {"up": "down", "down": "up", "left": "right", "right": "left"}


def _towards(segment: Segment, node: str) -> str:
    """The direction in which ``segment`` runs to its end ``node``."""
    if node == segment.end:
        return segment.direction
    return _OPPOSITE[segment.direction]


def one_conductor(
    a: Footprint,
    b: Footprint,
    *,
    continued: Mapping[str, str],
    sources: Mapping[str, str],
    held: Mapping[str, tuple[str, str]],
) -> bool:
    """Whether the separation proof takes ``a`` and ``b`` as one conductor,
    and so doesn't hold them apart, where a fill between them may close a
    notch that they leave (`_joined_gaps`): shapes of one object, or that
    meet at a point of the graph (their joins), a shape drawn before the
    routing joining what its joints are (`native_joints`); and of one net,
    what touches a native terminal and a wire that continues it, which it
    joins through the terminal, and a via's pad that a rail holds within it
    and what else of its net touches the rail on that layer. ``sources``
    are the graph's pins' sources, ``held`` the vias whose pads a rail holds
    (`held`)."""
    if a.owner == b.owner or a.joins & b.joins:
        return True
    if a.net != b.net:
        return False
    # What touches a native terminal is joined, through it, to a wire that
    # continues it.
    if any(
        continued.get(f.owner) in {sources[j] for j in g.joins if j in sources}
        for f, g in ((a, b), (b, a))
    ):
        return True
    # A via's pad that a rail holds within it adds no metal to the rail, so
    # it needs no space from what else of its net touches the rail on that
    # layer: a strap's foot, another landing's pad, a wire.
    return a.layer == b.layer and any(
        held.get(f.owner) == (rail, f.layer)
        for f, g in ((a, b), (b, a))
        for rail in {sources[j] for j in g.joins if j in sources}
    )


def facing(
    tech: Tech, first: Sequence[Footprint], second: Sequence[Footprint] | None = None
) -> Iterator[tuple[Footprint, Footprint]]:
    """The pairs of shapes that ``_check_separation`` keeps apart, in the
    order that it is asked them in: of ``first`` alone, each with those
    after it (as ``itertools.combinations`` pairs them); or, given
    ``second``, each of ``first`` with each of ``second``. Only those on
    one layer, or on two that the rules keep a space between, which the
    other pairs don't need: a large picture's lowering has millions of
    them."""
    others = first if second is None else second
    layers = {f.layer for f in (*first, *others)}
    facing = {
        layer: [
            i
            for i, f in enumerate(others)
            if f.layer == layer or layer_space(tech, layer, f.layer)
        ]
        for layer in layers
    }
    for i, a in enumerate(first):
        found = facing[a.layer]
        start = bisect_right(found, i) if second is None else 0
        for j in found[start:]:
            yield a, others[j]


def _check_separation(
    tech: Tech,
    constraints: Constraints,
    coordinates: Mapping[str, int],
    a: Footprint,
    b: Footprint,
    spaced: SpacesAsked | None = None,
    shapes: Callable[[Footprint], Shape] | None = None,
    plate: int = 0,
    edge: bool = False,
    clustered: Clusters | None = None,
    *,
    drawn_before: bool = False,
) -> list[tuple[Lack, Lacking]]:
    """Nothing, if the proof keeps ``a`` and ``b`` apart, by the rules or,
    for two nets that a spacing keeps apart on their layer, by its
    distance, or, for two vias' cuts that the PDK's deck would read in one
    array with a space under the array's, by the gap that ``clustered``
    gives them (``_cluster_gaps``), or a via's cut and a cut ``b`` drawn
    before the routing (``drawn_before``) the gap that it gives them
    (`Clusters.before_gap`), or,
    where ``b`` is a MIM capacitor's bottom plate, by the
    ``plate`` space that it keeps from ``a`` on another net; or enclosure
    of its top plate where ``edge``, a projection with no spacing margin;
    else what it lacks, with what it says of them (`failures.Unseparated`).
    The proof is sought
    only on the sides on which the two are that far apart at the chosen
    ``coordinates`` (``separated``), where ``shapes`` draws each, given
    for many pairs to draw each footprint once."""
    gap = layer_space(tech, a.layer, b.layer)
    if a.layer != b.layer and not gap:
        return []
    sa, sb = (
        (shapes(a), shapes(b))
        if shapes
        else (a.shape(coordinates), b.shape(coordinates))
    )
    r, s = sa.rect, sb.rect
    if (
        edge
        and r.contains(s)
        and all(
            proven(constraints, low, high, 0)
            for low, high in ((b.x0, a.x0), (a.x1, b.x1), (b.y0, a.y0), (a.y1, b.y1))
        )
    ):
        return []
    if edge:
        gap = 0
    elif a.layer == b.layer and tech.is_conductor(a.layer):
        # The rules take a width in 64 bits: refused past them, before they
        # take it.
        def what(f: Footprint, rect: Rect) -> str:
            return f"the proof of {a.owner} and {b.owner}: {f.owner}'s {f.layer} {rect}"

        gap = max(
            gap,
            wide_space(tech, a.layer, min(r.width, r.height), what(a, r)),
            wide_space(tech, b.layer, min(s.width, s.height), what(b, s)),
        )
    # What the gap that the proof needs is of, which its lack says.
    by: Literal["", "top_plate", "bottom_plate", "spacing", "array"] = ""
    shown, statement = 0, ""
    if edge:
        by = "top_plate"
    if plate > gap:
        gap = plate
        by, shown = "bottom_plate", plate
    least = None if edge else spacings.least(spaced or {}, a, b)
    if least is not None and least.distance > gap:
        gap = least.distance
        by, shown, statement = "spacing", least.distance, least.by
    if edge or clustered is None:
        array = 0
    elif drawn_before:
        array = clustered.before_gap(a, b)
    else:
        array = clustered.gap(a, b)
    if array > gap:
        gap = array
        by, shown, statement = "array", array, ""
    if separated(constraints, a, b, gap, (r, s)):
        return []
    unseparated = Unseparated(
        a.owner,
        a.layer,
        a.net,
        b.owner,
        b.layer,
        b.net,
        by,
        shown,
        statement,
        a.net == b.net and not edge,
    )
    return _lacked(a, b, unseparated)


def check_single_cuts(
    request: Request,
    drawn: Drawn,
    nodes: Mapping[str, Node],
    targets: Mapping[str, frozenset[str]],
    stated: Collection[str],
    *,
    tech: Tech,
) -> None:
    """A Fault, the lowering's own, where the connections by one cut that
    ``drawn`` makes aren't those that its solve counted, but at the vias
    that a statement of single cuts names (``stated``) or on its nets
    (decisions/authored_routing.md, "The lowering's objective is
    lexicographic: ..."): one of a via's that is none of ``targets``, whose
    cuts the solve chose, and so went unchosen; one at a via whose room the
    solve chose two cuts for; or none at a cut of a via's of ``targets``
    whose room it chose one cut for, which it counted. ``request`` is the
    one that ``drawn`` drew on, whose shapes stand where it drew."""
    found = _targets(
        tech,
        request.placed.shapes,
        drawn.shapes,
        nodes,
        single_nets(request.stated),
    )
    chosen = dict(drawn.cuts_chosen)
    wrong = sorted(
        f"{v} ({', '.join(sorted(found[v]))}), which the single-cut pass didn't give"
        for v in found
        if v not in targets and v not in stated
    )
    for v, cuts in sorted(targets.items()):
        counted = cuts if chosen.get(v, "one") == "one" else frozenset()
        drew = frozenset(found.get(v, ()))
        if drew - counted:
            wrong.append(
                f"{v}: the solve counted {', '.join(sorted(counted)) or 'none'} by one "
                f"cut, the drawing makes {', '.join(sorted(drew)) or 'none'}"
            )
    if wrong:
        raise Fault(
            f"{request.circuit.name}: the connections by one cut that the "
            f"lowering drew aren't those that its solve counted, a fault of the "
            f"lowering: {'; '.join(wrong)}"
        )


def _targets(
    tech: Tech,
    base: Sequence[Shape],
    routed: Sequence[tuple[str, Shape]],
    nodes: Mapping[str, Node],
    single: Collection[str],
) -> dict[str, set[str]]:
    """The vias whose cut, of a cut layer, a connection has alone in a
    lowering's drawing (``routed``, each shape with its owner), with what
    was drawn before it (``base``), by name, each with those cut layers: but
    on the nets of ``single``. A connection is read as the redundant cuts'
    check reads one (`cut_connections.connections`)."""
    shapes = [*base, *(shape for _, shape in routed)]
    by_layer: dict[str, list[Shape]] = {}
    for shape in shapes:
        by_layer.setdefault(shape.layer, []).append(shape)
    owners = {
        (shape.layer, shape.rect): owner
        for owner, shape in routed
        if isinstance(nodes.get(owner), Via)
    }
    found: dict[str, set[str]] = {}
    for cut in tech.rules.cuts:
        cuts = [s for s in by_layer.get(cut.name, ()) if (s.layer, s.rect) in owners]
        if not cuts:
            continue
        drawn = by_layer.get(cut.name, [])
        lows = {
            layer: [(s.rect, s.net) for s in by_layer.get(layer, ())]
            for layer in cut.below
        }
        highs = [(s.rect, s.net) for s in by_layer.get(cut.above, ())]
        for _, members in cut_connections.connections(
            [s.rect for s in drawn], lows, highs
        ):
            if len(members) != 1:
                continue
            shape = drawn[members[0]]
            via = owners.get((shape.layer, shape.rect))
            if via is None or shape.net in single:
                continue
            found.setdefault(via, set()).add(cut.name)
    return found
