"""What one lowering reads of its graph on its request (`Read`): the graph
checked against it and widened, what follows from the graph, and the pins whose
native metal meets their layer's area; and what moves with the request's native
rows (`RowsHeld`)."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from typing import NamedTuple

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import (
    Boundary,
    Graph,
    Junction,
    Node,
    Pin,
    Segment,
    Via,
)
from ic.ledare.layout.routing.lowering import graph_order, graph_rows, row_places
from ic.ledare.layout.routing.lowering.graph_order import Places
from ic.ledare.layout.routing.lowering.graph_rows import Track, straight_runs
from ic.ledare.layout.routing.lowering.placing import um
from ic.ledare.layout.routing.lowering.proofs import checked
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.lowering.row_places import anchored
from ic.ledare.layout.routing.lowering.rows import Rows
from ic.ledare.layout.routing.lowering.spacings import (
    Asked,
    check_spacings,
    spaces_asked,
)
from ic.ledare.layout.routing.lowering.widths import widths
from ic.ledare.layout.statements import LeastSpaces, Spaced
from ic.ledare.layout.tech import Tech


class Read(NamedTuple):
    """What one lowering reads of its graph: its request, the graph
    checked against it (`checked`), each segment that a width sizes as
    wide (`widths`), with its objects; and what follows from it: the graph's
    order (`graph_order.places`), what is drawn before the routing, the
    segments that widths size and why each shape is as wide as it is, the
    straight runs and the landings' tracks, the vias whose pads a segment or
    a track joins (`graph_rows.joined`), the rails' pins, the segments
    that meet each point, the pins and pads whose native metal meets its
    layer's area, the spacings for ``finish`` and the spaces that they
    ask."""

    request: Request
    tech: Tech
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
    places: Places
    objects: Mapping[str, Rect]
    object_layers: Mapping[str, Sequence[str]]
    object_spaces: Mapping[str, Mapping[str, int]]
    base_shapes: tuple[Shape, ...]
    stated: frozenset[str]
    widened_by: dict[str, str]
    runs: tuple[tuple[Segment, ...], ...]
    tracks: dict[str, Track]
    joined: dict[frozenset[str], frozenset[str]]
    rails: set[str]
    incident: dict[str, list[Segment]]
    native_area: set[tuple[str, str]]
    kept: list[Spaced]
    spaced: Asked


class RowsHeld(NamedTuple):
    """What moves with a lowering's native rows (`anchored`): the rows as
    placed; each row's and frame's offset, by its variable; the variable of
    the row and of the frame of each pin, each object and each shape drawn
    before the routing; and the rows' offsets' variables, top to bottom,
    with those that the solve decides (`row_places.free_rows`)."""

    placed: Rows | None
    rows_at: dict[str, int]
    pin_rows: dict[str, str]
    object_rows: dict[str, str]
    pin_frames: dict[str, str]
    object_frames: dict[str, str]
    shape_rows: dict[Shape, str]
    shape_frames: dict[Shape, str]
    row_names: list[str]
    free_rows: list[str]


def _native_area(
    tech: Tech,
    graph: Graph,
    terminals: Mapping[str, Shape],
    base_shapes: Sequence[Shape],
) -> set[tuple[str, str]]:
    """The pins of ``graph`` whose native metal meets their layer's area,
    each with its layer, of those that ask for it (``native_area``); a
    LayoutError where a pin needs it and none does."""
    native_area: set[tuple[str, str]] = set()
    # What is drawn before the routing, by net and layer.
    drawn_on: dict[tuple[str, str], list[Shape]] = {}
    for shape in base_shapes:
        drawn_on.setdefault((shape.net, shape.layer), []).append(shape)
    for n in graph.nodes:
        if isinstance(n, Pin) and n.native_area:
            terminal = terminals[n.name]
            qualified = any(
                s.rect.contains(terminal.rect) and s.rect.area >= tech.area(s.layer)
                for s in drawn_on.get((terminal.net, terminal.layer), ())
            )
            if not qualified and n.native_area is True:
                raise LayoutError(
                    f"{n.name}: native area needs a containing same-net metal rectangle meeting minimum area"
                )
            if qualified:
                native_area.add((n.name, terminal.layer))
    return native_area


def read(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    *,
    tech: Tech,
) -> Read:
    """What one lowering reads of ``graph`` on ``request`` (`Read`); a
    LayoutError where it doesn't hold together, or a pin's native area
    isn't met where it asks for it."""
    objects = objects or {}
    places = graph_order.places(request, graph, tech=tech)
    object_layers = object_layers or {}
    object_spaces = object_spaces or {}
    (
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
    ) = checked(request, graph, pins, objects, object_layers, object_spaces, tech=tech)
    base_shapes = tuple(request.placed.shapes)
    graph, stated, widened_by = widths(
        request, graph, nets, pins, base_shapes, tech=tech
    )
    runs = straight_runs(graph.segments, alias)
    tracks = graph_rows.tracks(landings, runs, alias)
    joined = graph_rows.joined(nodes, graph.segments, tracks)
    rail_names = (
        {r.rail.name for r in request.placed.native_rows.rows if r.rail}
        if request.placed.native_rows is not None
        else set()
    )
    rails = {
        name
        for name, n in nodes.items()
        if isinstance(n, Pin) and n.source in rail_names
    }
    # The segments that meet each point, by its alias, in the graph's order.
    incident: dict[str, list[Segment]] = {}
    for segment in graph.segments:
        for end in dict.fromkeys((alias[segment.start], alias[segment.end])):
            incident.setdefault(end, []).append(segment)
    if graph.widths and request.placed.native_rows is not None:
        # How tall each rail is, which a conflict between wide wires and a
        # rail says, as the rail's height is native placement's.
        for r in request.placed.native_rows.rows:
            if r.rail is not None:
                widened_by[r.rail.obstacle] = f"{um(r.rail.shape.rect.height)} um tall"
    kept = check_spacings(request, graph, nets, pins, base_shapes, tech=tech)
    spaced = spaces_asked(
        tech,
        graph.spacings,
        [s for s in request.stated if isinstance(s, LeastSpaces)],
    )
    native_area = _native_area(tech, graph, terminals, base_shapes)
    return Read(
        request,
        tech,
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
        places,
        objects,
        object_layers,
        object_spaces,
        base_shapes,
        stated,
        widened_by,
        runs,
        tracks,
        joined,
        rails,
        incident,
        native_area,
        kept,
        spaced,
    )


def rows_held(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect],
    free_gaps: bool,
) -> RowsHeld:
    """What moves with ``request``'s native rows, and the rows whose
    offsets the solve decides (`RowsHeld`)."""
    # What moves with each native row, from the variable of its offset
    # ($row.<name>), pinned where the row is placed: so that a lowering that
    # can't hold can ask how far apart the rows would have to be (_room);
    # and across, where frames stand side by side, with its frame's
    # ($frame.<name>), likewise.
    placed = request.placed.native_rows
    rows_at, pin_rows, object_rows, pin_frames, object_frames = anchored(
        placed, graph, pins, objects
    )
    shape_rows = {s: "$row." + r for s, r in placed.owners.items()} if placed else {}
    shape_frames = row_places.shape_frames(placed)
    # The rows whose offsets the solve decides, in the single-cut and the
    # decide passes, whatever the layout pins: each but the bottom row, as
    # the room frees them.
    row_names, free_rows = row_places.free_rows(placed, free_gaps)
    return RowsHeld(
        placed,
        rows_at,
        pin_rows,
        object_rows,
        pin_frames,
        object_frames,
        shape_rows,
        shape_frames,
        row_names,
        free_rows,
    )
