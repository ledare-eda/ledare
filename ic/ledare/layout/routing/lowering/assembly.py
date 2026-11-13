"""One lowering (`assembly.lower`), the one solve's assembly: it reads its graph
(`reading`), states the graph's relations (`graph_footprints`), the techniques'
rows and the open choices' rows, solves them under the objective (`_decide`), and
realizes the solved geometry."""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import replace
from functools import partial
from typing import NamedTuple

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Snapshot
from ic.ledare.layout.routing.graph import AccessBound, Graph, Pin
from ic.ledare.layout.routing.lowering import graph_footprints, placing, proofs, reading
from ic.ledare.layout.routing.lowering.array_rule import check_clusters, selected
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.cuts import contact_cuts
from ic.ledare.layout.routing.lowering.graph_footprints import Assembled
from ic.ledare.layout.routing.lowering.graph_order import holder
from ic.ledare.layout.routing.lowering.keep_off import Gate, classifying, kept_off
from ic.ledare.layout.routing.lowering.metric import (
    Conflict,
    ConstraintError,
    UnspecifiedGeometry,
)
from ic.ledare.layout.routing.lowering.open_orders import Opened, opened_orders
from ic.ledare.layout.routing.lowering.placing import Footprint
from ic.ledare.layout.routing.lowering.proofs import holding, one_conductor
from ic.ledare.layout.routing.lowering.reading import Read, RowsHeld
from ic.ledare.layout.routing.lowering.realization import drawn_graph, filled
from ic.ledare.layout.routing.lowering.results import (
    Built,
    Clusters,
    Crossed,
    CutChoice,
    Decided,
    DrawnGraph,
    Dried,
    FirstPass,
    Relations,
    Unproven,
)
from ic.ledare.layout.routing.lowering.row_places import (
    discovered,
    frame_gaps_at,
    gaps_at,
    moves,
    rows_in_solve,
)
from ic.ledare.layout.routing.lowering.sides import NearPair, near_sides, side_choice
from ic.ledare.layout.routing.lowering.via_choices import way
from ic.ledare.layout.routing.lowering.via_rows import (
    Decision,
    choose_cuts,
    chosen_footprints,
    picked,
    site_picks,
)
from ic.ledare.layout.rows.native import NativeRows
from ic.ledare.layout.statements import Shielded
from ic.ledare.layout.tech import Tech


def _decide(
    constraints: Constraints,
    choices: Sequence[CutChoice],
    decision: Decision,
    spans: Sequence[tuple[str, Mapping[str, int]]],
    opened: Opened,
    order_preference: Mapping[str, int],
    order_ties: Sequence[str],
    row_ties: Sequence[str],
    placed: NativeRows | None,
    row_names: Sequence[str],
    free_rows: Sequence[str],
    rows_at: Mapping[str, int],
    discovered: tuple[Clusters, frozenset[Crossed]],
    dry: bool,
    drawing: bool,
    own_variables: Sequence[str] = (),
) -> dict[str, int]:
    """The option that the solve takes of each of ``choices``: where any
    choice, gap or order is open, or a decide pass has choices, of their
    every way (`every_way`), the solve under the objective's terms in
    their order (decisions/authored_routing.md, "The lowering's objective
    is lexicographic: ..."), which ends the decide pass, raising Decided
    (`_decided`), and fixes the rows where it put them in the single-cut
    pass (``dry``), with the variables of its own that place them
    (``own_variables``); else each choice's one option."""
    chosen: dict[str, int] = {
        c.name: next(iter(decision.options[c.name])) for c in choices
    }
    if not (decision.levels or spans or opened.choices or (choices and not drawing)):
        return chosen
    # The open choices first, by the objective's terms in their order,
    # each choice in the graph's order, each row from the bottom up.
    decided = constraints.decide(
        [*decision.levels, *spans],
        {**decision.preference, **order_preference},
        [*decision.ties, *order_ties, *row_ties],
    )
    for c in choices:
        chosen[c.name] = next(
            (
                k
                for k, (b, _) in decision.options[c.name].items()
                if decided.get(b, 0) > 0
            ),
            chosen[c.name],
        )
    if not dry:
        # The decide pass ends here: the draw pass draws on the rows where
        # it put them, which the lowering's caller places again where it
        # moved them, each choice as decided, the arrays' rule holding its
        # selection (`_lower_decided`, `passes.drawing`).
        raise _decided(
            chosen, decided, opened, placed, free_rows, rows_at, discovered, row_names
        )
    # The single-cut pass solves the rest with the rows fixed where they
    # stand.
    fixed = [*free_rows, *own_variables]
    why = "the row as the solve placed it"
    constraints.release(
        (),
        (),
        [
            *(("$zero", name, decided[name], why, ()) for name in fixed),
            *((name, "$zero", -decided[name], why, ()) for name in fixed),
        ],
    )
    return chosen


def _decided(
    chosen: Mapping[str, int],
    decided: Mapping[str, int],
    opened: Opened,
    placed: NativeRows | None,
    free_rows: Sequence[str],
    rows_at: Mapping[str, int],
    discovered: tuple[Clusters, frozenset[Crossed]],
    row_names: Sequence[str],
) -> Decided:
    """What a decide pass decided (`Decided`): ``chosen``, each choice's
    option; the offsets that ``decided``, its point, gives the rows and the
    frames whose variables are ``free_rows``; the gaps between the rows
    there, top to bottom, and between frames side by side, left to right,
    or None where it put every row and frame where it stands; the orders
    that it took of those that the picture leaves open; and what it found
    in the discovery problem (``discovered``): the vias that the arrays' rule
    holds apart, its selection, and the shapes that cross a matched band
    under equal coverage."""
    gaps: tuple[int, ...] | None = None
    apart: tuple[int, ...] = ()
    if placed is not None and free_rows:
        if placed.frames:
            found = frame_gaps_at(placed, decided)
            if found is not None:
                gaps, apart = found
        else:
            gaps = gaps_at(placed, row_names, rows_at, decided)
    return Decided(
        dict(chosen),
        {name: decided[name] for name in free_rows},
        gaps,
        opened.chosen(decided),
        apart,
        *discovered,
    )


class _Discovery(NamedTuple):
    """What a lowering states after the graph's relations and before its
    solve: the gates that the same metal holds its metal over, the
    conflict that rules it out, if any, and the crossings that the
    discovery found (`kept_off`); more than any distance of the solve
    (`placing.big`); and the rows' terms in the solve and what joins it
    after the discovery (`rows_in_solve`)."""

    gates: list[Gate]
    ruled_out: Conflict | None
    crossed: frozenset[Crossed]
    big: int
    spans: list[tuple[str, Mapping[str, int]]]
    row_ties: list[str]
    own_variables: list[str]
    later: Callable[[], None]


class _Orders(NamedTuple):
    """The clusters whose gaps the arrays' rule holds (`selected`), and
    the orders that a picture leaves open, as the solve takes them
    (`opened_orders`), with the objective's preferences and ties of their
    choices."""

    clustered: Clusters
    opened: Opened
    preference: dict[str, int]
    ties: list[str]


class _Solved(NamedTuple):
    """What the one solve decided: the option that it took of each choice,
    the coordinates, and the accesses' bounds that the drawing carries."""

    chosen: dict[str, int]
    coordinates: dict[str, int]
    access_bounds: list[AccessBound]


def _discovery(
    read: Read,
    held_rows: RowsHeld,
    assembled: Assembled,
    alike: Sequence[Sequence[int]],
    crossings: Collection[Crossed] | None,
    build_only: bool,
    dry: bool,
) -> _Discovery:
    """What a lowering states after the graph's relations (`_Discovery`);
    with ``build_only``, Built once its constraints are made."""
    snapshot = read.snapshot
    tech, graph, terminals, base_shapes = (
        read.tech,
        read.graph,
        read.terminals,
        read.base_shapes,
    )
    placed, rows_at, shape_rows, shape_frames, row_names, free_rows = (
        held_rows.placed,
        held_rows.rows_at,
        held_rows.shape_rows,
        held_rows.shape_frames,
        held_rows.row_names,
        held_rows.free_rows,
    )
    constraints, footprints, bounds = (
        assembled.constraints,
        assembled.footprints,
        assembled.bounds,
    )
    # The rows' gaps in the discovery problem, which the keep-off reads
    # (`discovered`); and the same metal over matched devices' gates: every
    # shape kept off their gates, on a side of each that the solve chooses.
    discovered(constraints, placed if free_rows else None, row_names, alike)
    gates, ruled_out, crossed = kept_off(
        snapshot,
        graph,
        constraints,
        footprints,
        base_shapes,
        shape_rows,
        shape_frames,
        rows_at,
        classifying(graph, crossings, row_names, free_rows),
        tech=tech,
    )
    if build_only:
        raise Built((constraints, len(constraints.added), bounds), crossed)
    # The rows' span, the least after the fewest single cuts, then each row
    # from the bottom up, and the statements' bounds held after the
    # discovery (`rows_in_solve`), after the relations that the room reads
    # (`Built`), as the room states them itself.
    big = placing.big([*base_shapes, *terminals.values()])
    spans, row_ties, own_variables, later = rows_in_solve(
        constraints, tech, placed if free_rows else None, row_names, alike, big, dry
    )
    return _Discovery(
        gates, ruled_out, crossed, big, spans, row_ties, own_variables, later
    )


def _orders_opened(
    read: Read,
    assembled: Assembled,
    discovery: _Discovery,
    clustered: Clusters | None,
    choices: Sequence[CutChoice],
    relations: Relations | None,
    dry: bool,
) -> _Orders:
    """The clusters that the arrays' rule holds, ``clustered``, else the
    decide pass's selection (`selected`), but in the single-cut pass; and
    the orders that the picture leaves open, ``relations`` (`_Orders`)."""
    snapshot = read.snapshot
    graph, terminals, continued, places, objects, base_shapes, spaced = (
        read.graph,
        read.terminals,
        read.continued,
        read.places,
        read.objects,
        read.base_shapes,
        read.spaced,
    )
    constraints, footprints, order_spaces, stated_held, moving = (
        assembled.constraints,
        assembled.footprints,
        assembled.order_spaces,
        assembled.stated_held,
        assembled.moving,
    )
    kind_pads, big = assembled.pad_sets.kind_pads, discovery.big
    if clustered is None and not dry:
        # The cuts drawn before the routing take part, where they move with
        # their rows and frames, by the objects that hold them.
        before = [
            (moving(holder(objects, s.rect, places), s), s)
            for s in base_shapes
            if read.tech.is_cut(s.layer)
        ]
        order_spaces = selected(
            constraints, graph, order_spaces, stated_held, footprints, choices, before
        )
    clustered = order_spaces.clustered
    # The orders that the picture leaves open (``relations``), stated or
    # chosen in the solve with the cuts and the gaps, stated before the
    # accesses' bounds, whose proofs read them, as the draw pass's graph
    # states them; the pass that decides nothing states those that it
    # needn't choose (decisions/authored_routing.md, "A picture's
    # layout completes its orders in the lowering's solve").
    opened = Opened()
    order_preference: dict[str, int] = {}
    order_ties: list[str] = []
    if relations is not None:
        opened, order_preference, order_ties = opened_orders(
            snapshot,
            graph,
            constraints,
            footprints,
            base_shapes,
            assembled.joints,
            objects,
            places,
            moving,
            kind_pads,
            spaced,
            clustered,
            terminals,
            continued,
            relations,
            order_spaces,
            read.runs,
            big,
            dry,
            tech=read.tech,
        )
    return _Orders(clustered, opened, order_preference, order_ties)


def _bounds_by_option(assembled: Assembled) -> list[AccessBound]:
    """The accesses' bounds, stated, and of each access whose cuts the
    solve chooses, by option (`site_picks`), as rows of the option, an
    option that native metal in its lane obstructs ruled out; the bounds
    that the drawing carries, of each access's first option."""
    constraints, option_rows, access_choice, bounds = (
        assembled.constraints,
        assembled.option_rows,
        assembled.access_choice,
        assembled.bounds,
    )
    caps_of = assembled.pad_sets.caps_of
    access_edges, access_bounds = bounds(constraints)
    for edge in access_edges:
        constraints.add(*edge)
    for name, found in access_choice.items():
        for i, pick in enumerate(site_picks(found, name, kept=True)):
            try:
                edges_k, bounds_k = bounds(
                    constraints, partial(picked, caps_of, pick), name
                )
            except UnspecifiedGeometry as obstructed:
                # Native metal in the option's lane rules it out.
                option_rows.drop(pick, str(obstructed))
                continue
            option_rows.of(pick).extend(edges_k)
            if i == 0:
                access_bounds += bounds_k
    return access_bounds


def _near_pairs(
    read: Read,
    assembled: Assembled,
    choices: Sequence[CutChoice],
    clustered: Clusters,
) -> list[NearPair]:
    """The pads of the vias of ``choices`` that a room brings near other
    shapes (`near_sides`), in the graph's order."""
    snapshot = read.snapshot
    tech, graph, terminals, continued, places, objects, base_shapes, spaced = (
        read.tech,
        read.graph,
        read.terminals,
        read.continued,
        read.places,
        read.objects,
        read.base_shapes,
        read.spaced,
    )
    constraints, footprints, moving = (
        assembled.constraints,
        assembled.footprints,
        assembled.moving,
    )
    kind_pads = assembled.pad_sets.kind_pads
    if not choices:
        return []
    # The graph's pins' sources, which the proof reads.
    sources = {n.name: n.source for n in graph.nodes if isinstance(n, Pin)}
    # The shapes drawn before the routing, each joining what stands at its
    # pins, as the proof reads them (`native_joints`).
    near_pairs = near_sides(
        tech,
        constraints,
        footprints,
        [
            (replace(moving(holder(objects, s.rect, places), s), joins=j), s)
            for s, j in zip(base_shapes, assembled.joints, strict=True)
        ],
        kind_pads,
        spaced,
        clustered,
        partial(one_conductor, continued=continued, sources=sources),
        holding(snapshot, graph, terminals, sources, continued),
    )
    # In the graph's order: by the pad's via, its layer, and the shape
    # that it comes near.
    near_pairs.sort(
        key=lambda pair: (
            places.of(pair.via),
            places.layer(pair.layer),
            () if pair.other is None else places.shape(pair.other, pair.base),
        )
    )
    return near_pairs


def _solved(
    read: Read,
    held_rows: RowsHeld,
    assembled: Assembled,
    discovery: _Discovery,
    orders: _Orders,
    choices: Sequence[CutChoice],
    dry: bool,
    drawing: bool,
) -> _Solved:
    """The one solve: the accesses' bounds (`_bounds_by_option`), the
    choices as rows of the solve, the vias' rooms and the pads' sides
    (`choose_cuts`), and the solve under the objective (`_decide`); in the
    draw pass, the pads near other shapes on the sides that the graph's
    order takes first."""
    graph = read.graph
    placed, rows_at, row_names, free_rows = (
        held_rows.placed,
        held_rows.rows_at,
        held_rows.row_names,
        held_rows.free_rows,
    )
    constraints, option_rows, edge_vars = (
        assembled.constraints,
        assembled.option_rows,
        assembled.pad_sets.edge_vars,
    )
    crossed, big, spans, row_ties, own_variables, later = (
        discovery.crossed,
        discovery.big,
        discovery.spans,
        discovery.row_ties,
        discovery.own_variables,
        discovery.later,
    )
    clustered, opened, order_preference, order_ties = orders
    # The gaps' bounds that statements give, so that a pinned gap proves
    # no pair apart that the solve takes an order for with it open.
    later()
    access_bounds = _bounds_by_option(assembled)
    near_pairs = _near_pairs(read, assembled, choices, clustered)
    decision = choose_cuts(
        constraints,
        graph,
        choices,
        option_rows,
        edge_vars,
        [] if drawing else near_pairs,
        big,
    )
    chosen = _decide(
        constraints,
        choices,
        decision,
        spans,
        opened,
        order_preference,
        order_ties,
        row_ties,
        placed,
        row_names,
        free_rows,
        rows_at,
        (clustered, crossed),
        dry,
        drawing,
        own_variables,
    )
    if drawing:
        # The draw pass: each pad that its chosen way brings near another
        # shape on the side of it that the graph's order takes first,
        # left, right, below, above, before the coordinates, with the
        # rows, the cuts and the orders as decided; so that the same
        # choices stated draw the same.
        group_of = {v: c for c in choices for v, _ in c.members}
        side_ties: list[str] = []
        for i, pair in enumerate(near_pairs):
            c = group_of[pair.via]
            if way(c.options[chosen[c.name]]) in pair.ways:
                side_ties += side_choice(constraints, f"side.{i}", pair, big)[:0:-1]
        constraints.ties[:0] = side_ties
    coordinates = constraints.settle(constraints.solve())
    return _Solved(chosen, coordinates, access_bounds)


def _chosen_pads(
    read: Read,
    assembled: Assembled,
    choices: Sequence[CutChoice],
    chosen: Mapping[str, int],
) -> None:
    """The footprints and the pads at each node (``caps``) of the vias of
    ``choices`` as ``chosen`` draws them."""
    alias, layers, footprints = read.alias, read.layers, assembled.footprints
    caps, chosen_of, option_pads, choice_ids, choice_at = (
        assembled.pad_sets.caps,
        assembled.pad_sets.chosen_of,
        assembled.pad_sets.option_pads,
        assembled.pad_sets.choice_ids,
        assembled.pad_sets.choice_at,
    )
    if choices:
        # The chosen pads, about their points, as a via of those cuts
        # draws them, for what follows the solve: its realization and the
        # separation proof.
        footprints[:] = chosen_footprints(
            footprints, chosen_of, chosen, option_pads, alias
        )
        for node, vias in choice_at.items():
            caps[node] = [
                *(s for s in caps[node] if id(s) not in choice_ids),
                *(
                    s
                    for v in vias
                    for s in option_pads[v][chosen[chosen_of[v][0].name]]
                    if node == v or s.layer in layers[node]
                ),
            ]


def _moved_with_rows(
    read: Read,
    held_rows: RowsHeld,
    coordinates: Mapping[str, int],
    dry: bool,
) -> tuple[tuple[Shape, ...], dict[str, Shape], Mapping[str, Rect]]:
    """``read``'s shapes drawn before the routing, its pins and its
    objects, as the single-cut pass moves them with the rows."""
    base_shapes, terminals, objects = read.base_shapes, read.terminals, read.objects
    rows_at, free_rows = held_rows.rows_at, held_rows.free_rows
    shape_rows, shape_frames, pin_rows, pin_frames, object_rows, object_frames = (
        held_rows.shape_rows,
        held_rows.shape_frames,
        held_rows.pin_rows,
        held_rows.pin_frames,
        held_rows.object_rows,
        held_rows.object_frames,
    )
    if dry and free_rows:
        # The single-cut pass draws nothing: what stands on the rows
        # moves with them, as its relations move it, rather than the
        # rows placed again, which a layout that draws before its
        # routing refuses, and which pins its gaps for that.
        moved = {n: coordinates[n] - rows_at[n] for n in free_rows}
        by_shape = moves(moved, shape_frames, shape_rows)
        by_pin = moves(moved, pin_frames, pin_rows)
        by_object = moves(moved, object_frames, object_rows)
        base_shapes = tuple(
            replace(s, rect=s.rect.moved(*by_shape(s))) for s in base_shapes
        )
        terminals = {
            n: replace(t, rect=t.rect.moved(*by_pin(n))) for n, t in terminals.items()
        }
        objects = {n: box.moved(*by_object(n)) for n, box in objects.items()}
    return base_shapes, terminals, objects


def _drawn_at(
    coordinates: Mapping[str, int],
    drawn_at: dict[int, tuple[Footprint, Shape]],
    f: Footprint,
) -> Shape:
    """``f`` as drawn at ``coordinates``, held in ``drawn_at`` by its
    identity, with ``f``."""
    found = drawn_at.get(id(f))
    if found is None:
        found = drawn_at[id(f)] = (f, f.shape(coordinates))
    return found[1]


def _filled_and_proven(
    read: Read,
    assembled: Assembled,
    base_shapes: tuple[Shape, ...],
    terminals: Mapping[str, Shape],
    objects: Mapping[str, Rect],
    coordinates: Mapping[str, int],
    clustered: Clusters,
    at: Callable[[Footprint], Shape],
    dry: bool,
) -> None:
    """The fills appended to the footprints (`filled`) and the proof
    (`proofs.lacks`): Unproven where it lacks a separation, but in the
    single-cut pass, which raises Dried with what it would draw."""
    snapshot = read.snapshot
    graph, nodes, alias, nets, runs, tracks, continued, places, spaced = (
        read.graph,
        read.nodes,
        read.alias,
        read.nets,
        read.runs,
        read.tracks,
        read.continued,
        read.places,
        read.spaced,
    )
    constraints, footprints, caps = (
        assembled.constraints,
        assembled.footprints,
        assembled.pad_sets.caps,
    )
    one = filled(
        snapshot,
        graph,
        nodes,
        alias,
        terminals,
        caps,
        runs,
        tracks,
        continued,
        base_shapes,
        assembled.joints,
        footprints,
        coordinates,
        at,
        tech=read.tech,
    )
    # Every separation that the proof lacks: an error, the first named in
    # full. The shapes drawn before the routing join what stands at their
    # pins, as the fills read them: the routing's own footprints there,
    # before any fill (`native_joints`).
    lacks, pairs = proofs.lacks(
        snapshot,
        constraints,
        coordinates,
        footprints,
        base_shapes,
        assembled.joints,
        objects,
        places,
        spaced,
        clustered,
        at,
        one,
        tech=read.tech,
    )
    if lacks and not dry:
        others = pairs - 1
        more = (
            f" ({others} more {'pair lacks' if others == 1 else 'pairs lack'} one too)"
            if others
            else ""
        )
        raise Unproven(lacks[0][1] + more, [lack for lack, _ in lacks])
    if dry:
        raise Dried(
            FirstPass(
                points={
                    name: (coordinates[name + ".x"], coordinates[name + ".y"])
                    for name in nodes
                    if name + ".x" in coordinates and name + ".y" in coordinates
                },
                drawn=tuple((f.owner, at(f)) for f in footprints),
                base=tuple(base_shapes),
                nets=dict(nets),
                terminals=dict(terminals),
            )
        )


def _realized(
    read: Read,
    held_rows: RowsHeld,
    assembled: Assembled,
    discovery: _Discovery,
    orders: _Orders,
    solved: _Solved,
    choices: Sequence[CutChoice],
    dry: bool,
) -> DrawnGraph:
    """The realization from the solved geometry: the chosen pads
    (`_chosen_pads`), what the single-cut pass moves (`_moved_with_rows`), the fills
    and the proof (`_filled_and_proven`), the cuts (`contact_cuts`) and what it draws
    (`drawn_graph`)."""
    snapshot = read.snapshot
    tech, graph, nodes, nets, runs, boundaries, continued, kept = (
        read.tech,
        read.graph,
        read.nodes,
        read.nets,
        read.runs,
        read.boundaries,
        read.continued,
        read.kept,
    )
    constraints, footprints, local_segments, around = (
        assembled.constraints,
        assembled.footprints,
        assembled.local_segments,
        assembled.around,
    )
    chosen_of, rows_at, gates = (
        assembled.pad_sets.chosen_of,
        held_rows.rows_at,
        discovery.gates,
    )
    clustered, opened = orders.clustered, orders.opened
    chosen, coordinates, access_bounds = solved
    _chosen_pads(read, assembled, choices, chosen)
    base_shapes, terminals, objects = _moved_with_rows(
        read, held_rows, coordinates, dry
    )
    # Each footprint as drawn at the chosen coordinates, once: the fills and
    # the pairs below ask each of them hundreds of times on a large picture.
    # By identity, each held with its shape, so that no other footprint
    # takes its identity while the cache lives: a fill or a cut made and
    # dropped would otherwise leave its shape to the next made where it
    # stood, and the drawing would follow how memory is reused.
    at = partial(_drawn_at, coordinates, {})
    _filled_and_proven(
        read,
        assembled,
        base_shapes,
        terminals,
        objects,
        coordinates,
        clustered,
        at,
        dry,
    )
    # A via's first cut is as many cuts as fit within the shapes of its
    # net that it lands on, now that they are where they are drawn.
    footprints = contact_cuts(
        tech,
        graph,
        nets,
        footprints,
        base_shapes,
        at,
        around,
        read.spaced,
        [s for s in snapshot.stated if isinstance(s, Shielded)],
    )
    check_clusters(
        tech,
        [(f.owner, at(f)) for f in footprints if tech.is_cut(f.layer)],
        [shape for shape in base_shapes if tech.is_cut(shape.layer)],
    )
    return drawn_graph(
        snapshot,
        graph,
        nodes,
        terminals,
        runs,
        local_segments,
        boundaries,
        continued,
        base_shapes,
        footprints,
        coordinates,
        rows_at,
        gates,
        constraints,
        access_bounds,
        opened,
        kept,
        choices,
        chosen,
        chosen_of,
        tech=tech,
    )


def lower(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    build_only: bool = False,
    dry: bool = False,
    clustered: Clusters | None = None,
    crossings: Collection[Crossed] | None = None,
    choices: Sequence[CutChoice] = (),
    free_gaps: bool = False,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
    drawing: bool = False,
    tech: Tech,
) -> DrawnGraph:
    """One lowering of ``lower``'s, on ``snapshot``, by the rules ``tech``,
    the request's own, which its entry builds from the snapshot's PDK
    descriptor (``passes.first``): with
    ``build_only``, it raises Built with its constraints once it has made
    them, but for the accesses' bounds, rather than solve them, which the
    room of a failed lowering reads (``passes.room_of``); a ConstraintError
    that it raises after that carries what the room's request reads of it,
    the orders that it stated of those that a picture leaves open and the
    crossings that its discovery found (``orders``, ``crossings``). The vias
    of ``choices`` take the cuts that the solve chooses for them among each
    choice's options (`choose_cuts`), their pads' edges variables of the
    solve where the options' pads differ, kept apart from what they may
    come near by a side that the solve chooses (`near_sides`); every other
    via is one cut, as ``contact_cuts`` fills it after the solve. With
    ``free_gaps``, the gaps between native rows that the layout lets widen
    are variables of the solve, each at least as placed, the rows' span the
    least after the fewest single cuts, each set of ``alike`` held equal
    (`free_rows`). Where a choice has more than one option, or the rows'
    gaps are free, the lowering is a decide pass: it raises Decided once the
    solve has decided them, rather than draw, for the draw pass to draw on
    the rows placed again there with every choice as decided
    (`_lower_decided`, `passes.drawing`). With ``dry`` every gap between the
    rows is free, the pinned too, the rows' shapes, pins and objects moved
    with them in its relations rather than placed again, and it raises Dried
    once it has solved and placed the cuts, rather than draw them, with what
    it would draw (`FirstPass`), whether or not its proof lacks a
    separation: what counts is the proof of the pass that draws, as no
    layout stands where that pass places it. The orders and the separation
    proof keep the gaps that the arrays' rule holds between the vias of
    ``clustered``, else of the decide pass's selection (`selected`), but in
    the single-cut pass; the drawing refuses cuts that the decks would read
    as an array that it doesn't hold (`check_clusters`)."""
    read = reading.read(
        snapshot, graph, pins, objects, object_layers, object_spaces, tech=tech
    )
    held_rows = reading.rows_held(snapshot, read.graph, pins, read.objects, free_gaps)
    assembled = graph_footprints.assembled(
        read, held_rows, pins, choices, clustered, relations
    )
    discovery = _discovery(
        read, held_rows, assembled, alike, crossings, build_only, dry
    )
    opened = Opened()
    # The one solve, as decisions/authored_routing.md's contract reads: the
    # candidates of its choices, the orders that the picture leaves open
    # (`opened_orders`) and the pads that a room brings near other shapes
    # (`near_sides`); the choices as rows of the solve, the vias' rooms and
    # the pads' sides (`choose_cuts`); the solve under the objective
    # (`_decide`); and the realization from the solved geometry, the fills
    # (`filled`), the proof (`lacks`), the cuts (`contact_cuts`) and what
    # it draws (`drawn_graph`).
    try:
        if discovery.ruled_out is not None:
            raise ConstraintError.of(discovery.ruled_out)
        orders = _orders_opened(
            read, assembled, discovery, clustered, choices, relations, dry
        )
        opened = orders.opened
        solved = _solved(
            read, held_rows, assembled, discovery, orders, choices, dry, drawing
        )
        return _realized(
            read, held_rows, assembled, discovery, orders, solved, choices, dry
        )
    except ConstraintError as error:
        # What the room's request reads of the failed lowering
        # (``passes.room_of``): the orders that it stated of those that a
        # picture leaves open, and the crossings that its discovery found,
        # with which the room's constraints are built again.
        error.orders = error.orders or opened.stated
        error.crossings = (
            discovery.crossed if crossings is None else frozenset(crossings)
        )
        raise
