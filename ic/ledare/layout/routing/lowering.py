"""Realize explicit routing on placed native terminals and obstacles.

No topology, layer or obstacle-side search is performed here.
"""

from __future__ import annotations

from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, replace
from itertools import combinations

from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.constraints import Constraints
from ic.ledare.layout.routing.graph import (
    AccessBound,
    Boundary,
    Graph,
    Junction,
    Pin,
    Segment,
    Side,
    Via,
)
from ic.ledare.layout.routing.metric import ConstraintError, UnspecifiedGeometry
from ic.ledare.layout.routing.transforms import transformed_side
from ic.ledare.layout.spacing import layer_space


@dataclass(frozen=True)
class Expr:
    variable: str
    offset: int = 0

    def value(self, coordinates: Mapping[str, int]) -> int:
        return coordinates[self.variable] + self.offset


@dataclass(frozen=True)
class Footprint:
    owner: str
    layer: str
    net: str
    x0: Expr
    y0: Expr
    x1: Expr
    y1: Expr
    joins: frozenset[str] = frozenset()

    def shape(self, coordinates: Mapping[str, int]) -> Shape:
        return Shape(
            self.layer,
            Rect(
                self.x0.value(coordinates),
                self.y0.value(coordinates),
                self.x1.value(coordinates),
                self.y1.value(coordinates),
            ),
            self.net,
        )


def _at(owner: str, point: str, shape: Shape, joins: frozenset[str]) -> Footprint:
    r = shape.rect
    return Footprint(
        owner,
        shape.layer,
        shape.net,
        Expr(point + ".x", r.x0),
        Expr(point + ".y", r.y0),
        Expr(point + ".x", r.x1),
        Expr(point + ".y", r.y1),
        joins,
    )


def _fixed(owner: str, shape: Shape) -> Footprint:
    r = shape.rect
    return Footprint(
        owner,
        shape.layer,
        shape.net,
        Expr("$zero", r.x0),
        Expr("$zero", r.y0),
        Expr("$zero", r.x1),
        Expr("$zero", r.y1),
    )


def _proven(
    constraints: Constraints, low: Expr, high: Expr, gap: int, *, metric: bool = True
) -> bool:
    # Most proofs already follow from the cheaper difference-only closure.
    distance = constraints.from_variable(high.variable).get(low.variable)
    if distance is not None and distance >= high.offset - low.offset + gap:
        return True
    if not metric:
        return False
    distance = constraints.bound(high.variable, low.variable)
    return distance is not None and distance >= high.offset - low.offset + gap


def _separated(
    constraints: Constraints, a: Footprint, b: Footprint, space: int
) -> bool:
    directions = ((b.x0, a.x1), (a.x0, b.x1), (b.y0, a.y1), (a.y0, b.y1))
    # Try every cheap proof before solving for any bound. The previous eager
    # tuple evaluated all four MILPs even when separation was already proved.
    return any(
        _proven(constraints, low, high, space, metric=False) for low, high in directions
    ) or any(_proven(constraints, low, high, space) for low, high in directions)


@dataclass(frozen=True)
class DrawnGraph:
    points: tuple[tuple[str, int, int], ...]
    shapes: tuple[tuple[str, Shape], ...]
    constraints: int
    runs: tuple[tuple[str, tuple[str, ...]], ...] = ()
    access_bounds: tuple[AccessBound, ...] = ()


def straight_runs(
    segments: Sequence[Segment], alias: Mapping[str, str]
) -> tuple[tuple[Segment, ...], ...]:
    """Partition explicit, monotone, same-layer chains; never infer connectivity.

    A perpendicular branch or via may use an interior point. Ambiguous forks
    along the same direction stop a run. Endpoint spelling does not determine
    physical direction: normalize left/down segments before finding chains.
    Names and intermediate coordinates remain in the authored graph.
    """
    segments = tuple(
        replace(
            s, start=s.end, end=s.start, direction="right" if s.horizontal else "up"
        )
        if s.direction in ("left", "down")
        else s
        for s in segments
    )
    successors = {
        s.name: [
            t
            for t in segments
            if s is not t
            and s.layer == t.layer
            and s.direction == t.direction
            and alias[s.end] == alias[t.start]
        ]
        for s in segments
    }
    predecessors = {s.name: [] for s in segments}
    for s in segments:
        for t in successors[s.name]:
            predecessors[t.name].append(s)
    following = {
        s.name: successors[s.name][0]
        for s in segments
        if len(successors[s.name]) == 1
        and len(predecessors[successors[s.name][0].name]) == 1
    }
    continued = {s.name for s in following.values()}
    runs: list[tuple[Segment, ...]] = []
    visited: set[str] = set()
    for first in sorted(segments, key=lambda s: s.name):
        if first.name in continued:
            continue
        chain = [first]
        while chain[-1].name in following:
            chain.append(following[chain[-1].name])
        visited.update(s.name for s in chain)
        runs.append(tuple(chain))
    if len(visited) != len(segments):
        raise ConstraintError("contradictory geometry: directed straight-run cycle")
    return tuple(runs)


def lower(
    layout: Layout,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None = None,
) -> DrawnGraph:
    """Compile a selected segment graph against already placed native geometry.

    No shapes are added until structure, window, order and modeled separation
    checks pass. Modeled separation is conservative; final DRC and LVS are still required.
    """
    tech = layout.tech
    objects = objects or {}
    names = (
        [n.name for n in graph.nodes] + [s.name for s in graph.segments] + list(objects)
    )
    if len(names) != len(set(names)) or any(not n or n.startswith("$") for n in names):
        raise LayoutError(
            "graph objects need unique, nonempty names without a $ prefix"
        )
    nodes = {n.name: n for n in graph.nodes}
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
    for n in graph.nodes:
        if (
            isinstance(n, Via)
            and n.at is not None
            and not layers[n.at] <= layers[n.name]
        ):
            raise LayoutError(f"{n.name}: via does not reach the layer of {n.at}")
        if not layers[n.name] <= set(tech.metals):
            raise LayoutError(f"{n.name}: routing endpoints must be on metal")
    for s in graph.segments:
        if s.direction not in ("right", "left", "up", "down"):
            raise LayoutError(f"{s.name}: unknown direction {s.direction}")
        for endpoint in (s.start, s.end):
            if endpoint not in nodes or s.layer not in layers[endpoint]:
                raise LayoutError(
                    f"{s.name}: {endpoint} is not an endpoint on {s.layer}; declare a Via for a layer change"
                )
        links[s.start].add(s.end)
        links[s.end].add(s.start)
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
        nets.update(dict.fromkeys(component, next(iter(found))))
    runs = straight_runs(graph.segments, alias)
    native_area: set[tuple[str, str]] = set()
    base_shapes = tuple(layout._drawn_shapes())
    for n in graph.nodes:
        if isinstance(n, Pin) and n.native_area:
            terminal = terminals[n.name]
            qualified = any(
                s.net == terminal.net
                and s.layer == terminal.layer
                and s.rect.contains(terminal.rect)
                and s.rect.area >= tech.area(s.layer)
                for s in base_shapes
            )
            if not qualified and n.native_area is True:
                raise LayoutError(
                    f"{n.name}: native area needs a containing same-net metal rectangle meeting minimum area"
                )
            if qualified:
                native_area.add((n.name, terminal.layer))
    constraints = Constraints(tech.grid)
    footprints: list[Footprint] = []
    caps: dict[str, list[Shape]] = {n: [] for n in nodes}
    # A small native gate pad cannot credit the access's area. Size its landing
    # instead of requiring an independently area-sized escape as well. This is
    # local physical realization; the selected side and layers stay unchanged.
    sized_landings = {
        access.landing: terminals[access.pin].layer
        for access in graph.accesses
        if access.pin in terminals
        and isinstance(pin := nodes[access.pin], Pin)
        and pin.native_area == "auto"
        and (access.pin, terminals[access.pin].layer) not in native_area
    }
    for n in graph.nodes:
        if isinstance(n, Via):
            # Incident runs meet area directly or through checked native metal.
            # Pads need enclosure, not another independent area rectangle.
            landed = set(layers[n.at]) if n.at in terminals else set()
            landed.update(
                s.layer
                for s in graph.segments
                if alias[n.name] in (alias[s.start], alias[s.end])
            )
            sized = sized_landings.get(n.name)
            if sized is not None:
                landed.discard(sized)
            pads = primitives.via(
                tech, n.bottom, n.top, 0, 0, nets[n.name], landed=landed
            )
            if sized is not None and any(
                s.layer == sized and s.rect.area >= tech.area(sized) for s in pads
            ):
                native_area.add((alias[n.name], sized))
            footprints.extend(
                _at(n.name, n.name, s, frozenset((alias[n.name],))) for s in pads
            )
            caps[n.name].extend(pads)
            if n.at is not None:
                for axis in ("x", "y"):
                    constraints.equal(
                        n.name + "." + axis, n.at + "." + axis, f"{n.name} at {n.at}"
                    )
                caps[n.at].extend(s for s in pads if s.layer in layers[n.at])
    for s in graph.segments:
        wide = -(-tech.width(s.layer) // (2 * tech.grid)) * 2 * tech.grid
        half = wide // 2
        along, across = ("x", "y") if s.horizontal else ("y", "x")
        constraints.equal(
            s.start + "." + across,
            s.end + "." + across,
            f"{s.name}: {s.direction} alignment",
        )
        before, after = (
            (s.start, s.end) if s.direction in ("right", "up") else (s.end, s.start)
        )
        constraints.add(
            before + "." + along,
            after + "." + along,
            tech.grid,
            f"{s.name}: positive {s.direction} length",
        )
        # A wire to a boundary is as long as the edge makes it: its length
        # would trade with its other end's wires (a via's escape against
        # the pin), so the edge's own term holds it instead (see _edges).
        # A wire to a reaching end is as long as its counterparts make it:
        # shortening it would move them (see _reach).
        if not {s.start, s.end} & (boundaries.keys() | reaching.keys()):
            for endpoint, coefficient in ((after, 1), (before, -1)):
                variable = endpoint + "." + along
                constraints.objective[variable] = (
                    constraints.objective.get(variable, 0) + coefficient
                )
        for end in (s.start, s.end):
            cap = Shape(s.layer, Rect(-half, -half, half, half), nets[s.start])
            caps[end].append(cap)
            endpoint = nodes[end]
            if isinstance(endpoint, Via) and endpoint.at is not None:
                caps[endpoint.at].append(cap)
        if s.horizontal:
            f = Footprint(
                s.name,
                s.layer,
                nets[s.start],
                Expr(before + ".x", -half),
                Expr(s.start + ".y", -half),
                Expr(after + ".x", half),
                Expr(s.start + ".y", half),
                frozenset((alias[s.start], alias[s.end])),
            )
        else:
            f = Footprint(
                s.name,
                s.layer,
                nets[s.start],
                Expr(s.start + ".x", -half),
                Expr(before + ".y", -half),
                Expr(s.start + ".x", half),
                Expr(after + ".y", half),
                frozenset((alias[s.start], alias[s.end])),
            )
        footprints.append(f)
    # Area belongs to a continuous straight run, not each authored subdivision.
    # Keep local footprints for order/export references; use the union for
    # physical separation and emission. Equal widths make this union exact.
    local_segments = {
        f.owner: f for f in footprints if f.owner in {s.name for s in graph.segments}
    }
    physical: list[Footprint] = [f for f in footprints if f.owner not in local_segments]
    for run in runs:
        first, last = run[0], run[-1]
        wide = -(-tech.width(first.layer) // (2 * tech.grid)) * 2 * tech.grid
        along = "x" if first.horizontal else "y"
        before, after = (
            (first.start, last.end)
            if first.direction in ("right", "up")
            else (last.end, first.start)
        )
        constraints.add(
            before + "." + along,
            after + "." + along,
            tech.grid
            if any(
                (alias[n], first.layer) in native_area
                for s in run
                for n in (s.start, s.end)
            )
            else max(tech.grid, -(-tech.area(first.layer) // wide) - wide),
            f"run {[s.name for s in run]}: minimum area",
        )
        head, tail = local_segments[first.name], local_segments[last.name]
        physical.append(
            replace(
                head,
                x0=tail.x0 if first.direction == "left" else head.x0,
                x1=tail.x1 if first.direction == "right" else head.x1,
                y0=tail.y0 if first.direction == "down" else head.y0,
                y1=tail.y1 if first.direction == "up" else head.y1,
                joins=frozenset(alias[n] for s in run for n in (s.start, s.end)),
            )
        )
    footprints = physical
    # End pads joined by one selected straight conductor are parts of that
    # conductor, even if their minimum-area metal overlaps. This permission is
    # layer-specific: separate cuts and pads on other layers still need spacing.
    for i, footprint in enumerate(footprints):
        joins = {
            "$run:" + run[0].name
            for run in runs
            if footprint.layer == run[0].layer
            and any(footprint.owner in (s.start, s.end) for s in run)
        }
        if joins:
            footprints[i] = Footprint(
                footprint.owner,
                footprint.layer,
                footprint.net,
                footprint.x0,
                footprint.y0,
                footprint.x1,
                footprint.y1,
                footprint.joins | joins,
            )
    # Every pin is a landing window, shrunk by its selected native footprints.
    # An exported pin needs no routing of its own: its point is in its window.
    exported = {e.segment for e in graph.exports}
    for name, terminal in terminals.items():
        native = [s.rect for s in caps[name] if s.layer == terminal.layer]
        if not native and name not in exported:
            raise LayoutError(
                f"{name}: terminal has no incident segment or via on its layer"
            )
        pad = Rect.bounding(native) if native else None
        for axis, low, high in (
            (
                "x",
                terminal.rect.x0 - (pad.x0 if pad else 0),
                terminal.rect.x1 - (pad.x1 if pad else 0),
            ),
            (
                "y",
                terminal.rect.y0 - (pad.y0 if pad else 0),
                terminal.rect.y1 - (pad.y1 if pad else 0),
            ),
        ):
            constraints.add(
                "$zero",
                name + "." + axis,
                low,
                f"{name}: native {terminal.layer} pin window lower {axis}",
            )
            constraints.add(
                name + "." + axis,
                "$zero",
                -high,
                f"{name}: native {terminal.layer} pin window upper {axis}",
            )
    _edges(layout, constraints, caps, boundaries.values())
    extents: dict[str, list[Footprint]] = {n: [] for n in names}
    for f in (
        *[f for f in footprints if f.owner not in local_segments],
        *local_segments.values(),
    ):
        extents[f.owner].append(f)
    for n in graph.nodes:
        extents[n.name].extend(
            _at(n.name, n.name, s, frozenset((alias[n.name],))) for s in caps[n.name]
        )
    for s in graph.segments:
        extents[s.name].extend(extents[s.start] + extents[s.end])
    for name, rect in objects.items():
        extents[name] = [_fixed(name, Shape("", rect))]
    default_space = max(
        (tech.space(s.layer) for s in graph.segments), default=tech.grid
    )
    for i, order in enumerate(graph.orders):
        label = f"orders[{i}]" + (f" {order.name}" if order.name else "")
        if order.direction not in ("left_to_right", "bottom_to_top", "top_to_bottom"):
            raise LayoutError(f"{label}: unsupported direction")
        if not order.items or len(set(order.items)) != len(order.items):
            raise LayoutError(
                f"{label}: list must be nonempty without repeated objects"
            )
        for name in order.items:
            if name not in extents or not extents[name]:
                raise LayoutError(f"{label}: unknown or empty object {name}")
        if order.layers:
            for name in order.items:
                if not any(
                    not f.layer or f.layer in order.layers for f in extents[name]
                ):
                    raise LayoutError(
                        f"{label}: {name} has no shape on {', '.join(order.layers)}"
                    )
        for a, b in order.edges():
            for first in extents[a]:
                for second in extents[b]:
                    # With layers, an order separates its items where they
                    # face: on one of its layers each, or against a
                    # layerless object.
                    if order.layers and not (
                        not first.layer
                        or not second.layer
                        or (first.layer == second.layer and first.layer in order.layers)
                    ):
                        continue
                    gap = (
                        layer_space(tech, first.layer, second.layer)
                        if first.layer and second.layer
                        else default_space
                    )
                    high = first.x1 if order.axis == "x" else first.y1
                    low = second.x0 if order.axis == "x" else second.y0
                    constraints.add(
                        high.variable,
                        low.variable,
                        high.offset - low.offset + max(gap, tech.grid),
                        f"{label} {order.direction}({list(order.items)!r})",
                    )
    if len({c.name for c in graph.correspondences}) != len(graph.correspondences):
        raise LayoutError("correspondences need unique names")
    for c in graph.correspondences:
        if (
            not c.name
            or not c.pairs
            or c.transform not in ("mirror_x", "mirror_y", "half_turn")
        ):
            raise LayoutError(
                f"{c.name}: correspondence needs pairs and a supported transform"
            )
        if len(c.about) != 2 or any(n not in terminals for n in c.about):
            raise LayoutError(f"{c.name}: about must name two native pins")
        first, second = (terminals[n].rect for n in c.about)
        for a, b in c.pairs:
            if a not in nodes or b not in nodes:
                raise LayoutError(f"{c.name}: unknown counterpart {a}, {b}")
            one, other = nodes[a], nodes[b]
            if (isinstance(one, Boundary) or isinstance(other, Boundary)) and not (
                isinstance(one, Boundary)
                and isinstance(other, Boundary)
                and transformed_side(one.side, c.transform) == other.side
            ):
                raise LayoutError(
                    f"{c.name}: {a} and {b}: a boundary's counterpart under "
                    f"{c.transform} is a boundary on the side it mirrors to"
                )
            for axis, twice_total in (
                ("x", first.x0 + first.x1 + second.x0 + second.x1),
                ("y", first.y0 + first.y1 + second.y0 + second.y1),
            ):
                if any(_across(nodes[n], axis) for n in (a, b)):
                    # A boundary is at the cell's edge across its side,
                    # where everything else puts it: no image moves it.
                    continue
                reason = f"{c.name}: {c.transform} {a}, {b} about {c.about} ({axis})"
                if c.transform in ("half_turn", "mirror_" + axis) and axis in c.free:
                    constraints.reflected_about(
                        a + "." + axis,
                        b + "." + axis,
                        f"$centre.{c.name}.{axis}",
                        reason,
                    )
                elif c.transform in ("half_turn", "mirror_" + axis):
                    if twice_total % 2:
                        raise ConstraintError(
                            f"{reason}: reflection is incompatible with the grid"
                        )
                    constraints.reflected(
                        a + "." + axis, b + "." + axis, twice_total // 2, reason
                    )
                else:
                    constraints.equal(a + "." + axis, b + "." + axis, reason)
    _reach(constraints, graph, reaching)
    access_bounds: list[AccessBound] = []
    access_edges: list[tuple[str, str, int, str]] = []
    if len({a.name for a in graph.accesses}) != len(graph.accesses) or any(
        not a.name or a.name.startswith("$") for a in graph.accesses
    ):
        raise LayoutError("native accesses need unique names")
    for access in graph.accesses:
        if (
            access.side not in ("up", "down")
            or access.pin not in terminals
            or not isinstance(nodes.get(access.landing), Via)
        ):
            raise LayoutError(
                f"{access.name}: access needs a native pin, via and vertical side"
            )
        terminal = terminals[access.pin]
        if not any(
            s.layer == terminal.layer
            and s.net == terminal.net
            and s.rect.contains(terminal.rect)
            for s in base_shapes
        ):
            raise LayoutError(
                f"{access.name}: native access window is not covered by existing same-net metal"
            )
        if not any(
            s.start == access.pin
            and s.end == access.landing
            and s.layer == terminal.layer
            and s.direction == access.side
            for s in graph.segments
        ):
            raise LayoutError(f"{access.name}: missing selected straight native escape")
        native = [s.rect for s in caps[access.pin] if s.layer == terminal.layer]
        pad = Rect.bounding(native)
        low_x, high_x = terminal.rect.x0 - pad.x0, terminal.rect.x1 - pad.x1
        if low_x != high_x:
            raise LayoutError(
                f"{access.name}: native access currently requires a fixed x lane"
            )
        # Reserve the whole landing envelope, just as an explicit order against
        # a placed object does. This is intentionally conservative across layers.
        if any(not isinstance(nodes.get(n), Via) for n in access.envelope):
            raise LayoutError(f"{access.name}: access envelope needs via references")
        for n in access.envelope:
            if (
                constraints.from_variable(access.landing + ".y").get(n + ".y") != 0
                or constraints.from_variable(n + ".y").get(access.landing + ".y") != 0
            ):
                raise LayoutError(
                    f"{access.name}: access envelope vias must share the collector track"
                )
        landing = Rect.bounding(
            s.rect for n in (access.landing, *access.envelope) for s in caps[n]
        )
        below: list[Shape] = []
        above: list[Shape] = []
        for shape in base_shapes:
            if shape.net == terminal.net or shape.layer != terminal.layer:
                continue
            r = shape.rect
            own_pads = [s for s in caps[access.landing] if s.layer == terminal.layer]
            if own_pads and all(
                _separated(
                    constraints,
                    _at(access.landing, access.landing, own, frozenset()),
                    _fixed("native", shape),
                    max(
                        tech.space(shape.layer),
                        tech.wide_space(shape.layer, min(r.width, r.height)),
                        tech.wide_space(
                            own.layer, min(own.rect.width, own.rect.height)
                        ),
                    ),
                )
                for own in own_pads
            ):
                # An authored relation already selects a safe side. Do not add a
                # stronger cross-layer envelope margin to that proven clearance.
                continue
            if (
                r.x1 + default_space <= low_x + landing.x0
                or low_x + landing.x1 + default_space <= r.x0
            ):
                continue
            if r.y1 <= terminal.rect.y0:
                below.append(shape)
            elif r.y0 >= terminal.rect.y1:
                above.append(shape)
            else:
                raise UnspecifiedGeometry(
                    f"{access.name}: native {shape.layer} ({shape.net}) {r} obstructs "
                    "the selected access lane alongside its window; select another native window"
                )
        if below:
            obstacle = max(
                below, key=lambda s: (s.rect.y1, s.net, s.rect.x0, s.rect.x1)
            )
            limit = obstacle.rect.y1 + default_space - landing.y0
            access_edges.append(
                (
                    "$zero",
                    access.landing + ".y",
                    limit,
                    f"{access.name}: access above native {obstacle.layer} ({obstacle.net}) {obstacle.rect}",
                )
            )
            access_bounds.append(AccessBound(access.name, obstacle, "above", limit))
        if above:
            obstacle = min(
                above, key=lambda s: (s.rect.y0, s.net, s.rect.x0, s.rect.x1)
            )
            limit = obstacle.rect.y0 - default_space - landing.y1
            access_edges.append(
                (
                    access.landing + ".y",
                    "$zero",
                    -limit,
                    f"{access.name}: access below native {obstacle.layer} ({obstacle.net}) {obstacle.rect}",
                )
            )
            access_bounds.append(AccessBound(access.name, obstacle, "below", limit))
    for edge in access_edges:
        constraints.add(*edge)
    coordinates = constraints.solve()
    # A narrow escape can leave two sub-spacing notches between a wide native
    # bar and its via pad. Close only that selected, connected native joint.
    # This is physical normalization, not a detour or a spacing exemption.
    for access in graph.accesses:
        terminal = terminals[access.pin]
        native = max(
            (
                s.rect
                for s in base_shapes
                if s.layer == terminal.layer
                and s.net == terminal.net
                and s.rect.contains(terminal.rect)
            ),
            key=lambda r: (r.area, r.x0, r.y0, r.x1, r.y1),
        )
        pad = Rect.bounding(
            s.rect for s in caps[access.landing] if s.layer == terminal.layer
        )
        x, y = coordinates[access.landing + ".x"], coordinates[access.landing + ".y"]
        left, right = max(native.x0, x + pad.x0), min(native.x1, x + pad.x1)
        gap = tech.space(terminal.layer)
        if access.side == "down" and 0 < native.y0 - (y + pad.y1) < gap:
            low, high = Expr(access.landing + ".y", pad.y1), Expr("$zero", native.y0)
        elif access.side == "up" and 0 < y + pad.y0 - native.y1 < gap:
            low, high = Expr("$zero", native.y1), Expr(access.landing + ".y", pad.y0)
        else:
            continue
        if right <= left:
            continue
        joins = frozenset(
            j
            for f in footprints
            if f.layer == terminal.layer and alias[access.landing] in f.joins
            for j in f.joins
        )
        footprints.append(
            Footprint(
                "$native_join:" + access.name,
                terminal.layer,
                terminal.net,
                Expr("$zero", left),
                low,
                Expr("$zero", right),
                high,
                joins,
            )
        )
    # The same notch can occur between two via pads on one straight run.
    # Fill only their facing-edge gap, within their common transverse extent.
    # Each fill is checked against other routes and native metal below.
    for run in runs:
        first = run[0]
        joints = {alias[n] for s in run for n in (s.start, s.end)}
        pads_on_run = [
            (f, f.shape(coordinates).rect)
            for f in footprints
            if isinstance(nodes.get(f.owner), Via)
            and f.layer == first.layer
            and alias[f.owner] in joints
        ]
        horizontal = first.horizontal
        pads_on_run.sort(
            key=lambda item: (item[1].cx if horizontal else item[1].cy, item[0].owner)
        )
        for i, ((a, ar), (b, br)) in enumerate(zip(pads_on_run, pads_on_run[1:])):
            gap = br.x0 - ar.x1 if horizontal else br.y0 - ar.y1
            space = max(
                tech.space(first.layer),
                tech.wide_space(first.layer, min(ar.width, ar.height)),
                tech.wide_space(first.layer, min(br.width, br.height)),
            )
            if not 0 < gap < space:
                continue
            lo = max(ar.y0, br.y0) if horizontal else max(ar.x0, br.x0)
            hi = min(ar.y1, br.y1) if horizontal else min(ar.x1, br.x1)
            if hi <= lo:
                continue
            # Preserve symbolic edges so separation proofs follow the chosen
            # run when its coordinates vary within the original constraints.
            lower = (
                (a.y0 if ar.y0 >= br.y0 else b.y0)
                if horizontal
                else (a.x0 if ar.x0 >= br.x0 else b.x0)
            )
            upper = (
                (a.y1 if ar.y1 <= br.y1 else b.y1)
                if horizontal
                else (a.x1 if ar.x1 <= br.x1 else b.x1)
            )
            footprints.append(
                Footprint(
                    f"$pad_join:{first.name}:{i}",
                    first.layer,
                    a.net,
                    a.x1 if horizontal else lower,
                    lower if horizontal else a.y1,
                    b.x0 if horizontal else upper,
                    upper if horizontal else b.y0,
                    a.joins | b.joins,
                )
            )
    for a, b in combinations(footprints, 2):
        if a.owner == b.owner or a.joins & b.joins:
            continue
        _check_separation(layout, constraints, coordinates, a, b)
    base: list[Footprint] = []
    for shape in base_shapes:
        r = shape.rect
        containing = sorted(
            (box.area, name)
            for name, box in objects.items()
            if box.x0 <= r.x0 and box.y0 <= r.y0 and box.x1 >= r.x1 and box.y1 >= r.y1
        )
        owner = containing[0][1] if containing else "existing geometry"
        base.append(_fixed(owner, shape))
    for a in footprints:
        for b in base:
            if a.net == b.net:
                continue
            _check_separation(layout, constraints, coordinates, a, b)
    segment_names = {s.name for s in graph.segments}
    ports = {p.name for p in layout.schematic.module.ports}
    for export in graph.exports:
        if export.net not in ports or (
            export.segment not in segment_names and export.segment not in terminals
        ):
            raise LayoutError(
                f"export {export}: needs a selected segment or pin and module port"
            )
        net = (
            terminals[export.segment].net
            if export.segment in terminals
            else local_segments[export.segment].net
        )
        if net != export.net:
            raise LayoutError(f"export {export}: {export.segment} is on {net}")
    drawn = tuple(
        (f.owner, f.shape(coordinates))
        for f in sorted(footprints, key=lambda f: (f.owner, f.layer))
    )
    for _, shape in drawn:
        layout.add(shape.layer, shape.rect, shape.net)
    for export in graph.exports:
        shape = (
            terminals[export.segment]
            if export.segment in terminals
            else local_segments[export.segment].shape(coordinates)
        )
        layout.cell.pin(export.net, shape.layer, shape.rect)
    # The edges are those of what is drawn now: `finish` checks that nothing
    # drawn later moves them past these wires.
    for s in graph.segments:
        for end in (s.start, s.end):
            if end in boundaries:
                shape = local_segments[s.name].shape(coordinates)
                layout._to_edges.append((s.name, boundaries[end].side, shape))
    return DrawnGraph(
        tuple((n, coordinates[n + ".x"], coordinates[n + ".y"]) for n in sorted(nodes)),
        drawn,
        len(constraints.edges) + len(constraints.sums),
        tuple((run[0].name, tuple(s.name for s in run)) for run in runs),
        tuple(access_bounds),
    )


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


def _across(node: object, axis: str) -> bool:
    """Whether ``node`` is a boundary on a side that ``axis`` crosses."""
    if not isinstance(node, Boundary):
        return False
    return axis == ("y" if node.side in ("top", "bottom") else "x")


def _edges(
    layout: Layout,
    constraints: Constraints,
    caps: Mapping[str, Sequence[Shape]],
    boundaries: Iterable[Boundary],
) -> None:
    """The cell's edges that ``boundaries`` reach, a variable for each side
    ($top, $bottom, $left, $right): at or beyond every node's pads and every
    shape drawn so far, of any layer, wells included, and exactly where each
    boundary on that side ends its wire. The objective pulls each edge in,
    to the extreme of everything else, or as far as a boundary's wire needs
    for its minimum area, where its via is the outermost shape. They make
    the lowering use the metric solve, which, among the objective's optima,
    takes the smallest cell (``Constraints.extent``): a via's escape can tie
    with the edge, where the pin's minimum area sets it."""
    placed = {b.name: b.side for b in boundaries}
    if not placed:
        return
    try:
        drawn: Rect | None = layout._extent()
    except LayoutError:
        drawn = None  # nothing drawn yet: only the routing bounds the edges
    for side in sorted(set(placed.values())):
        edge = "$" + side
        vertical = side in ("top", "bottom")
        outward = side in ("top", "right")
        axis = "y" if vertical else "x"
        constraints.objective[edge] = constraints.extent[edge] = 1 if outward else -1
        for name, pads in sorted(caps.items()):
            if not pads:
                continue
            rects = [p.rect for p in pads]
            if vertical:
                reach = (
                    max(r.y1 for r in rects) if outward else min(r.y0 for r in rects)
                )
            else:
                reach = (
                    max(r.x1 for r in rects) if outward else min(r.x0 for r in rects)
                )
            point = f"{name}.{axis}"
            reason = f"{name} within the cell's {side} edge"
            ends = placed.get(name) == side
            if outward or ends:
                constraints.add(point, edge, reach, reason)
            if not outward or ends:
                constraints.add(edge, point, -reach, reason)
        if drawn is not None:
            reason = f"shapes drawn before within the cell's {side} edge"
            native = {
                "top": drawn.y1,
                "bottom": drawn.y0,
                "right": drawn.x1,
                "left": drawn.x0,
            }[side]
            if outward:
                constraints.add("$zero", edge, native, reason)
            else:
                constraints.add(edge, "$zero", -native, reason)


def _reach(
    constraints: Constraints, graph: Graph, reaching: Mapping[str, Junction]
) -> None:
    """The objective draws each reaching end as near each counterpart as the
    other relations allow, along its segment: for a mirror image across an
    axis, as near the axis, so that the orders between it and what faces it
    (the other net's step, in a crossing) set where it ends. The distance is
    a variable at least the difference either way."""
    along = {
        end: "x" if s.horizontal else "y"
        for s in graph.segments
        for end in (s.start, s.end)
        if end in reaching
    }
    for c in graph.correspondences:
        for a, b in c.pairs:
            for end, other in ((a, b), (b, a)):
                if end not in reaching or end == other or (end == b and a in reaching):
                    continue
                axis = along[end]
                one, two = end + "." + axis, other + "." + axis
                gap = f"$reach.{c.name}.{end}.{other}"
                reason = f"{c.name}: {end} reaches toward {other} ({axis})"
                constraints.at_least_apart(gap, one, two, reason)
                constraints.objective[gap] = constraints.objective.get(gap, 0) + 1


def _check_separation(
    layout: Layout,
    constraints: Constraints,
    coordinates: Mapping[str, int],
    a: Footprint,
    b: Footprint,
) -> None:
    tech = layout.tech
    gap = layer_space(tech, a.layer, b.layer)
    if a.layer != b.layer and not gap:
        return
    sa, sb = a.shape(coordinates), b.shape(coordinates)
    if a.layer == b.layer and tech.is_conductor(a.layer):
        gap = max(
            gap,
            tech.wide_space(a.layer, min(sa.rect.width, sa.rect.height)),
            tech.wide_space(b.layer, min(sb.rect.width, sb.rect.height)),
        )
    if _separated(constraints, a, b, gap):
        # A proof through the metric solver rests on its optimum, of which
        # only the point is checked exactly; a wrong optimum would claim too
        # much clearance. A sound proof holds at every feasible point, the
        # chosen coordinates among them.
        r, s = sa.rect, sb.rect
        apart = max(s.x0 - r.x1, r.x0 - s.x1, s.y0 - r.y1, r.y0 - s.y1)
        if apart < gap:
            found = f"overlap by {-apart} nm" if apart < 0 else f"are {apart} nm apart"
            raise LayoutError(
                f"{a.owner} ({a.layer}, {a.net}) and {b.owner} ({b.layer}, {b.net}) "
                f"were proven {gap} nm apart but {found} at the chosen "
                "coordinates: the metric solver returned a wrong bound"
            )
        return
    raise UnspecifiedGeometry(
        f"{a.owner} ({a.layer}, {a.net}) and {b.owner} ({b.layer}, {b.net}) lack a proven separation; "
        "add a spatial order between the relevant segments, junctions or placed objects, "
        "or change the explicit path. No detour was chosen."
    )
