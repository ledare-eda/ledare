"""The realization from the solved geometry: the fills of the notches that
the drawing leaves, and what the lowering draws (`drawn_graph`)."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import replace
from functools import partial

from ic.ledare.layout.cell import CellError, Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect, covered
from ic.ledare.layout.routing.graph import (
    AccessBound,
    Boundary,
    Graph,
    NativeAccess,
    Node,
    Pin,
    Segment,
    Side,
    Via,
)
from ic.ledare.layout.routing.lowering import proofs
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.graph_rows import Track
from ic.ledare.layout.routing.lowering.keep_off import Gate, check_kept_off
from ic.ledare.layout.routing.lowering.open_orders import Opened, ordered
from ic.ledare.layout.routing.lowering.placing import (
    Expr,
    Footprint,
    fixed,
    wide_space,
)
from ic.ledare.layout.routing.lowering.proofs import one_conductor
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.lowering.results import CutChoice, Drawn
from ic.ledare.layout.routing.lowering.via_choices import way
from ic.ledare.layout.statements import (
    SameMetal,
    Spaced,
    generated_problem,
    single_vias,
    widened,
)
from ic.ledare.layout.tech import Tech


def filled(
    request: Request,
    graph: Graph,
    nodes: Mapping[str, Node],
    alias: Mapping[str, str],
    terminals: Mapping[str, Shape],
    caps: Mapping[str, list[Shape]],
    runs: Sequence[tuple[Segment, ...]],
    tracks: Mapping[str, Track],
    continued: Mapping[str, str],
    base_shapes: Sequence[Shape],
    joints: Sequence[frozenset[str]],
    footprints: list[Footprint],
    coordinates: Mapping[str, int],
    at: Callable[[Footprint], Shape],
    *,
    tech: Tech,
) -> Callable[[Footprint, Footprint], bool]:
    """``footprints``, as the solve placed them (``at``), with the fills of
    the small same-net notches that the drawing leaves appended: between an
    access's pad and its native bar or other native metal of its net,
    between two via pads on one run, between a run's pad and the native
    metal that holds its pin, and between two shapes of one net that the
    proof takes as one conductor, a routed one and one drawn before the
    routing among them, each of ``base_shapes`` joining its ``joints``
    (`proofs.native_joints`), as the proof reads them. No fill is narrower
    across its gap than the layer's least width: where one would be, the
    gap stays open, which the proof lacks (`proofs.lacks`), as it lacks a
    gap that a fill leaves beside a shape that it takes as one with it.
    Returns what the proof takes as one conductor, with the fills."""
    # A narrow escape can leave two sub-spacing notches between a wide native
    # bar and its via pad. Close only that selected, connected native joint.
    # This is physical normalization, not a detour or a spacing exemption.
    _native_joins(
        tech, graph, alias, terminals, caps, base_shapes, footprints, coordinates
    )
    # And between a landing's pad and other native metal of its net, which
    # the proof doesn't keep a spacing from: the pad of a gate's access that
    # overhangs its bar towards the row, by a diode's drain strap (the bank
    # once its rows stood for their own layers alone, see `Object.layers`).
    for access in graph.accesses:
        footprints += _native_notches(
            tech,
            access,
            terminals,
            caps,
            base_shapes,
            footprints,
            coordinates,
            alias,
            at,
        )
    # The same notch can occur between two via pads on one straight run.
    # Fill only their facing-edge gap, within their common transverse extent.
    # Each fill is checked against other routes and native metal below.
    _pad_joins(tech, nodes, alias, runs, tracks, footprints, coordinates)
    # And between a via pad on a run that leaves a native pin and the native
    # metal of the pin's net that holds the pin, the run's start: a wire from
    # a rail's end that lifts just past it leaves a sub-spacing slot between
    # the rail and the pad. Fill only that facing gap, within the two's common
    # transverse extent, where no same-net shape covers it already.
    footprints += _native_ends(
        tech,
        runs,
        alias,
        nodes,
        terminals,
        base_shapes,
        footprints,
        coordinates,
        at,
    )
    # And between any two shapes of one net that the proof takes as one
    # conductor, and so doesn't hold apart, where they face each other
    # across a gap under the space that the net's metal leaves open: two
    # pads either side of the axis on one run, over what joins them between
    # that is less tall than they are; or a routed shape and one drawn before
    # the routing, which joins what stands at its pins (`native_joints`),
    # where the native fills above leave the gap.
    sources = {n.name: n.source for n in graph.nodes if isinstance(n, Pin)}
    held = proofs.held(request, graph, terminals, sources, footprints, continued)
    one = partial(one_conductor, continued=continued, sources=sources, held=held)
    footprints += _joined_gaps(tech, footprints, base_shapes, joints, one, at)
    return one


def _native_joins(
    tech: Tech,
    graph: Graph,
    alias: Mapping[str, str],
    terminals: Mapping[str, Shape],
    caps: Mapping[str, list[Shape]],
    base_shapes: Sequence[Shape],
    footprints: list[Footprint],
    coordinates: Mapping[str, int],
) -> None:
    """``footprints`` with the fill between each access's pad and its
    native bar appended, where a narrow escape leaves a notch under the
    layer's space between them, and they overlap across the lane by the
    layer's least width (`filled`). Refused where the bar, which the
    accesses' bounds found covering the access's window, no longer covers it
    where the single-cut pass moves the rows: a request that the decoding
    takes (decisions/authored_routing.md, "The lowering's requests and its
    results ... are messages ...")."""
    for access in graph.accesses:
        terminal = terminals[access.pin]
        covering = [
            s.rect
            for s in base_shapes
            if s.layer == terminal.layer
            and s.net == terminal.net
            and s.rect.contains(terminal.rect)
        ]
        if not covering:
            raise LayoutError(
                f"{access.name}: native access window is not covered by existing "
                "same-net metal where the single-cut pass moves the rows"
            )
        native = max(covering, key=lambda r: (r.area, r.x0, r.y0, r.x1, r.y1))
        pad = Rect.bounding(
            s.rect for s in caps[access.landing] if s.layer == terminal.layer
        )
        x, y = (
            coordinates[access.landing + ".x"],
            coordinates[access.landing + ".y"],
        )
        left, right = max(native.x0, x + pad.x0), min(native.x1, x + pad.x1)
        gap = tech.space(terminal.layer)
        if access.side == "down" and 0 < native.y0 - (y + pad.y1) < gap:
            low, high = (
                Expr(access.landing + ".y", pad.y1),
                Expr("$zero", native.y0),
            )
        elif access.side == "up" and 0 < y + pad.y0 - native.y1 < gap:
            low, high = (
                Expr("$zero", native.y1),
                Expr(access.landing + ".y", pad.y0),
            )
        else:
            continue
        if right - left < tech.width(terminal.layer):
            # A fill as narrow would be a width violation: the notch stays
            # open, which the proof lacks (`proofs.lacks`).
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
                (access.landing,),
            )
        )


def _pad_joins(
    tech: Tech,
    nodes: Mapping[str, Node],
    alias: Mapping[str, str],
    runs: Sequence[tuple[Segment, ...]],
    tracks: Mapping[str, Track],
    footprints: list[Footprint],
    coordinates: Mapping[str, int],
) -> None:
    """``footprints`` with the fill between two via pads side by side on
    one straight run appended, where they face each other across a gap
    under the space within a common extent across the run of the layer's
    least width (`filled`)."""
    for run in runs:
        first = run[0]
        joints = {alias[n] for s in run for n in (s.start, s.end)}
        joints |= {alias[n] for n, track in tracks.items() if track.run == run}
        pads_on_run = [
            (f, f.shape(coordinates).rect)
            for f in footprints
            if isinstance(nodes.get(f.owner), Via)
            and f.layer == first.layer
            and alias[f.owner] in joints
        ]
        horizontal = first.horizontal
        # Along the run, two at one centre by their own rectangles, never
        # their owners' names.
        pads_on_run.sort(
            key=lambda item: (
                item[1].cx if horizontal else item[1].cy,
                item[1].x0,
                item[1].y0,
                item[1].x1,
                item[1].y1,
            )
        )
        for i, ((a, ar), (b, br)) in enumerate(zip(pads_on_run, pads_on_run[1:])):
            gap = br.x0 - ar.x1 if horizontal else br.y0 - ar.y1
            # The rules take a width in 64 bits: refused past them, before
            # they take it.
            space = max(
                tech.space(first.layer),
                wide_space(
                    tech,
                    first.layer,
                    min(ar.width, ar.height),
                    f"the fills of run {first.name}: {a.owner}'s {a.layer} pad {ar}",
                ),
                wide_space(
                    tech,
                    first.layer,
                    min(br.width, br.height),
                    f"the fills of run {first.name}: {b.owner}'s {b.layer} pad {br}",
                ),
            )
            if not 0 < gap < space:
                continue
            lo = max(ar.y0, br.y0) if horizontal else max(ar.x0, br.x0)
            hi = min(ar.y1, br.y1) if horizontal else min(ar.x1, br.x1)
            if hi - lo < tech.width(first.layer):
                # A fill as narrow would be a width violation: the notch
                # stays open, which the proof lacks (`proofs.lacks`).
                continue
            fill, _ = _between(a, b, ar, br, "x" if horizontal else "y")
            footprints.append(replace(fill, owner=f"$pad_join:{first.name}:{i}"))


def drawn_graph(
    request: Request,
    graph: Graph,
    nodes: Mapping[str, Node],
    terminals: Mapping[str, Shape],
    runs: Sequence[tuple[Segment, ...]],
    local_segments: Mapping[str, Footprint],
    boundaries: Mapping[str, Boundary],
    continued: Mapping[str, str],
    base_shapes: Sequence[Shape],
    footprints: Sequence[Footprint],
    coordinates: Mapping[str, int],
    rows_at: Mapping[str, int],
    gates: Sequence[Gate],
    constraints: Constraints,
    access_bounds: Sequence[AccessBound],
    opened: Opened,
    kept: Sequence[Spaced],
    choices: Sequence[CutChoice],
    chosen: Mapping[str, int],
    chosen_of: Mapping[str, tuple[CutChoice, frozenset[str]]],
    *,
    tech: Tech,
) -> Drawn:
    """What the lowering draws, ``footprints`` at the solved
    ``coordinates``, its exports checked, as plain values (`Drawn`): each
    node's point, the shapes, the runs, the accesses' bounds, the orders
    that the solve took, and what its caller applies, with the exports'
    pins, the wires at the cell's edges, the spacings and widths that
    ``finish`` checks, and the cuts chosen; a LayoutError for an export
    that the graph doesn't hold, and for a shape that the layout couldn't
    draw on what ``request`` places, and where other nets' metal stands on
    a matched group's gates beyond the keep-off (`check_kept_off`)."""
    _check_exports(request, graph, terminals, local_segments)
    drawn = list(
        (f.owner, f.shape(coordinates))
        for f in sorted(footprints, key=lambda f: (f.owner, f.layer))
    )
    # The gates where their rows stand as the solve placed them.
    at_rows = {**rows_at, **coordinates}
    check_kept_off(
        [replace(g, channel=g.at.shape(at_rows).rect) for g in gates],
        drawn,
        base_shapes,
    )
    for _, shape in drawn:
        _check_drawable(request, shape, tech=tech)
    exported, to_edges, meets = _at_edges(
        request,
        graph,
        terminals,
        runs,
        local_segments,
        boundaries,
        continued,
        coordinates,
    )
    return Drawn(
        tuple((n, coordinates[n + ".x"], coordinates[n + ".y"]) for n in sorted(nodes)),
        tuple(drawn),
        len(constraints.edges) + len(constraints.sums),
        tuple((run[0].name, tuple(s.name for s in run)) for run in runs),
        tuple(access_bounds),
        opened.stated,
        tuple(exported),
        tuple(to_edges),
        tuple(meets),
        # And the spacings and widths, which finish checks in the cell.
        (
            *kept,
            *(widened(w.nets, w.nm, w.layers) for w in graph.widths),
            *(SameMetal(m.members, m.coverage) for m in graph.same_metals),
        ),
        # The choices that the solve kept at one cut, but those that the
        # block states, and each via's way, as `two_cuts` would state it.
        cuts_kept=tuple(
            (c.name, "the solve finds no room for a second cut")
            for c in choices
            if way(c.options[chosen[c.name]]) is None
            and c.name not in single_vias(request.stated)
        ),
        cuts_chosen=tuple(
            sorted(
                (v, way(c.options[chosen[c.name]]) or "one")
                for v, (c, _) in chosen_of.items()
            )
        ),
        orders_chosen=tuple(ordered(o) for o in opened.stated),
    )


def _check_exports(
    request: Request,
    graph: Graph,
    terminals: Mapping[str, Shape],
    local_segments: Mapping[str, Footprint],
) -> None:
    """Refuse an export that the graph doesn't hold (`drawn_graph`): of a
    port that the module lacks, of a segment or pin that the graph lacks,
    of another net, or a run's that names no segment of it."""
    segment_names = {s.name for s in graph.segments}
    ports = {p.name for p in request.circuit.module.ports}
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
        if export.run and export.segment not in segment_names:
            raise LayoutError(
                f"export {export}: a run's export names one of its segments"
            )


def _at_edges(
    request: Request,
    graph: Graph,
    terminals: Mapping[str, Shape],
    runs: Sequence[tuple[Segment, ...]],
    local_segments: Mapping[str, Footprint],
    boundaries: Mapping[str, Boundary],
    continued: Mapping[str, str],
    coordinates: Mapping[str, int],
) -> tuple[
    list[tuple[str, Shape]], list[tuple[str, str, Shape]], list[tuple[Side, Shape]]
]:
    """What a lowering draws at the cell's edges (`drawn_graph`): the
    exports' pins, each with its net; the wires to the cell's edges, each
    with its side; and those of them that may meet a neighbour's there."""
    # The exports' pins, the wires at the cell's edge and those that may
    # meet a neighbour's there, which its caller applies with the shapes.
    exported: list[tuple[str, Shape]] = []
    to_edges: list[tuple[str, str, Shape]] = []
    meets: list[tuple[Side, Shape]] = []
    # The wires that may meet a neighbour's at an edge where the cell abuts
    # it: the exported ones, and those marked to continue a native terminal
    # (a rail taken to the edge).
    meeting = set(continued)
    for export in graph.exports:
        if export.segment in terminals:
            shape = terminals[export.segment]
        elif export.run:
            # The whole straight run, as drawn: its segments are one width,
            # so the union of their shapes is a rectangle.
            run = next(r for r in runs if export.segment in {s.name for s in r})
            parts = [local_segments[s.name].shape(coordinates) for s in run]
            shape = Shape(
                parts[0].layer, Rect.bounding(p.rect for p in parts), parts[0].net
            )
            meeting |= {s.name for s in run}
        else:
            shape = local_segments[export.segment].shape(coordinates)
            meeting.add(export.segment)
        _check_open(request)
        exported.append((export.net, shape))
    # The edges are those of what is drawn now: `finish` checks that nothing
    # drawn later moves them past these wires.
    for s in graph.segments:
        for end in (s.start, s.end):
            if end in boundaries:
                shape = local_segments[s.name].shape(coordinates)
                side = boundaries[end].side
                to_edges.append((s.name, side, shape))
                if s.name in meeting:
                    meets.append((side, shape))
    return exported, to_edges, meets


def _joined_gaps(
    tech: Tech,
    footprints: Sequence[Footprint],
    base_shapes: Sequence[Shape],
    joints: Sequence[frozenset[str]],
    one: Callable[[Footprint, Footprint], bool],
    at: Callable[[Footprint], Shape],
) -> list[Footprint]:
    """The fills between two of ``footprints`` of one net on one conductor,
    or one of them and a shape drawn before the routing of its net there
    (``base_shapes``, each with its ``joints``, `native_joints`), that the
    proof takes as one conductor (``one``), and so doesn't hold apart, where
    they face each other along x or y across a gap under the layer's space,
    or the wide metal's: the gap, within their common extent across it,
    unless the net's metal, routed (the fills between pads side by side on
    one run among it, which `_pad_joins` draws first, whatever else covers
    their gap) or drawn before the routing, covers it already, or that
    extent is under the layer's least width, where a fill would trade the
    notch for a width violation and the proof lacks the gap instead
    (`proofs.lacks`). Two pads either side of the axis on one run leave
    such a gap where what joins them between is less tall than they are. The proof holds the layer's space between shapes of one net
    that it doesn't take as one, as between two nets', so no fill joins
    what the routing doesn't, but beside an access's landing, whose pad and
    escape it takes as one with every piece of their net on the landing's
    layer (`proofs.native_joints`).

    The nearest pairs first, then by the fill's own rectangle, its lowest
    x0, then y0, x1 and y1, each fill covering what one after it would. A
    fill isn't paired with other shapes in turn: a gap that it leaves
    beside a shape that the proof takes as one with it, the proof lacks,
    as it lacks one that no fill closes for its width. A fill's edges are
    those of its two shapes, so that the proof follows them wherever the
    solve could put them, a shape drawn before the routing's where it
    stands, and it joins what they join; it names the routing's objects
    whose shapes it joins (``Footprint.of``).
    ``at`` draws each footprint where the solve put it."""
    groups: dict[tuple[str, str], list[Footprint]] = {}
    for f in footprints:
        if tech.is_conductor(f.layer):
            groups.setdefault((f.layer, f.net), []).append(f)
    native: dict[tuple[str, str], list[tuple[Shape, frozenset[str]]]] = {}
    for s, j in zip(base_shapes, joints, strict=True):
        native.setdefault((s.layer, s.net), []).append((s, j))
    fills: list[Footprint] = []
    for (layer, net), members in groups.items():
        mine = native.get((layer, net), [])
        rects = [at(f).rect for f in members]
        # The shapes drawn before the routing, after the routed ones, as
        # footprints where they stand, each with its joints.
        drawn = [
            replace(fixed(f"$native:{k}", s), joins=j) for k, (s, j) in enumerate(mine)
        ]
        pairs = _facing_pairs(
            tech,
            layer,
            [*members, *drawn],
            [*rects, *(s.rect for s, _ in mine)],
            one,
            len(members),
        )
        added: list[Rect] = []
        least = tech.width(layer)
        # The nearest first, and of those as near, by the fill's own
        # rectangle, never the order in which the code made the shapes.
        for _, _, fill, rect, axis in sorted(pairs, key=lambda p: (p[0], p[1])):
            if (rect.height if axis == "x" else rect.width) < least:
                # A fill as narrow would trade the notch for a width
                # violation: the gap stays open, which the proof lacks.
                continue
            near = [
                m
                for m in (*rects, *added, *(s.rect for s, _ in mine))
                if m.overlaps(rect)
            ]
            if covered(rect, near):
                continue
            fills.append(replace(fill, owner=f"{fill.owner}:{len(fills)}"))
            added.append(rect)
    return fills


def _facing_pairs(
    tech: Tech,
    layer: str,
    members: Sequence[Footprint],
    rects: Sequence[Rect],
    one: Callable[[Footprint, Footprint], bool],
    routed: int,
) -> list[tuple[int, tuple[int, int, int, int], Footprint, Rect, str]]:
    """The pairs of ``members``, one net's footprints on ``layer`` drawn at
    ``rects``, the first ``routed`` of them the routing's and the others
    drawn before it, that face each other along x or y across a gap under
    the layer's space, or the wide metal's, and that the proof takes as one
    conductor (``one``), of which one at least is the routing's, each as
    `_joined_gaps` orders them, its gap and its fill's rectangle first,
    with the fill, its rectangle and its axis. A fill beside a shape drawn
    before the routing names the routing's object alone (``Footprint.of``),
    as the native fills do. A width past the 64 bits in which the rules
    take one is refused before they take it, the first in the members'
    order."""
    net = members[0].net if members else ""

    def what(i: int) -> str:
        # Which shape's width the rules can't take.
        if i < routed:
            return (
                f"the fills of {layer} ({net}): {members[i].owner}'s shape {rects[i]}"
            )
        return (
            f"the fills of {layer} ({net}): a shape drawn before the routing {rects[i]}"
        )

    widest = max(
        (
            wide_space(tech, layer, min(r.width, r.height), what(i))
            for i, r in enumerate(rects)
        ),
        default=0,
    )
    reach = max(tech.space(layer), widest)
    # By their left edges, to pair only those that stand near enough.
    order = sorted(range(len(members)), key=lambda i: (rects[i].x0, i))
    pairs: list[tuple[int, tuple[int, int, int, int], Footprint, Rect, str]] = []
    for k, i in enumerate(order):
        r = rects[i]
        for j in order[k + 1 :]:
            s = rects[j]
            if s.x0 >= r.x1 + reach:
                break
            if i >= routed and j >= routed:
                continue
            space = max(
                tech.space(layer),
                wide_space(tech, layer, min(r.width, r.height), what(i)),
                wide_space(tech, layer, min(s.width, s.height), what(j)),
            )
            across_y = min(r.y1, s.y1) - max(r.y0, s.y0)
            across_x = min(r.x1, s.x1) - max(r.x0, s.x0)
            gap_x = max(s.x0 - r.x1, r.x0 - s.x1)
            gap_y = max(s.y0 - r.y1, r.y0 - s.y1)
            if across_y > 0 and 0 < gap_x < space:
                axis = "x"
            elif across_x > 0 and 0 < gap_y < space:
                axis = "y"
            else:
                continue
            low, high = min(i, j), max(i, j)
            if one(members[low], members[high]):
                fill, rect = _between(
                    members[low], members[high], rects[low], rects[high], axis
                )
                if high >= routed:
                    # Beside a shape drawn before the routing.
                    of = members[low].of or (members[low].owner,)
                    fill = replace(
                        fill, owner=f"$native_fill:{members[low].owner}", of=of
                    )
                pairs.append(
                    (
                        gap_x if axis == "x" else gap_y,
                        (rect.x0, rect.y0, rect.x1, rect.y1),
                        fill,
                        rect,
                        axis,
                    )
                )
    return pairs


def _between(
    a: Footprint, b: Footprint, r: Rect, s: Rect, axis: str
) -> tuple[Footprint, Rect]:
    """The fill between ``a`` and ``b``, drawn at ``r`` and ``s``, which
    face each other along ``axis`` across a gap, and where it is drawn: the
    gap, from the facing edge of one to the other's, within their common
    extent across it, each edge the inner of the two. Its edges are theirs,
    symbolic, so that the separation proof follows them wherever the
    constraints let the solve put them."""
    if axis == "x":
        (left, lr), (right, rr) = sorted(((a, r), (b, s)), key=lambda p: p[1].x0)
        x0, x1, rx0, rx1 = left.x1, right.x0, lr.x1, rr.x0
        y0, ry0 = (a.y0, r.y0) if r.y0 >= s.y0 else (b.y0, s.y0)
        y1, ry1 = (a.y1, r.y1) if r.y1 <= s.y1 else (b.y1, s.y1)
    else:
        (low, lr), (high, hr) = sorted(((a, r), (b, s)), key=lambda p: p[1].y0)
        y0, y1, ry0, ry1 = low.y1, high.y0, lr.y1, hr.y0
        x0, rx0 = (a.x0, r.x0) if r.x0 >= s.x0 else (b.x0, s.x0)
        x1, rx1 = (a.x1, r.x1) if r.x1 <= s.x1 else (b.x1, s.x1)
    of = tuple(dict.fromkeys((*(a.of or (a.owner,)), *(b.of or (b.owner,)))))
    fill = Footprint(
        f"$pad_join:{a.owner}:{b.owner}",
        a.layer,
        a.net,
        x0,
        y0,
        x1,
        y1,
        a.joins | b.joins,
        of,
    )
    return fill, Rect(rx0, ry0, rx1, ry1)


def _native_notches(
    tech: Tech,
    access: NativeAccess,
    terminals: Mapping[str, Shape],
    caps: Mapping[str, Sequence[Shape]],
    base_shapes: Sequence[Shape],
    footprints: Sequence[Footprint],
    coordinates: Mapping[str, int],
    alias: Mapping[str, str],
    at: Callable[[Footprint], Shape],
) -> list[Footprint]:
    """The fills between the pad of ``access``'s landing, on its native
    layer, and native metal of its net, but for the metal that holds its
    pin, which the pad faces across its lane under the spacing: the facing
    gap, within their common extent across the lane, unless a same-net
    shape covers it or that extent is under the layer's least width, where
    a fill would be a width violation and the proof lacks the gap instead
    (`proofs.lacks`), each joining what the pad joins and what the metal
    does (`_held_pins`). The proof keeps no spacing between shapes of one
    net that it takes as one conductor, as these are (`native_joints`).
    ``at`` draws each of ``footprints`` at ``coordinates``."""
    terminal = terminals[access.pin]
    layer, space = terminal.layer, tech.space(terminal.layer)
    pad = Rect.bounding(s.rect for s in caps[access.landing] if s.layer == layer)
    x, y = coordinates[access.landing + ".x"], coordinates[access.landing + ".y"]
    placed = pad.moved(x, y)
    joins = frozenset(
        j
        for f in footprints
        if f.layer == layer and alias[access.landing] in f.joins
        for j in f.joins
    )
    fills: list[Footprint] = []
    for s in base_shapes:
        r = s.rect
        if s.layer != layer or s.net != terminal.net or r.contains(terminal.rect):
            continue
        left, right = max(r.x0, placed.x0), min(r.x1, placed.x1)
        if right <= left:
            continue
        if 0 < placed.y0 - r.y1 < space:
            low, high = Expr("$zero", r.y1), Expr(access.landing + ".y", pad.y0)
        elif 0 < r.y0 - placed.y1 < space:
            low, high = Expr(access.landing + ".y", pad.y1), Expr("$zero", r.y0)
        else:
            continue
        if right - left < tech.width(layer):
            # A fill as narrow would trade the notch for a width violation:
            # the notch stays open, which the proof lacks.
            continue
        fill = Footprint(
            f"$native_notch:{access.name}:{len(fills)}",
            layer,
            terminal.net,
            Expr("$zero", left),
            low,
            Expr("$zero", right),
            high,
            joins | _held_pins(terminals, alias, s),
            (access.landing,),
        )
        rect = fill.shape(coordinates).rect
        if not any(
            t.layer == layer and t.net == terminal.net and t.rect.contains(rect)
            for t in (*(at(f) for f in footprints), *base_shapes)
        ):
            fills.append(fill)
    return fills


def _held_pins(
    terminals: Mapping[str, Shape], alias: Mapping[str, str], shape: Shape
) -> frozenset[str]:
    """The pins whose terminals native metal ``shape`` holds, by their
    joints, which a fill that touches it joins, so that the proof joins
    the fill through them to a wire that continues one (`one_conductor`)."""
    return frozenset(
        alias[pin]
        for pin, t in terminals.items()
        if t.layer == shape.layer and t.net == shape.net and shape.rect.contains(t.rect)
    )


def _native_ends(
    tech: Tech,
    runs: Sequence[tuple[Segment, ...]],
    alias: Mapping[str, str],
    nodes: Mapping[str, Node],
    terminals: Mapping[str, Shape],
    base_shapes: Sequence[Shape],
    footprints: Sequence[Footprint],
    coordinates: Mapping[str, int],
    at: Callable[[Footprint], Shape],
) -> list[Footprint]:
    """The fills between each via pad on a run that leaves a native pin and
    the native metal that holds the pin, on the run's layer and of the pin's
    net, where their facing gap is under the spacing and their common
    transverse extent is at least the layer's least width: the facing gap,
    within that extent, unless a same-net shape covers it, one of these
    too, taken in the order of their own rectangles, the lowest x0,
    then y0, x1 and y1, so that what they draw is a function of the solved
    geometry alone. ``at`` draws each of ``footprints`` at ``coordinates``."""
    candidates: list[tuple[tuple[int, int, int, int], Footprint, Shape]] = []
    for run in runs:
        first = run[0]
        joints = {alias[n] for s in run for n in (s.start, s.end)}
        for end in (run[0].start, run[-1].end):
            terminal = terminals.get(end)
            if terminal is None or terminal.layer != first.layer:
                continue
            holding = [
                s.rect
                for s in base_shapes
                if s.layer == terminal.layer
                and s.net == terminal.net
                and s.rect.contains(terminal.rect)
            ]
            if not holding:
                continue
            native = max(holding, key=lambda r: (r.area, r.x0, r.y0, r.x1, r.y1))
            # The fill touches the native metal, and so joins what reaches
            # the pins that it holds, as well as the pad.
            held = frozenset(
                alias[name]
                for name, t in terminals.items()
                if t.layer == terminal.layer
                and t.net == terminal.net
                and native.contains(t.rect)
            )
            for pad in footprints:
                if not (
                    isinstance(nodes.get(pad.owner), Via)
                    and pad.layer == terminal.layer
                    and pad.net == terminal.net
                    and alias[pad.owner] in joints
                    and alias[pad.owner] != alias[end]
                ):
                    continue
                fill = _native_end(tech, first, native, pad, coordinates, held)
                if fill is None:
                    continue
                shape = fill.shape(coordinates)
                r = shape.rect
                candidates.append(((r.x0, r.y0, r.x1, r.y1), fill, shape))
    drawn = [at(f) for f in footprints]
    fills: list[Footprint] = []
    for _, fill, shape in sorted(candidates, key=lambda c: c[0]):
        if not any(
            s.layer == shape.layer
            and s.net == shape.net
            and s.rect.contains(shape.rect)
            for s in (*drawn, *base_shapes)
        ):
            fills.append(fill)
            drawn.append(shape)
    return fills


def _native_end(
    tech: Tech,
    run: Segment,
    native: Rect,
    pad: Footprint,
    coordinates: Mapping[str, int],
    held: frozenset[str],
) -> Footprint | None:
    """The fill between ``native`` and ``pad`` along ``run``'s direction, if
    they face across a gap under the spacing within a common extent across
    of the layer's least width, joining the pad and the pins ``held`` on
    the native metal; a fill as narrow would be a width violation, and the
    proof lacks the gap instead (`proofs.lacks`)."""
    r = pad.shape(coordinates).rect
    horizontal = run.horizontal
    # Along the run: the native metal's edge, fixed, and the pad's, which
    # follows the pad's point.
    near, far = (native.x0, native.x1) if horizontal else (native.y0, native.y1)
    low, high = (r.x0, r.x1) if horizontal else (r.y0, r.y1)
    start, stop = (pad.x0, pad.x1) if horizontal else (pad.y0, pad.y1)
    if low >= far:
        gap, along = low - far, (Expr("$zero", far), start)
    elif high <= near:
        gap, along = near - high, (stop, Expr("$zero", near))
    else:
        return None
    # Across it: the common extent, each edge the inner of the two.
    n0, n1 = (native.y0, native.y1) if horizontal else (native.x0, native.x1)
    p0, p1 = (r.y0, r.y1) if horizontal else (r.x0, r.x1)
    e0, e1 = (pad.y0, pad.y1) if horizontal else (pad.x0, pad.x1)
    if min(n1, p1) - max(n0, p0) < tech.width(pad.layer):
        return None
    across = (
        e0 if p0 >= n0 else Expr("$zero", n0),
        e1 if p1 <= n1 else Expr("$zero", n1),
    )
    # The rules take a width in 64 bits: refused past them, before they
    # take it.
    space = max(
        tech.space(pad.layer),
        wide_space(
            tech,
            pad.layer,
            min(native.width, native.height),
            f"the fill of {run.name}'s end: native {pad.layer} ({pad.net}) {native}",
        ),
        wide_space(
            tech,
            pad.layer,
            min(r.width, r.height),
            f"the fill of {run.name}'s end: {pad.owner}'s {pad.layer} pad {r}",
        ),
    )
    if not 0 < gap < space:
        return None
    x0, x1 = along if horizontal else across
    y0, y1 = across if horizontal else along
    return Footprint(
        f"$native_end:{run.name}:{pad.owner}",
        pad.layer,
        pad.net,
        x0,
        y0,
        x1,
        y1,
        pad.joins | held,
        (pad.owner,),
    )


def _check_open(request: Request) -> None:
    """Raises CellError where the cell that ``request`` draws is finished, as
    `Layout.apply` couldn't draw in it."""
    if request.placed.frozen:
        raise CellError(f"{request.circuit.name} is finished and can't change")


def _check_drawable(request: Request, shape: Shape, *, tech: Tech) -> None:
    """Raises where `Layout.apply` couldn't draw ``shape`` as routing on
    what ``request`` places, as `Layout._add_generated` would: in a finished cell
    (CellError), on a layer that the PDK hasn't, by ``tech``, or on a net
    that the schematic hasn't."""
    _check_open(request)
    wrong = generated_problem(tech, request.circuit.module, request.circuit.name, shape)
    if wrong:
        raise LayoutError(wrong)
