"""What the routing IR states, as rows of the solve: the straight runs and
their least lengths, the landings' tracks, the correspondences, the
orders' differences, the anchors, the cell's edges, the reaching ends,
and the accesses' bounds in their lanes."""

from __future__ import annotations

from collections.abc import Callable, Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass, replace
from typing import NamedTuple

from ic.ledare.layout import abutment
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.layout.routing.graph import (
    AccessBound,
    Boundary,
    Graph,
    Junction,
    NativeAccess,
    Node,
    Segment,
    Side,
    Via,
)
from ic.ledare.layout.routing.lowering import spacings
from ic.ledare.layout.routing.lowering.constraints import (
    Constraints,
    Difference,
    in_64_bits,
)
from ic.ledare.layout.routing.lowering.metric import (
    ConstraintError,
    UnspecifiedGeometry,
)
from ic.ledare.layout.routing.lowering.placing import (
    Footprint,
    at,
    moving,
    static_width,
    um,
)
from ic.ledare.layout.routing.lowering.proofs import separated
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.lowering.results import Clusters, CutChoice, Edge
from ic.ledare.layout.routing.lowering.rows import Object, Rows
from ic.ledare.layout.routing.lowering.spacings import Asked
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.transforms import transformed_side
from ic.ledare.layout.spacing import layer_space
from ic.ledare.layout.tech import Tech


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
    # By what a successor shares with the segment before it, in order.
    starting: dict[tuple[str, int, str, str], list[Segment]] = {}
    for t in segments:
        starting.setdefault((t.layer, t.width, t.direction, alias[t.start]), []).append(
            t
        )
    successors = {
        s.name: [
            t
            for t in starting.get((s.layer, s.width, s.direction, alias[s.end]), ())
            if s is not t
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
    # In the graph's order, so that what follows the runs' order (the
    # separations that the proof lacks, first of all) doesn't follow names.
    for first in segments:
        if first.name in continued:
            continue
        chain = [first]
        while chain[-1].name in following:
            chain.append(following[chain[-1].name])
        visited.update(s.name for s in chain)
        runs.append(tuple(chain))
    if len(visited) != len(segments):
        raise ConstraintError("run_cycle")
    return tuple(runs)


class Lanes(NamedTuple):
    """What `access_bounds` reads of a lowering's: its graph, the pads at
    each node (``caps``), the accesses whose cuts the solve chooses, the
    shapes and pins as placed, what is drawn before the routing by layer,
    the space that a layerless object keeps, the stated spaces, and what
    moves with each row and frame."""

    tech: Tech
    graph: Graph
    nodes: Mapping[str, Node]
    caps: Mapping[str, list[Shape]]
    access_choice: Mapping[str, Sequence[CutChoice]]
    placed_shapes: Sequence[Shape]
    placed_terminals: Mapping[str, Shape]
    drawn_by_layer: Mapping[str, list[Shape]]
    default_space: int
    spaced: Asked
    shape_rows: Mapping[Shape, str]
    shape_frames: Mapping[Shape, str]
    rows_at: Mapping[str, int]


def access_bounds(
    lanes: Lanes,
    proofs: Constraints,
    capsf: Callable[[str], Sequence[Shape]] | None = None,
    only: str | None = None,
) -> tuple[list[Edge], list[AccessBound]]:
    """The bounds of the accesses' landings by native metal in their
    lanes, but for metal that ``proofs`` already prove them clear of:
    ``constraints``, as the rows are placed, or the same relations with
    the rows free (``_room``), where a proof holds wherever they move.
    The pads at each node as ``capsf`` gives them (``caps``'); those of
    the access ``only`` alone where given, else of each access but
    those whose cuts the solve chooses (``access_choice``), which the
    caller bounds by option."""
    graph, caps, access_choice = lanes.graph, lanes.caps, lanes.access_choice
    access_bounds: list[AccessBound] = []
    access_edges: list[Edge] = []
    caps_here = capsf or caps.__getitem__
    for access in graph.accesses:
        if only is not None and access.name != only:
            continue
        if only is None and access.name in access_choice:
            continue
        terminal, low_x, landing = _access_lane(lanes, proofs, access, caps_here)
        below, above = _lane_metal(
            lanes, proofs, access, caps_here, terminal, low_x, landing
        )
        _lane_bounds(lanes, access, landing, below, above, access_edges, access_bounds)
    return access_edges, access_bounds


def _access_lane(
    lanes: Lanes,
    proofs: Constraints,
    access: NativeAccess,
    caps_here: Callable[[str], Sequence[Shape]],
) -> tuple[Shape, int, Rect]:
    """``access``'s pin's terminal, the x of its landing's lane, from its
    pads, and the landing's envelope about its point (`access_bounds`); a
    LayoutError for an access without a native pin, a via, a vertical side,
    native metal of its net over its window, its straight escape, a fixed
    lane, or an envelope of vias on its landing's track."""
    graph, nodes, placed_shapes, placed_terminals = (
        lanes.graph,
        lanes.nodes,
        lanes.placed_shapes,
        lanes.placed_terminals,
    )
    if (
        access.side not in ("up", "down")
        or access.pin not in placed_terminals
        or not isinstance(nodes.get(access.landing), Via)
    ):
        raise LayoutError(
            f"{access.name}: access needs a native pin, via and vertical side"
        )
    terminal = placed_terminals[access.pin]
    if not any(
        s.layer == terminal.layer
        and s.net == terminal.net
        and s.rect.contains(terminal.rect)
        for s in placed_shapes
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
    native = [s.rect for s in caps_here(access.pin) if s.layer == terminal.layer]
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
            proofs.distance(access.landing + ".y", n + ".y") != 0
            or proofs.distance(n + ".y", access.landing + ".y") != 0
        ):
            raise LayoutError(
                f"{access.name}: access envelope vias must share the collector track"
            )
    landing = Rect.bounding(
        s.rect for n in (access.landing, *access.envelope) for s in caps_here(n)
    )
    return terminal, low_x, landing


def _lane_metal(
    lanes: Lanes,
    proofs: Constraints,
    access: NativeAccess,
    caps_here: Callable[[str], Sequence[Shape]],
    terminal: Shape,
    low_x: int,
    landing: Rect,
) -> tuple[list[Shape], list[Shape]]:
    """The native metal on ``access``'s pin's layer in its landing's lane
    that ``proofs`` don't prove its landing clear of, below its window and
    above it (`access_bounds`); an UnspecifiedGeometry for metal in the lane
    beside its window."""
    tech, drawn_by_layer, default_space, spaced = (
        lanes.tech,
        lanes.drawn_by_layer,
        lanes.default_space,
        lanes.spaced,
    )
    shape_rows, shape_frames, rows_at = (
        lanes.shape_rows,
        lanes.shape_frames,
        lanes.rows_at,
    )
    below: list[Shape] = []
    above: list[Shape] = []
    own_pads = [s for s in caps_here(access.landing) if s.layer == terminal.layer]
    feet = [
        (at(access.landing, access.landing, own, frozenset()), own) for own in own_pads
    ]
    for shape in drawn_by_layer.get(terminal.layer, ()):
        r = shape.rect
        if shape.net == terminal.net and not _unjoinable(
            tech,
            terminal.layer,
            r,
            terminal.rect,
            (low_x + landing.x0, low_x + landing.x1),
        ):
            continue
        # Metal outside the landing's lane needn't be proven clear:
        # the bound is for what it lands between. As the proof would
        # first, check the differences, whose cycle is the error.
        if feet:
            proofs.check_differences()
        if (
            r.x1 + default_space <= low_x + landing.x0
            or low_x + landing.x1 + default_space <= r.x0
        ):
            continue
        if feet and all(
            separated(
                proofs,
                foot,
                moving(proofs, "native", shape, shape_rows, rows_at, shape_frames),
                max(
                    spaced.between(tech, shape.layer, terminal.net, shape.net),
                    _wide_space(
                        tech,
                        shape.layer,
                        min(r.width, r.height),
                        f"{access.name}: native {shape.layer} ({shape.net}) {r}",
                    ),
                    _wide_space(
                        tech,
                        own.layer,
                        min(own.rect.width, own.rect.height),
                        f"{access.name}: its landing's {own.layer} pad {own.rect}",
                    ),
                ),
            )
            for foot, own in feet
        ):
            # An authored relation already selects a safe side. Do not add a
            # stronger cross-layer envelope margin to that proven clearance.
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
    return below, above


def _wide_space(tech: Tech, layer: str, width: int, what: str) -> int:
    """The space that ``layer``'s metal ``width`` wide keeps
    (`Tech.wide_space`), ``what`` that metal: refused where the width passes
    the 64 bits in which the rules take it, before they take it, a value
    derived from the request that the lowering doesn't take
    (decisions/authored_routing.md, "The lowering's requests and its results
    ... are messages ...")."""
    if not in_64_bits(width):
        raise LayoutError(
            f"{what}: {width} nm wide, past the 64 bits in which the rules take a width"
        )
    return tech.wide_space(layer, width)


def _limit(access: NativeAccess, obstacle: Shape, side: str, limit: int) -> int:
    """``access``'s landing's bound ``side`` the native ``obstacle``, ``limit``,
    refused where it passes the 64 bits in which its message holds it, before
    an `AccessBound` holds it."""
    if not in_64_bits(limit):
        raise LayoutError(
            f"{access.name}: a bound of {limit} nm {side} native {obstacle.layer} "
            f"({obstacle.net}) {obstacle.rect}, past the 64 bits in which its "
            "message holds it"
        )
    return limit


def _lane_bounds(
    lanes: Lanes,
    access: NativeAccess,
    landing: Rect,
    below: Sequence[Shape],
    above: Sequence[Shape],
    access_edges: list[Edge],
    access_bounds: list[AccessBound],
) -> None:
    """``access_edges`` and ``access_bounds`` with ``access``'s landing
    kept above the highest of the metal ``below`` its window and below the
    lowest of that ``above`` it, each from the offset of the row that the
    metal is of (`access_bounds`)."""
    default_space, shape_rows, rows_at = (
        lanes.default_space,
        lanes.shape_rows,
        lanes.rows_at,
    )
    if below:
        obstacle = max(below, key=lambda s: (s.rect.y1, s.net, s.rect.x0, s.rect.x1))
        limit = obstacle.rect.y1 + default_space - landing.y0
        # From the offset of the row that the obstacle is of.
        row = shape_rows.get(obstacle, "$zero")
        access_edges.append(
            (
                row,
                access.landing + ".y",
                limit - rows_at.get(row, 0),
                f"{access.name}: access above native {obstacle.layer} ({obstacle.net}) {obstacle.rect}",
                (access.name,),
            )
        )
        access_bounds.append(
            AccessBound(
                access.name, obstacle, "above", _limit(access, obstacle, "above", limit)
            )
        )
    if above:
        obstacle = min(above, key=lambda s: (s.rect.y0, s.net, s.rect.x0, s.rect.x1))
        limit = obstacle.rect.y0 - default_space - landing.y1
        row = shape_rows.get(obstacle, "$zero")
        access_edges.append(
            (
                access.landing + ".y",
                row,
                rows_at.get(row, 0) - limit,
                f"{access.name}: access below native {obstacle.layer} ({obstacle.net}) {obstacle.rect}",
                (access.name,),
            )
        )
        access_bounds.append(
            AccessBound(
                access.name, obstacle, "below", _limit(access, obstacle, "below", limit)
            )
        )


def correspondences(
    constraints: Constraints,
    graph: Graph,
    nodes: Mapping[str, Node],
    terminals: Mapping[str, Shape],
    pin_rows: Mapping[str, str],
    pin_frames: Mapping[str, str],
    rows_at: Mapping[str, int],
) -> None:
    """The relations of ``graph``'s correspondences: each pair's points
    reflected about the centre of its two native pins, which moves with
    their rows (``pin_rows``, across the frames ``pin_frames``), or about a
    free centre, or alike where the transform keeps the axis, each of their
    rows carrying the correspondence's name (``Row.source``)."""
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
        # The rows that the centre moves with across them: those of its pins;
        # and across the frames, their frames.
        about_rows = tuple(pin_rows[n] for n in c.about if n in pin_rows)
        about_frames = tuple(pin_frames[n] for n in c.about if n in pin_frames)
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
                p, q = c.about
                # A pair of a node with itself holds it on the centre.
                mate, whose = (b, "their") if a != b else ("its own image,", "its")
                pair = f"{c.name}: {c.transform} {a}, {mate}"
                if c.transform in ("half_turn", "mirror_" + axis) and axis in c.free:
                    constraints.reflected_about(
                        a + "." + axis,
                        b + "." + axis,
                        f"$centre.{c.name}.{axis}",
                        f"{pair} about {whose} free centre ({axis})",
                        (a, b),
                        source=c.name,
                    )
                elif c.transform in ("half_turn", "mirror_" + axis):
                    reason = f"{pair} about {p}, {q} ({axis})"
                    if twice_total % 2:
                        raise ConstraintError("reflection_grid", reason=reason)
                    rows = about_rows if axis == "y" else about_frames
                    constraints.reflected(
                        a + "." + axis,
                        b + "." + axis,
                        twice_total // 2 - sum(rows_at[r] for r in rows),
                        reason,
                        (a, b, p, q),
                        rows,
                        source=c.name,
                    )
                else:
                    constraints.equal(
                        a + "." + axis,
                        b + "." + axis,
                        f"{pair} alike in {axis}",
                        (a, b),
                        source=c.name,
                    )


class OrderSpaces(NamedTuple):
    """What `order_differences` reads of a lowering's: each object's
    footprints (``extents``), each segment's own (``own``, of an order of
    its items' own shapes), what widens some, the objects' layers and
    spaces of their own, the space that a layerless object keeps, the
    stated spaces and the clusters' gaps; and its caches, of the space
    between two layers' shapes and of each shape's wide metal's."""

    tech: Tech
    extents: Mapping[str, list[Footprint]]
    own: Mapping[str, list[Footprint]]
    widened_by: Mapping[str, str]
    objects: Mapping[str, Object]
    default_space: int
    spaced: Asked
    clustered: Clusters
    gaps: dict[
        tuple[tuple[str, ...], tuple[str, ...] | None, tuple[str, ...] | None],
        int | None,
    ]
    wide: dict[int, int]


def _layers_of(objects: Mapping[str, Object], f: Footprint) -> tuple[str, ...] | None:
    """A shape's layer; an object's own, else None: every layer."""
    if f.layer:
        return (f.layer,)
    o = objects.get(f.owner)
    return o.layers if o is not None and o.layers else None


def order_differences(
    spaces: OrderSpaces, order: SpatialOrder, label: str
) -> list[Edge]:
    """The differences that ``order`` states, as ``constraints.add``
    takes them: every pair of its items' shapes, of a segment its own alone
    where the order is of its items' own (``order.own``), kept the space
    that the order's layers and theirs ask (`_order_gap`), each shape's wide
    metal's, an object's own, a stated space and a cluster's gap, the
    largest."""
    (
        tech,
        extents,
        own_extents,
        widened_by,
        objects,
        default_space,
        spaced,
        clustered,
        order_gaps,
        wide_spaces,
    ) = spaces

    def wide_space(f: Footprint) -> int:
        found = wide_spaces.get(id(f))
        if found is None:
            found = wide_spaces[id(f)] = (
                _wide_space(
                    tech, f.layer, static_width(f), f"{label}: {f.owner}'s {f.layer}"
                )
                if tech.is_conductor(f.layer)
                else 0
            )
        return found

    word = {
        "left_to_right": "left of",
        "bottom_to_top": "below",
        "top_to_bottom": "above",
    }[order.direction]
    on = f" on {', '.join(order.layers)}" if order.layers else ""

    def shapes(item: str) -> Sequence[Footprint]:
        found = own_extents.get(item) if order.own else None
        return extents[item] if found is None else found

    out: list[Edge] = []
    for a, b in order.edges():
        sizes = "".join(
            f", {item} {widened_by[item]}" for item in (a, b) if item in widened_by
        )
        reason = f"{label}: {a} {word} {b}{on}{sizes}"
        for first in shapes(a):
            for second in shapes(b):
                key = (
                    order.layers,
                    _layers_of(objects, first),
                    _layers_of(objects, second),
                )
                gap = order_gaps.get(key, -1)
                if gap == -1:
                    gap = order_gaps[key] = _order_gap(
                        tech, order.layers, key[1], key[2], default_space
                    )
                if gap is None:
                    continue
                if first.layer and first.layer == second.layer:
                    gap = max(gap, wide_space(first), wide_space(second))
                why = reason
                own, of = _own_space(objects, order.layers, first, second)
                if own > gap or (of and own == 0):
                    gap = own
                    why = f"{reason}, {um(own)} um apart on {of}"
                least = spacings.least(spaced, first, second)
                if least is not None and least.distance > gap:
                    gap = least.distance
                    why = f"{reason}, {um(gap)} um apart on {first.layer} by {least.by}"
                array = max(
                    clustered.gap(first, second),
                    clustered.before_gap(first, second),
                    clustered.before_gap(second, first),
                )
                if array > gap:
                    gap = array
                    on_layer = first.layer or second.layer
                    why = f"{reason}, {um(gap)} um apart on {on_layer} as cuts of an array"
                high = first.x1 if order.axis == "x" else first.y1
                low = second.x0 if order.axis == "x" else second.y0
                out.append(
                    (
                        high.variable,
                        low.variable,
                        high.offset
                        - low.offset
                        + (gap if of and own == 0 else max(gap, tech.grid)),
                        why,
                        (a, b),
                    )
                )
    return out


def graph_orders(
    constraints: Constraints,
    graph: Graph,
    spaces: OrderSpaces,
    held: Collection[SpatialOrder] = (),
) -> None:
    """The differences of the graph's orders but ``held``'s (`_held_open`),
    each checked: a supported direction, items that it names once, each an
    object with shapes, on the order's layers where it names them."""
    extents, objects = spaces.extents, spaces.objects
    for i, order in enumerate(graph.orders):
        label = order.labelled(i)
        if order.direction not in ("left_to_right", "bottom_to_top", "top_to_bottom"):
            raise LayoutError(f"{label}: unsupported direction")
        if not order.items or len(set(order.items)) != len(order.items):
            raise LayoutError(
                f"{label}: list must be nonempty without repeated objects"
            )
        for name in order.items:
            if name not in extents or not extents[name]:
                raise LayoutError(f"{label}: unknown or empty object {name}")
        for name in order.items if order.layers else ():
            if not any(
                (on := _layers_of(objects, f)) is None or set(on) & set(order.layers)
                for f in extents[name]
            ):
                raise LayoutError(
                    f"{label}: {name} has no shape on {', '.join(order.layers)}"
                )
        for d in () if order in held else order_differences(spaces, order, label):
            constraints.add(*d)


def anchors(
    request: Request,
    graph: Graph,
    nodes: Mapping[str, Node],
    terminals: Mapping[str, Shape],
    runs: Sequence[tuple[Segment, ...]],
    continued: Mapping[str, str],
) -> list[tuple[str, str, int, str]]:
    """The coordinates that the graph's typed objects fix, rather than the
    solve (node, axis, nm, why): a wire that continues a rail starts at the
    rail's end on its side, at its middle across; and a boundary
    that ends an exported wire at the edge where the schematic joins the
    port stands where the parameters state the port's pin along that edge
    (``Layout.pins_at``), as does the boundary of the run that a run's
    export makes the pin."""
    found: list[tuple[str, str, int, str]] = []
    for s in graph.segments:
        if s.name not in continued or s.start not in terminals:
            continue
        # Along the rail, which _continuing has checked; a segment that goes
        # on from the end of one is aligned with it, through its start.
        t = terminals[s.start].rect
        half = s.width // 2
        x = t.x0 + half if s.direction == "left" else t.x1 - half
        at = {"x": x, "y": (t.y0 + t.y1) // 2}
        reason = (
            f"{s.start}: at the {s.direction} end of {continued[s.name]}, which "
            f"{s.name} continues"
        )
        found += [(s.start, axis, value, reason) for axis, value in at.items()]
    positions = request.placed.pin_positions
    edges = request.circuit.edges
    named = {s.name: s for s in graph.segments}
    for export in graph.exports:
        position = positions.get(export.net)
        edge = edges.get(export.net)
        if position is None or edge is None or export.segment not in named:
            continue
        exported = (
            next(r for r in runs if export.segment in {s.name for s in r})
            if export.run
            else (named[export.segment],)
        )
        for s in exported:
            for end in (s.start, s.end):
                node = nodes.get(end)
                if isinstance(node, Boundary) and node.side == edge:
                    axis = "x" if edge in ("top", "bottom") else "y"
                    reason = (
                        f"{end}: {export.net}'s pin at the cell's {edge} edge, where "
                        f"the parameters state it, {axis} = {position / 1000:g} um"
                    )
                    found.append((end, axis, position, reason))
    return found


@dataclass(frozen=True)
class Track:
    """The track that a landing (``Via.on``) stands on: its straight run, or
    None for a track of one via, which no run joins; and its two ends, the
    left one first."""

    run: tuple[Segment, ...] | None
    ends: tuple[str, str]


def tracks(
    landings: Mapping[str, Via],
    runs: Sequence[tuple[Segment, ...]],
    alias: Mapping[str, str],
) -> dict[str, Track]:
    """The track that each landing stands on: the horizontal run on its
    bottom layer through both of its ends, which are ordered along the run,
    as the graph may name them either way round (a transformed collector's
    first via is its rightmost under mirror_x)."""
    found: dict[str, Track] = {}
    for name, landing in landings.items():
        assert landing.on is not None
        first, last = landing.on
        if first == last:
            found[name] = Track(None, (first, last))
            continue
        run = next(
            (
                r
                for r in runs
                if r[0].horizontal
                and r[0].layer == landing.bottom
                and {alias[first], alias[last]}
                <= {alias[n] for s in r for n in (s.start, s.end)}
            ),
            None,
        )
        if run is None:
            raise LayoutError(
                f"{name}: lands on a track of {landing.bottom} from {first} to "
                f"{last}, but no straight run of {landing.bottom} joins them"
            )
        # A run's segments run right, end to end (straight_runs).
        along = [alias[run[0].start], *(alias[s.end] for s in run)]
        if along.index(alias[first]) > along.index(alias[last]):
            first, last = last, first
        found[name] = Track(run, (first, last))
    return found


def joined(
    nodes: Mapping[str, Node],
    segments: Sequence[Segment],
    tracks: Mapping[str, Track],
) -> dict[frozenset[str], frozenset[str]]:
    """The pairs of vias whose pads on a layer are one conductor, by their
    names, each with those layers: the two vias that end one segment, on its
    layer, not two farther apart along one straight run; and a landing
    (``tracks``), whose pad on its track's layer is the track's metal
    wherever along the track it stands, with every via that ends a segment
    of the track's run, or the track's one via, and every other landing on
    the track, on that layer (decisions/authored_routing.md, "A picture's
    layout completes its orders in the lowering's solve, ...")."""
    found: dict[frozenset[str], set[str]] = {}

    def join(a: str, b: str, layer: str) -> None:
        if a != b:
            found.setdefault(frozenset((a, b)), set()).add(layer)

    for s in segments:
        if isinstance(nodes.get(s.start), Via) and isinstance(nodes.get(s.end), Via):
            join(s.start, s.end, s.layer)
    # The landings by their track, a run by its first segment.
    landed: dict[tuple[str, str], list[str]] = {}
    for name, track in tracks.items():
        landing = nodes[name]
        assert isinstance(landing, Via)
        # The track's layer, its run's.
        layer = landing.bottom
        ends = (
            [n for s in track.run for n in (s.start, s.end)]
            if track.run is not None
            else [track.ends[0]]
        )
        for end in dict.fromkeys(ends):
            if isinstance(nodes.get(end), Via):
                join(name, end, layer)
        key = track.run[0].name if track.run is not None else track.ends[0]
        landed.setdefault((key, layer), []).append(name)
    for (_, layer), names in landed.items():
        for i, a in enumerate(names):
            for b in names[i + 1 :]:
                join(a, b, layer)
    return {pair: frozenset(layers) for pair, layers in found.items()}


def joined_of(graph: Graph) -> dict[frozenset[str], frozenset[str]]:
    """`joined` of ``graph``'s segments and its landings' tracks, read as a
    lowering reads them: a via at a pin by the pin's name."""
    nodes = {n.name: n for n in graph.nodes}
    alias = {
        name: n.at if isinstance(n, Via) and n.at else name for name, n in nodes.items()
    }
    landings = {
        name: n for name, n in nodes.items() if isinstance(n, Via) and n.on is not None
    }
    found = tracks(landings, straight_runs(graph.segments, alias), alias)
    return joined(nodes, graph.segments, found)


def unstacked(
    tech: Tech,
    landings: Mapping[str, Via],
    tracks: Mapping[str, Track],
    footprints: Sequence[Footprint],
    alias: Mapping[str, str],
) -> None:
    """Refuse a landing whose cuts the rules keep a space from the cuts of
    the vias on its track, of another layer: where a process doesn't stack
    vias, the landing stands in one gap between contacts, which nothing
    says, and the lowering doesn't choose (neither gf180mcuD's rules nor
    sky130A's keep two cuts of different layers apart)."""
    cuts: dict[str, set[str]] = {}
    for f in footprints:
        if tech.is_cut(f.layer):
            cuts.setdefault(f.owner, set()).add(f.layer)
    for name, landing in landings.items():
        track = tracks[name]
        on = (
            {alias[n] for s in track.run for n in (s.start, s.end)}
            if track.run is not None
            else {alias[end] for end in track.ends}
        )
        others = sorted(
            (layer, owner)
            for owner, layers in cuts.items()
            if alias.get(owner, owner) in on
            for layer in layers
        )
        for cut in sorted(cuts.get(name, ())):
            for layer, owner in others:
                space = layer_space(tech, cut, layer) if layer != cut else 0
                if space:
                    raise LayoutError(
                        f"{name}: {tech.name}'s rules keep {cut} {um(space)} um "
                        f"from {layer}, so this landing's {cut} can't stand on "
                        f"{owner}'s {layer}, as it may anywhere along its track: "
                        "a landing stands where its column does, in whichever "
                        "gap between contacts, which the routing doesn't say "
                        "and the lowering doesn't choose. Land the column on a "
                        "contact's via instead"
                    )


def _across(node: object, axis: str) -> bool:
    """Whether ``node`` is a boundary on a side that ``axis`` crosses."""
    if not isinstance(node, Boundary):
        return False
    return axis == ("y" if node.side in ("top", "bottom") else "x")


def edges(
    request: Request,
    constraints: Constraints,
    caps: Mapping[str, Sequence[Shape]],
    boundaries: Iterable[Boundary],
    rows: Rows | None = None,
    rows_at: Mapping[str, int] | None = None,
    options: Mapping[str, Sequence[Sequence[Shape]]] | None = None,
    option: Callable[[str, int, Difference], None] | None = None,
    *,
    tech: Tech,
) -> None:
    """The cell's edges that ``boundaries`` reach, a variable for each side
    ($top, $bottom, $left, $right): at or beyond every node's pads and every
    shape drawn so far, of any layer, wells included, and exactly where each
    boundary on that side ends its wire. The objective pulls each edge in,
    to the extreme of everything else, or as far as a boundary's wire needs
    for its minimum area, where its via is the outermost shape. They make
    the lowering use the metric solve, which, among the objective's optima,
    takes the smallest cell (``Constraints.extent``): a via's escape can tie
    with the edge, where the pin's minimum area sets it.

    Where the cell abuts its neighbours (``Layout.abut``), everything but
    the boundaries' own wires keeps its margin from the edge
    (``abutment.margins``), so that a neighbour's shapes keep the spacing
    from it across the edge.

    A node of ``options`` holds each of its pads by option, as a choice of
    its vias' cuts gives them, which ``option`` states as that option's;
    its caller holds them as far as the least of them reach."""
    placed = {b.name: b.side for b in boundaries}
    if not placed:
        return
    # None where nothing is drawn yet: only the routing bounds the edges.
    drawn = request.placed.extent
    abutting = request.placed.abutting & set(placed.values())
    shapes = request.placed.shapes if drawn is not None and abutting else []
    margins = abutment.margins(tech, shapes)
    for side in sorted(set(placed.values())):
        edge = "$" + side
        outward = side in ("top", "right")
        axis = "y" if side in ("top", "bottom") else "x"
        sign = 1 if outward else -1
        keep = side in request.placed.abutting
        constraints.objective[edge] = constraints.extent[edge] = sign
        for name, pads in sorted(caps.items()):
            point = f"{name}.{axis}"
            reason = f"{name} within the cell's {side} edge"
            ends = placed.get(name) == side
            held: list[list[Difference]] = []
            for way in (options or {}).get(name, (pads,)):
                held.append([])
                if not way:
                    continue
                # How far the pads reach out, past the point; with the cell
                # abutting there, with their margins, but for the wire's own
                # end at the edge.
                kept = (
                    abutment.margins(tech, way) if keep and not ends else [0] * len(way)
                )
                reach = sign * max(
                    sign * abutment.reach(p.rect, side) + margin
                    for p, margin in zip(way, kept)
                )
                if outward or ends:
                    held[-1].append((point, edge, reach, reason, (name,)))
                if not outward or ends:
                    held[-1].append((edge, point, -reach, reason, (name,)))
            if name in (options or {}) and option is not None:
                for k, differences in enumerate(held):
                    for difference in differences:
                        option(name, k, difference)
                held = []
            for differences in held:
                for difference in differences:
                    constraints.add(*difference)
        if drawn is not None and rows is not None and rows.frames and rows_at:
            _frames_edge(
                request, constraints, rows, rows_at, side, keep, shapes, margins
            )
        elif drawn is not None:
            reason = f"shapes drawn before within the cell's {side} edge"
            native = abutment.reach(drawn, side)
            if keep:
                # A request's extent stands apart from its shapes, which may
                # be none.
                if not shapes:
                    raise LayoutError(
                        "the request gives an extent of the shapes drawn before "
                        f"the routing but no shape, whose margins the cell's {side} "
                        "edge keeps, as the cell abuts there"
                    )
                native = sign * max(
                    sign * abutment.reach(shape.rect, side) + margin
                    for shape, margin in zip(shapes, margins)
                )
                reason += ", by their margins, as the cell abuts there"
            # The top and the bottom move with the native rows there, the top
            # row and the bottom one, whose shapes, implants and wells reach
            # furthest; the sides stay where they are.
            base = "$zero"
            if rows is not None and rows_at and side in ("top", "bottom"):
                row = rows.rows[0 if side == "top" else -1]
                base = "$row." + row.name
                native -= rows_at[base]
            if outward:
                constraints.add(base, edge, native, reason)
            else:
                constraints.add(edge, base, -native, reason)


def _frames_edge(
    request: Request,
    constraints: Constraints,
    rows: Rows,
    rows_at: Mapping[str, int],
    side: Side,
    keep: bool,
    shapes: Sequence[Shape],
    margins: Sequence[int],
) -> None:
    """The cell's ``side`` edge beyond what is drawn before the routing,
    where frames stand side by side: each frame's shapes, its implants and
    wells among them, moving with its top row or its bottom one (top and
    bottom) or across with it (left and right), and what else is drawn
    where it is; with their margins where the cell abuts there (``keep``,
    ``shapes`` and their ``margins``)."""
    edge = "$" + side
    outward = side in ("top", "right")
    sign = 1 if outward else -1
    abuts = ", by their margins, as the cell abuts there" if keep else ""
    native = {(s.layer, s.rect) for s in rows.shapes}
    others = [s for s in request.placed.shapes if (s.layer, s.rect) not in native]
    for f in rows.frames:
        # A frame's rows, which its message lists, may be none.
        if not f.rows:
            raise LayoutError(
                f"frame {f.name} holds no row, where the cell's edges move with "
                "each frame's top and bottom rows"
            )
        base = {
            "top": "$row." + f.rows[0],
            "bottom": "$row." + f.rows[-1],
        }.get(side, "$frame." + f.name)
        reach = abutment.reach(f.extent, side)
        if keep:
            own = {(s.layer, s.rect) for s in f.shapes}
            kept = [
                sign * abutment.reach(shape.rect, side) + margin
                for shape, margin in zip(shapes, margins)
                if (shape.layer, shape.rect) in own
            ]
            # A frame's shapes, which its message lists, may be none of
            # those drawn before the routing.
            if not kept:
                raise LayoutError(
                    f"frame {f.name}: none of its shapes is among those drawn "
                    f"before the routing, whose margins the cell's {side} edge "
                    "keeps, as the cell abuts there"
                )
            reach = sign * max(kept)
        reason = (
            f"frame {f.name}'s shapes drawn before within the cell's {side} edge{abuts}"
        )
        value = reach - rows_at[base]
        if outward:
            constraints.add(base, edge, value, reason)
        else:
            constraints.add(edge, base, -value, reason)
    if others:
        reach = abutment.reach(Rect.bounding(s.rect for s in others), side)
        if keep:
            reach = sign * max(
                sign * abutment.reach(shape.rect, side) + margin
                for shape, margin in zip(shapes, margins)
                if (shape.layer, shape.rect) not in native
            )
        reason = f"shapes drawn before within the cell's {side} edge{abuts}"
        if outward:
            constraints.add("$zero", edge, reach, reason)
        else:
            constraints.add(edge, "$zero", -reach, reason)


def _order_gap(
    tech: Tech,
    order: Sequence[str],
    first: Sequence[str] | None,
    second: Sequence[str] | None,
    default_space: int,
) -> int | None:
    """The space that an order keeps between two of its items' shapes, on
    the layers ``first`` and ``second`` stand for (None: a layerless object,
    every layer), or None where they don't face. The largest of the rules'
    spaces between their layers, where an object stands for several; with
    the order's layers, only on the same one of those, but against a
    layerless object, which faces everything at the graph's largest space."""
    if first is None or second is None:
        return default_space
    pairs = [(x, y) for x in first for y in second]
    if order:
        pairs = [(x, y) for x, y in pairs if x == y and x in order]
        if not pairs:
            return None
    return max(layer_space(tech, x, y) for x, y in pairs)


def _own_space(
    objects: Mapping[str, Object],
    order: Sequence[str],
    first: Footprint,
    second: Footprint,
) -> tuple[int, str]:
    """The space of its own (`Object.spaces`, by layer) that an object of
    ``objects`` among ``first`` and ``second`` keeps from the other, a
    shape, on the shape's layer, where an order of ``order``'s layers keeps
    them apart there; and what keeps it, for a reason: 0 where neither
    does."""
    for shape, other in ((first, second), (second, first)):
        if not shape.layer or other.layer or (order and shape.layer not in order):
            continue
        o = objects.get(other.owner)
        own = None if o is None else o.spaces.get(shape.layer)
        if own is not None:
            return own, f"{shape.layer} by {other.owner}'s own space"
    return 0, ""


def _unjoinable(
    tech: Tech, layer: str, metal: Rect, window: Rect, lane: tuple[int, int]
) -> bool:
    """Whether native ``metal`` of an access's net, above or below its
    ``window``, overlaps the access's ``lane`` across by less than its
    layer's least width: a landing that comes within the space of it could
    join it by no fill (``_native_notches``), so it keeps the space from it,
    as from another net's. A gate's head whose second row of contacts
    reaches down may stand so beside another head's landing."""
    if window.overlaps(metal) or not (metal.y1 <= window.y0 or metal.y0 >= window.y1):
        return False
    across = min(metal.x1, lane[1]) - max(metal.x0, lane[0])
    return 0 < across < tech.width(layer)


def least_length(
    tech: Tech,
    run: Segment,
    before: Sequence[Shape],
    after: Sequence[Shape],
    wide: int,
) -> int:
    """The least distance between the ends of the straight run that starts
    with ``run`` at which its metal meets its layer's minimum area: its
    wire, ``wide`` wide, with what its ends hold on its layer, ``before``
    and ``after`` about their points, the vias' pads above all, which are one
    conductor with it. Where the pads are longer or wider than the wire, that
    is less than the wire alone needs, so that the vias stand closer and
    their pads overlap; on the grid, and checked at every length from there
    to the wire's own, at which the wire alone suffices."""
    grid, need, layer = tech.grid, tech.area(run.layer), run.layer
    alone = max(grid, -(-need // wide) - wide)
    half = wide // 2
    start = [s.rect for s in before if s.layer == layer]
    end = [s.rect for s in after if s.layer == layer]

    def area(length: int) -> int:
        dx, dy = (length, 0) if run.horizontal else (0, length)
        wire = Rect(-half, -half, dx + half, dy + half)
        rects = [wire, *start, *(r.moved(dx, dy) for r in end)]
        # The rules' `_core` takes each rectangle in 64 bits: refused past
        # them, before it takes them.
        if not all(in_64_bits(v) for r in rects for v in (r.x0, r.y0, r.x1, r.y1)):
            raise LayoutError(
                f"run of {run.name}: its {layer} {length} nm long with its ends' "
                "pads, past the 64 bits in which the rules take a rectangle"
            )
        return union_area(rects)

    length = -(-alone // grid) * grid
    while length > grid and area(length - grid) >= need:
        length -= grid
    return min(alone, length)


def reach(
    constraints: Constraints, graph: Graph, reaching: Mapping[str, Junction]
) -> list[str]:
    """The objective draws each reaching end as near each counterpart as the
    other relations allow, along its segment: for a mirror image across an
    axis, as near the axis, so that the orders between it and what faces it
    (the other net's step, in a crossing) set where it ends. The distance is
    a variable at least the difference either way. Returns those variables,
    in the order of the graph's correspondences."""
    pulls: list[str] = []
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
                constraints.at_least_apart(
                    gap, one, two, reason, (end, other), source=c.name
                )
                constraints.objective[gap] = constraints.objective.get(gap, 0) + 1
                pulls.append(gap)
    return pulls
