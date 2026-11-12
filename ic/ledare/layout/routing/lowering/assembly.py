"""One lowering (`assembly.lower`), the one solve's assembly: it states the
graph's relations, the techniques' rows and the open choices' rows, solves them
under the objective (`_decide`), and realizes the solved geometry."""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import replace
from functools import partial
from itertools import chain

from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import LayoutError, Snapshot
from ic.ledare.layout.routing.graph import Graph, Pin, Segment, Via
from ic.ledare.layout.routing.lowering import (
    graph_order,
    graph_rows,
    placing,
    proofs,
    row_places,
)
from ic.ledare.layout.routing.lowering.array_rule import check_clusters, selected
from ic.ledare.layout.routing.lowering.constraints import Constraints, Difference
from ic.ledare.layout.routing.lowering.cuts import contact_cuts, matched_vias
from ic.ledare.layout.routing.lowering.graph_order import holder
from ic.ledare.layout.routing.lowering.graph_rows import (
    Lanes,
    OrderSpaces,
    anchors,
    correspondences,
    edges,
    graph_orders,
    reach,
    straight_runs,
    unstacked,
)
from ic.ledare.layout.routing.lowering.keep_off import classifying, kept_off
from ic.ledare.layout.routing.lowering.metric import (
    ConstraintError,
    UnspecifiedGeometry,
)
from ic.ledare.layout.routing.lowering.open_orders import (
    Opened,
    held_orders,
    opened_orders,
)
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint, um
from ic.ledare.layout.routing.lowering.proofs import checked, holding, one_conductor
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
    Made,
    Relations,
    Unproven,
)
from ic.ledare.layout.routing.lowering.row_places import (
    anchored,
    discovered,
    frame_gaps_at,
    gaps_at,
    moves,
    rows_in_solve,
)
from ic.ledare.layout.routing.lowering.sides import near_sides, side_choice
from ic.ledare.layout.routing.lowering.spacings import check_spacings, spaces_asked
from ic.ledare.layout.routing.lowering.via_choices import axes_of, way
from ic.ledare.layout.routing.lowering.via_rows import (
    Decision,
    OptionRows,
    choice_footprints,
    choose_cuts,
    chosen_footprints,
    edge_bounds,
    free_groups,
    free_picks,
    picked,
    pin_windows,
    site_picks,
    two_cuts,
    within_two,
)
from ic.ledare.layout.routing.lowering.widths import arrays, named, widths
from ic.ledare.layout.rows.native import NativeRows
from ic.ledare.layout.techniques import LeastSpaces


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
        # The decide pass ends here: the lowering draws on the rows placed
        # again where it put them, each choice as decided, the arrays' rule
        # holding its selection (`_lower_decided`).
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
) -> DrawnGraph:
    """One lowering of ``lower``'s, on ``snapshot``: with
    ``build_only``, it raises Built with its constraints once it has made
    them, but for the accesses' bounds, rather than solve them; a
    ConstraintError that it raises after that carries them (``made``), for
    the room that reads a failed lowering's constraints. The vias of
    ``choices`` take the cuts that the solve chooses for them among each
    choice's options (`choose_cuts`), their pads' edges variables of the
    solve where the options' pads differ, kept apart from what they may
    come near by a side that the solve chooses (`near_sides`); every other
    via is one cut, as ``contact_cuts`` fills it after the solve. With
    ``free_gaps``, the gaps between native rows that the layout lets widen
    are variables of the solve, each at least as placed, the rows' span the
    least after the fewest single cuts, each set of ``alike`` held equal
    (`free_rows`). Where a choice has more than one option, or the rows'
    gaps are free, the lowering is a decide pass: it raises Decided once the
    solve has decided them, rather than draw, for its caller to draw on the
    rows placed again there with every choice as decided
    (`_lower_decided`). With ``dry`` every gap between the rows is free,
    the pinned too, the rows' shapes, pins and objects moved with them in
    its relations rather than placed again, and it raises Dried once it has
    solved and placed the cuts, rather than draw them, with what it would
    draw (`FirstPass`) and its constraints on the rows as given, whether
    or not its proof lacks a separation: what counts is the proof of the
    pass that draws, as no layout stands where that pass places it. The
    orders and the separation proof keep the gaps that the arrays' rule
    holds between the vias of ``clustered``, else of the decide pass's
    selection (`selected`), but in the single-cut pass; the drawing
    refuses cuts that the decks would read as an array that it doesn't
    hold (`check_clusters`)."""
    tech = snapshot.tech
    objects = objects or {}
    places = graph_order.places(snapshot, graph)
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
    ) = checked(snapshot, graph, pins, objects, object_layers, object_spaces)
    base_shapes = tuple(snapshot.shapes)
    graph, stated, widened_by = widths(snapshot, graph, nets, pins, base_shapes)
    runs = straight_runs(graph.segments, alias)
    tracks = graph_rows.tracks(landings, runs, alias)
    rail_names = (
        {r.rail.name for r in snapshot.native_rows.rows if r.rail}
        if snapshot.native_rows is not None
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
    if graph.widths and snapshot.native_rows is not None:
        # How tall each rail is, which a conflict between wide wires and a
        # rail says, as the rail's height is native placement's.
        for r in snapshot.native_rows.rows:
            if r.rail is not None:
                widened_by[r.rail.obstacle] = f"{um(r.rail.shape.rect.height)} um tall"
    native_area: set[tuple[str, str]] = set()
    kept = check_spacings(snapshot, graph, nets, pins, base_shapes)
    spaced = spaces_asked(
        tech,
        graph.spacings,
        [s for s in snapshot.stated if isinstance(s, LeastSpaces)],
    )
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
    # What moves with each native row, from the variable of its offset
    # ($row.<name>), pinned where the row is placed: so that a lowering that
    # can't hold can ask how far apart the rows would have to be (_room);
    # and across, where frames stand side by side, with its frame's
    # ($frame.<name>), likewise.
    placed = snapshot.native_rows
    rows_at, pin_rows, object_rows, pin_frames, object_frames = anchored(
        placed, graph, pins, objects
    )
    shape_rows = {s: "$row." + r for s, r in placed.owners.items()} if placed else {}
    shape_frames = row_places.shape_frames(placed)
    # The rows whose offsets the solve decides, in the single-cut and the
    # decide passes, whatever the layout pins: each but the bottom row, as
    # the room frees them.
    row_names, free_rows = row_places.free_rows(placed, free_gaps)
    constraints = Constraints(
        tech.grid, {k: v for k, v in rows_at.items() if k not in free_rows}
    )
    # Ties in the metric solve's objective go by the graph's order, which a
    # picture gives in reading order and authored code as it adds things:
    # the same whatever the objects are called.
    constraints.ties = [f"{n.name}.{axis}" for n in graph.nodes for axis in "xy"]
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
    # The first vias above a matched device's metal, a strap, a head or a
    # resistor's terminal (`NativeRows.matched`): an access's landing on it,
    # or a via at its pin. Their first cut's pads enclose it as the PDK asks
    # for a matched device's cuts (GF180MCU's Vn.3iii and Vn.4iii), and so
    # do the cuts that ``contact_cuts`` fills there.
    around, within = matched_vias(snapshot, graph, nodes, pins)
    # The metals that each net's width leaves out (layers=), where its vias'
    # pads stay those of one cut.
    left_out = {
        net: frozenset(tech.metals[1:]) - set(w.layers)
        for w in graph.widths
        if w.layers
        for net in w.nets
    }
    # The vias whose cuts the solve chooses, each with its choice and the
    # cuts of its stack that the choice covers; each such via's pads by
    # option, its one cut's whatever its options, and the squares within
    # its pin that its first cut keeps by option (`within_two`); its
    # footprints, of edges that the solve places where the options differ,
    # and those edges; what of `caps` its options' pads are, at each node
    # that holds them; and each choice's options' differences, which
    # `choose_cuts` states.
    chosen_of = {v: (c, cuts) for c in choices for v, cuts in c.members}
    option_pads: dict[str, list[list[Shape]]] = {}
    kind_pads: dict[str, dict[str | None, list[Shape]]] = {}
    option_within: dict[str, list[Rect | None]] = {}
    choice_fps: dict[str, list[Footprint]] = {}
    edge_vars: dict[str, list[str]] = {}
    choice_ids: set[int] = set()
    choice_at: dict[str, list[str]] = {}
    option_rows = OptionRows({c.name: [[] for _ in c.options] for c in choices})
    for n in graph.nodes:
        if isinstance(n, Via):
            # Incident runs meet area directly or through checked native metal.
            # Pads need enclosure, not another independent area rectangle.
            landed = set(layers[n.at]) if n.at in terminals else set()
            if n.on is not None:
                landed.add(n.bottom)  # the track's metal, which meets area
            landed.update(s.layer for s in incident.get(alias[n.name], ()))
            sized = sized_landings.get(n.name)
            if sized is not None:
                landed.discard(sized)
            regions = arrays(
                tech,
                n,
                incident.get(alias[n.name], []),
                stated,
                frozenset(continued),
                terminals,
                rails,
                tracks,
                left_out.get(nets[n.name], frozenset()),
                around.get(n.name),
            )
            stated_regions = regions
            pads = primitives.via(
                tech,
                n.bottom,
                n.top,
                0,
                0,
                nets[n.name],
                landed=landed,
                regions=regions,
                around=around.get(n.name),
            )
            if n.name in chosen_of:
                # Its pads for each of the kind's ways, one cut or two along
                # either axis, whatever its options, which name the ways.
                choice, mine = chosen_of[n.name]
                ways: dict[str | None, list[Shape]] = {None: pads}
                inside: dict[str | None, Rect | None] = {None: None}
                for axis in ("x", "y"):
                    axes = {cut: axis for cut in mine}
                    squares: dict[str, list[Rect]] = (
                        {n.at: []} if n.at is not None and n.at in within else {}
                    )
                    within_two(tech, n, terminals, axes, squares)
                    inside[axis] = (
                        squares[n.at][0]
                        if n.at is not None and squares.get(n.at)
                        else None
                    )
                    ways[axis] = primitives.via(
                        tech,
                        n.bottom,
                        n.top,
                        0,
                        0,
                        nets[n.name],
                        landed=landed,
                        regions=two_cuts(tech, n, regions, axes, around.get(n.name)),
                        around=around.get(n.name),
                    )
                kind_pads[n.name] = ways
                option_pads[n.name] = [ways[way(o)] for o in choice.options]
                option_within[n.name] = [inside[way(o)] for o in choice.options]
                pads = option_pads[n.name][0]
            if stated_regions:
                # Its arrays' pads, which a width makes, as a conflict says.
                across = max(max(r.width, r.height) for r in stated_regions.values())
                widened_by[n.name] = (
                    f"its cuts arrays, its pads up to {um(across)} um across by "
                    f"{named(graph.widths, nets[n.name])}"
                )
            if sized is not None and any(
                s.layer == sized and s.rect.area >= tech.area(sized) for s in pads
            ):
                native_area.add((alias[n.name], sized))
            if n.name in chosen_of:
                choice, _ = chosen_of[n.name]
                choice_ids.update(id(s) for s in pads)
                choice_at.setdefault(n.name, []).append(n.name)
                if n.at is not None:
                    choice_at.setdefault(n.at, []).append(n.name)
                fps, variables, rows = choice_footprints(
                    n.name, nets[n.name], option_pads[n.name], alias[n.name], tech.grid
                )
                for k, option_differences in enumerate(rows):
                    option_rows.by[choice.name][k] += option_differences
                for a, b, distance, why, of in edge_bounds(rows):
                    constraints.add(a, b, distance, why, of)
                choice_fps[n.name] = fps
                edge_vars[n.name] = variables
                footprints.extend(fps)
            else:
                footprints.extend(
                    placing.at(n.name, n.name, s, frozenset((alias[n.name],)))
                    for s in pads
                )
            caps[n.name].extend(pads)
            if n.at is not None:
                for axis in ("x", "y"):
                    constraints.equal(
                        n.name + "." + axis,
                        n.at + "." + axis,
                        f"{n.name} at {n.at}",
                        (n.name, n.at),
                    )
                caps[n.at].extend(s for s in pads if s.layer in layers[n.at])
            if n.on is not None:
                # On the track's line, at or between its ends' x, the left
                # one first along the track's run.
                first, last = tracks[n.name].ends
                constraints.equal(
                    n.name + ".y",
                    first + ".y",
                    f"{n.name}: on the track of {first} and {last}",
                    (n.name, first),
                )
                for low, high, word in (
                    (first, n.name, f"no further left than {first}"),
                    (n.name, last, f"no further right than {last}"),
                ):
                    constraints.add(
                        low + ".x",
                        high + ".x",
                        0,
                        f"{n.name}: on its track, {word}",
                        (n.name, first if low == first else last),
                    )

    def caps_of(node: str, pick: Mapping[str, int]) -> list[Shape]:
        """``caps[node]``, with the pads of each via whose choice ``pick``
        names as that option, and none of another choice's."""
        if node not in choice_at:
            return caps[node]
        out = [s for s in caps[node] if id(s) not in choice_ids]
        for v in (v for v in choice_at[node] if chosen_of[v][0].name in pick):
            option = option_pads[v][pick[chosen_of[v][0].name]]
            out += (
                option if node == v else [s for s in option if s.layer in layers[node]]
            )
        return out

    def choices_at(*at: str) -> list[CutChoice]:
        """The choices of the vias whose pads ``caps`` holds at ``at``."""
        found: dict[str, CutChoice] = {}
        for node in at:
            for v in choice_at.get(node, ()):
                found.setdefault(chosen_of[v][0].name, chosen_of[v][0])
        return list(found.values())

    # A point at the end of a wire of a stated width holds that wire's end,
    # which an order keeps apart with it, as a conflict says.
    for n in graph.nodes if stated else ():
        if isinstance(n, Pin) or n.name in widened_by:
            continue
        ending = [
            s.width
            for s in graph.segments
            if s.name in stated and alias[n.name] in (alias[s.start], alias[s.end])
        ]
        if ending:
            widened_by[n.name] = (
                f"at the end of a wire {um(max(ending))} um wide by "
                f"{named(graph.widths, nets[n.name])}"
            )
    for s in graph.segments:
        wide = placing.wide(tech, s)
        half = wide // 2
        along, across = ("x", "y") if s.horizontal else ("y", "x")
        constraints.equal(
            s.start + "." + across,
            s.end + "." + across,
            f"{s.name}: {s.direction} alignment",
            (s.name,),
        )
        before, after = (
            (s.start, s.end) if s.direction in ("right", "up") else (s.end, s.start)
        )
        constraints.add(
            before + "." + along,
            after + "." + along,
            tech.grid,
            f"{s.name}: positive {s.direction} length",
            (s.name,),
        )
        # A wire to a boundary is as long as the edge makes it: its length
        # would trade with its other end's wires (a via's escape against
        # the pin), so the edge's own term holds it instead (see edges).
        # A wire to a reaching end is as long as its counterparts make it:
        # shortening it would move them (see reach).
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
    segment_names = {s.name for s in graph.segments}
    local_segments = {f.owner: f for f in footprints if f.owner in segment_names}
    # The least lengths of runs, by what they depend on: most runs end at
    # pads like others'.
    least_lengths: dict[tuple[object, ...], int] = {}

    def least_length(
        run: Segment, before: Sequence[Shape], after: Sequence[Shape], wide: int
    ) -> int:
        key = (
            run.layer,
            run.horizontal,
            wide,
            tuple(s.rect for s in before if s.layer == run.layer),
            tuple(s.rect for s in after if s.layer == run.layer),
        )
        found = least_lengths.get(key)
        if found is None:
            found = least_lengths[key] = graph_rows.least_length(
                tech, run, before, after, wide
            )
        return found

    physical: list[Footprint] = [f for f in footprints if f.owner not in local_segments]
    for run in runs:
        first, last = run[0], run[-1]
        wide = placing.wide(tech, first)
        along = "x" if first.horizontal else "y"
        before, after = (
            (first.start, last.end)
            if first.direction in ("right", "up")
            else (last.end, first.start)
        )
        area = f"run of {', '.join(s.name for s in run)}: minimum area"
        ending = choices_at(before, after)
        if any(
            (alias[n], first.layer) in native_area
            for s in run
            for n in (s.start, s.end)
        ):
            least_run = tech.grid
        elif ending:
            # As long as the pads at its ends of each combination of the
            # options of the choices there need (`site_picks`), which that
            # combination holds; at least the least of them, which any does.
            picks = site_picks(ending, area, kept=True)
            lengths = [
                least_length(first, caps_of(before, p), caps_of(after, p), wide)
                for p in picks
            ]
            least_run = min(
                least_length(first, caps_of(before, p), caps_of(after, p), wide)
                for p in free_picks(ending, area)
            )
            for pick, length in zip(picks, lengths, strict=True):
                option_rows.of(pick).append(
                    (
                        before + "." + along,
                        after + "." + along,
                        length,
                        area,
                        tuple(s.name for s in run),
                    )
                )
        else:
            least_run = least_length(first, caps[before], caps[after], wide)
        constraints.add(
            before + "." + along,
            after + "." + along,
            least_run,
            area,
            [s.name for s in run],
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
    # A landing's pad on its track's layer is the track's metal: joined to
    # the track's run, to its ends, and, through the run, to the other pads
    # on it, wherever along the track the landing stands.
    owned: dict[str, list[int]] = {}
    for i, footprint in enumerate(footprints):
        owned.setdefault(footprint.owner, []).append(i)
    for name, track in tracks.items():
        if track.run is None:
            continue
        for i in owned.get(track.run[0].name, ()):
            footprints[i] = replace(
                footprints[i], joins=footprints[i].joins | {alias[name]}
            )
    # End pads joined by one selected straight conductor are parts of that
    # conductor, even if their minimum-area metal overlaps. This permission is
    # layer-specific: separate cuts and pads on other layers still need spacing.
    # The runs that each point ends a segment of, by the run's layer.
    ending: dict[tuple[str, str], set[str]] = {}
    for run in runs:
        for s in run:
            for end in (s.start, s.end):
                ending.setdefault((run[0].layer, end), set()).add("$run:" + run[0].name)
    for i, footprint in enumerate(footprints):
        joins = set(ending.get((footprint.layer, footprint.owner), ()))
        landing = landings.get(footprint.owner)
        if landing is not None and landing.on and footprint.layer == landing.bottom:
            track = tracks[landing.name]
            joins |= {alias[end] for end in landing.on}
            if track.run is not None:
                joins.add("$run:" + track.run[0].name)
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
    unstacked(tech, landings, tracks, footprints, alias)
    # Every pin is a landing window, shrunk by its selected native footprints.
    # An exported pin needs no routing of its own: its point is in its window.
    exported = {e.segment for e in graph.exports}
    # A rail's height where a via of a stated width's arrays lands on it,
    # as a conflict says, as the rail holds the via's pads.
    held = {
        n.at: f", in a rail {um(terminals[n.at].rect.height)} um tall"
        for n in graph.nodes
        if isinstance(n, Via)
        and n.at in rails
        and n.at in terminals
        and n.name in widened_by
    }

    def window(
        name: str, terminal: Shape, native: list[Rect], centred: bool, rail: str
    ) -> list[Difference]:
        """The window that ``name``'s pin holds what lands on it in (its
        rects about the pin's point, ``native``): its terminal shrunk by
        them, across the rows from the row's offset, which the pin moves
        with, across the frames from its frame's; with ``centred``, at its
        middle across a rail, whose height a conflict says (``rail``)."""
        out: list[Difference] = []
        pad = Rect.bounding(native) if native else None
        row = pin_rows.get(name, "$zero")
        for axis, low, high, base in (
            (
                "x",
                terminal.rect.x0 - (pad.x0 if pad else 0),
                terminal.rect.x1 - (pad.x1 if pad else 0),
                pin_frames.get(name, "$zero"),
            ),
            (
                "y",
                terminal.rect.y0 - (pad.y0 if pad else 0),
                terminal.rect.y1 - (pad.y1 if pad else 0),
                row,
            ),
        ):
            at = rows_at.get(base, 0)
            if centred and axis == "y" and low < high:
                low = high = tech.snap_down((low + high) // 2)
            # Where what lands on the pin is wider than its window, the two
            # contradict whatever else holds: say both sizes.
            why = rail
            if low > high and pad is not None:
                size, landing, word = (
                    (terminal.rect.width, pad.width, "wide")
                    if axis == "x"
                    else (terminal.rect.height, pad.height, "tall")
                )
                why += (
                    f" (the {terminal.layer} that lands on it, {um(landing)} um "
                    f"{word}, is {'wider' if axis == 'x' else 'taller'} than the "
                    f"window, {um(size)} um)"
                )
            out.append(
                (
                    base,
                    name + "." + axis,
                    low - at,
                    f"{name}: native {terminal.layer} pin window lower {axis}{why}",
                    (name,),
                )
            )
            out.append(
                (
                    name + "." + axis,
                    base,
                    at - high,
                    f"{name}: native {terminal.layer} pin window upper {axis}{why}",
                    (name,),
                )
            )
        return out

    def window_of(
        name: str, terminal: Shape, pick: Mapping[str, int]
    ) -> list[Difference]:
        """``window``'s differences of ``name``'s pin, ``terminal``, as the
        options of ``pick`` draw what lands on it."""
        native = [s.rect for s in caps_of(name, pick) if s.layer == terminal.layer]
        native += within.get(name, [])
        centred = False
        for v in choice_at.get(name, ()):
            c = chosen_of[v][0]
            if c.name not in pick:
                continue
            inner = option_within[v][pick[c.name]]
            if inner is not None:
                native.append(inner)
            centred |= bool(
                name in rails
                and v not in widened_by
                and axes_of(c.options[pick[c.name]], chosen_of[v][1])
            )
        return window(name, terminal, native, centred, held.get(name, ""))

    pin_windows(
        terminals,
        choices_at,
        caps,
        exported,
        rails,
        window_of,
        option_rows,
        constraints,
    )
    for node, axis, value, reason in anchors(
        snapshot, graph, nodes, terminals, runs, continued
    ):
        variable = node + "." + axis
        # A wire that continues a rail starts at the rail's middle, which
        # moves with the rail's row, and at its end, which moves with its
        # frame.
        base = (pin_rows if axis == "y" else pin_frames).get(node, "$zero")
        value -= rows_at.get(base, 0)
        constraints.add(base, variable, value, reason, (node,))
        constraints.add(variable, base, -value, reason, (node,))
    # The cell's edges hold each choice's pads at each node where its option
    # holds, an edge being a max of the pads, and always as far as the least
    # of each group's reach, which any way does, read by the groups that the
    # vias form without statements, each alone (`free_groups`).
    by_option = {
        node: [{c.name: k} for c in choices_at(node) for k in range(len(c.options))]
        for node in choice_at
    }
    least = {
        node: [picks for _, picks in free_groups(choices_at(node), node)]
        for node in choice_at
    }
    flat = {
        n: [*picks, *chain.from_iterable(least[n])] for n, picks in by_option.items()
    }
    edge_rows = {n: [[] for _ in picks] for n, picks in flat.items()}

    def edge_option(node: str, i: int, difference: Difference) -> None:
        edge_rows[node][i].append(difference)

    edges(
        snapshot,
        constraints,
        caps,
        boundaries.values(),
        placed,
        rows_at,
        {n: [caps_of(n, pick) for pick in picks] for n, picks in flat.items()},
        edge_option,
    )
    for node, picks in by_option.items():
        at = len(picks)
        for group in least[node]:
            free = edge_rows[node][at : at + len(group)]
            at += len(group)
            for difference in edge_bounds(free):
                constraints.add(*difference)
        for pick, rows in zip(picks, edge_rows[node], strict=False):
            option_rows.of(pick).extend(rows)
    extents: dict[str, list[Footprint]] = {n: [] for n in names}
    for f in (
        *[f for f in footprints if f.owner not in local_segments],
        *local_segments.values(),
    ):
        extents[f.owner].append(f)
    for n in graph.nodes:
        extents[n.name].extend(
            placing.at(n.name, n.name, s, frozenset((alias[n.name],)))
            for s in caps[n.name]
            if id(s) not in choice_ids
        )
        for v in choice_at.get(n.name, ()):
            extents[n.name].extend(
                f if n.name == v else replace(f, owner=n.name)
                for f in choice_fps[v]
                if n.name == v or f.layer in layers[n.name]
            )
    for s in graph.segments:
        extents[s.name].extend(extents[s.start] + extents[s.end])
    for name, rect in objects.items():
        # Across the rows, from the offset of the row that the object is of;
        # across the frames, from its frame's.
        row = object_rows.get(name)
        at = rows_at.get(row, 0) if row else 0
        across = object_frames.get(name, "$zero")
        dx = rows_at.get(across, 0)
        extents[name] = [
            Footprint(
                name,
                "",
                "",
                Expr(across, rect.x0 - dx),
                Expr(row or "$zero", rect.y0 - at),
                Expr(across, rect.x1 - dx),
                Expr(row or "$zero", rect.y1 - at),
            )
        ]

    # The space that a layerless object keeps from everything, as the
    # layout draws two nets' shapes apart (`Tech.drawn_space`).
    default_space = max(
        (tech.drawn_space(s.layer) for s in graph.segments), default=tech.grid
    )
    # The arrays' rule, held by the rooms that the pass takes.
    order_spaces = OrderSpaces(
        tech,
        extents,
        widened_by,
        object_layers,
        object_spaces,
        default_space,
        spaced,
        (clustered or Clusters()).held(choices),
        {},
        {},
    )
    stated_held = held_orders(snapshot, graph) if relations is not None else ()
    graph_orders(constraints, graph, order_spaces, stated_held)
    correspondences(constraints, graph, nodes, terminals, pin_rows, pin_frames, rows_at)
    pulls = reach(constraints, graph, reaching)
    # The solve's own variables break its ties before the graph's
    # coordinates: the cell's edges, by side, then the pulls' distances as
    # reach adds them, where they came when ties went by name ($ sorts
    # first), which the ends were drawn with. No layout depends on it today:
    # the pulls after the coordinates draw the same.
    constraints.ties = [
        *(f"${side}" for side in ("bottom", "left", "right", "top")),
        *pulls,
        *constraints.ties,
    ]
    if len({a.name for a in graph.accesses}) != len(graph.accesses) or any(
        not a.name or a.name.startswith("$") for a in graph.accesses
    ):
        raise LayoutError("native accesses need unique names")

    # What is drawn before the routing, by layer, in its order.
    drawn_by_layer: dict[str, list[Shape]] = {}
    for shape in base_shapes:
        drawn_by_layer.setdefault(shape.layer, []).append(shape)

    # The accesses whose landing, or the vias of whose envelope, the solve
    # chooses the cuts of, with every such choice: their bounds are by
    # option (`site_picks`).
    access_choice: dict[str, list[CutChoice]] = {}
    for access in graph.accesses:
        found = choices_at(access.landing, access.pin, *access.envelope)
        if found:
            access_choice[access.name] = found

    # The shapes and pins as placed, which the accesses' bounds read, for
    # the room too, after the single-cut pass moves them with its rows.
    placed_shapes, placed_terminals = base_shapes, dict(terminals)

    bounds = partial(
        graph_rows.access_bounds,
        Lanes(
            tech,
            graph,
            nodes,
            caps,
            access_choice,
            placed_shapes,
            placed_terminals,
            drawn_by_layer,
            default_space,
            spaced,
            shape_rows,
            shape_frames,
            rows_at,
        ),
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
    )
    made: Made = (constraints, len(constraints.added), bounds)
    if build_only:
        raise Built(made, crossed)
    # The rows' span, the least after the fewest single cuts, then each row
    # from the bottom up, and the statements' bounds held after the
    # discovery (`rows_in_solve`), after the relations that a failure
    # carries (``made``), as the room states them itself.
    big = placing.big([*base_shapes, *terminals.values()])
    spans, row_ties, own_variables, later = rows_in_solve(
        constraints, tech, placed if free_rows else None, row_names, alike, big, dry
    )
    opened = Opened()

    def moving(owner: str, shape: Shape) -> Footprint:
        """``shape``, ``owner``'s, drawn before the routing, moving with its
        row and its frame."""
        return placing.moving(
            constraints, owner, shape, shape_rows, rows_at, shape_frames
        )

    # The graph's pins' sources, which the proof reads.
    sources = {n.name: n.source for n in graph.nodes if isinstance(n, Pin)}
    # The one solve, as decisions/authored_routing.md's contract reads: the
    # candidates of its choices, the orders that the picture leaves open
    # (`opened_orders`) and the pads that a room brings near other shapes
    # (`near_sides`); the choices as rows of the solve, the vias' rooms and
    # the pads' sides (`choose_cuts`); the solve under the objective
    # (`_decide`); and the realization from the solved geometry, the fills
    # (`filled`), the proof (`lacks`), the cuts (`contact_cuts`) and what
    # it draws (`drawn_graph`).
    try:
        if ruled_out is not None:
            raise ConstraintError.of(ruled_out)
        if clustered is None and not dry:
            order_spaces = selected(
                constraints, graph, order_spaces, stated_held, footprints, choices
            )
        clustered = order_spaces.clustered
        # The orders that the picture leaves open (``relations``), stated or
        # chosen in the solve with the cuts and the gaps, stated before the
        # accesses' bounds, whose proofs read them, as the draw pass's graph
        # states them; the pass that decides nothing states those that it
        # needn't choose (decisions/authored_routing.md, "A picture's
        # layout completes its orders in the lowering's solve").
        order_preference: dict[str, int] = {}
        order_ties: list[str] = []
        if relations is not None:
            opened, order_preference, order_ties = opened_orders(
                snapshot,
                graph,
                constraints,
                footprints,
                base_shapes,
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
                big,
                dry,
            )
        # The gaps' bounds that statements give, so that a pinned gap proves
        # no pair apart that the solve takes an order for with it open.
        later()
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
        near_pairs = (
            near_sides(
                tech,
                constraints,
                footprints,
                [(moving(holder(objects, s.rect, places), s), s) for s in base_shapes],
                kind_pads,
                spaced,
                clustered,
                partial(one_conductor, continued=continued, sources=sources),
                holding(snapshot, graph, terminals, sources, continued),
            )
            if choices
            else []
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
                n: replace(t, rect=t.rect.moved(*by_pin(n)))
                for n, t in terminals.items()
            }
            objects = {n: box.moved(*by_object(n)) for n, box in objects.items()}
        # Each footprint as drawn at the chosen coordinates, once: the fills and
        # the pairs below ask each of them hundreds of times on a large picture.
        # By identity, each held with its shape, so that no other footprint
        # takes its identity while the cache lives: a fill or a cut made and
        # dropped would otherwise leave its shape to the next made where it
        # stood, and the drawing would follow how memory is reused.
        drawn_at: dict[int, tuple[Footprint, Shape]] = {}

        def at(f: Footprint) -> Shape:
            found = drawn_at.get(id(f))
            if found is None:
                found = drawn_at[id(f)] = (f, f.shape(coordinates))
            return found[1]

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
            footprints,
            coordinates,
            at,
        )
        # Every separation that the proof lacks: an error, the first named in
        # full.
        lacks, pairs = proofs.lacks(
            snapshot,
            constraints,
            coordinates,
            footprints,
            base_shapes,
            objects,
            places,
            spaced,
            clustered,
            at,
            one,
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
                ),
                made,
            )
        # A via's first cut is as many cuts as fit within the shapes of its
        # net that it lands on, now that they are where they are drawn.
        footprints = contact_cuts(
            tech, graph, nets, footprints, base_shapes, at, around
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
        )
    except ConstraintError as error:
        # The failed lowering's data, which the room reads (``made``), the
        # orders that it stated of those that a picture leaves open, and the
        # crossings that its discovery found, which the room is built with (`lower`).
        error.made = made
        error.orders = error.orders or opened.stated
        error.crossings = crossed if crossings is None else frozenset(crossings)
        raise
