"""An open choice, the vias' rooms, before the solve
(decisions/authored_routing.md, "The lowering makes room for a second cut
at every via ..."): the vias whose cut a connection has alone, their
groups, the kind's modes and ways, and the statements of one and of two
cuts."""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import replace
from itertools import pairwise

from ic.ledare.layout import cut_connections, primitives
from ic.ledare.layout.cell import NamedCut, Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.layout import Snapshot
from ic.ledare.layout.routing.graph import Graph, Node, Pin, Via
from ic.ledare.layout.routing.lowering.results import CutChoice, DrawnGraph, FirstPass
from ic.ledare.layout.statements import (
    TwoCuts,
    cut_mode,
    single_nets,
    single_vias,
    stated_two_cut_vias,
)
from ic.ledare.layout.tech import Tech


def one_cut(via: str, cuts: Collection[str]) -> CutChoice:
    """A via whose one cut's room the block states (`single_cuts`'s
    ``at``), at whose ``cuts`` a connection has its cut alone: a choice of
    one option, one cut, which the decide pass takes every way of
    (`every_way`), as it does a choice open or stated two cuts."""
    return CutChoice(
        via, ((via, frozenset(cuts)),), (tuple((cut, None) for cut in sorted(cuts)),)
    )


def named_two_cuts(snapshot: Snapshot, graph: Graph) -> frozenset[str]:
    """The vias of ``graph`` that the block's statements of two cuts
    (`Layout.two_cuts`) name, which `drew` notes as found."""
    names = {n.name for n in graph.nodes}
    return frozenset(v for v in stated_two_cut_vias(snapshot.stated) if v in names)


def cut_choices(
    snapshot: Snapshot,
    graph: Graph,
    nodes: Mapping[str, Node],
    targets: Mapping[str, Collection[str]],
    groups: Mapping[str, str],
    pins: Mapping[str, Shape],
    *,
    tech: Tech,
) -> list[CutChoice]:
    """Each group of ``targets``' vias as a choice of its cuts, in the
    kind's mode (proposals/lowering.md, "Open choices"): full auto, by
    default, two cuts along x or along y or one cut, alike at each of a
    via's cuts that a connection has alone; heuristic (`cut_choices`), two
    along the line's axis that the pads' line ends count by (`_line_axis`),
    else the wires' (`_wire_axis`), else x, or one; or as the block states
    (`two_cuts`), two along the axis stated. A LayoutError for a statement
    that names a via of the graph that isn't one of ``targets``, at which
    the solve chooses nothing, or a via but not its images in its group, or
    them along another axis."""
    name = snapshot.schematic.name
    stated = _stated_two_cuts(snapshot, graph, nodes, targets)
    order = {n.name: i for i, n in enumerate(graph.nodes)}
    members: dict[str, list[str]] = {}
    for via, group in groups.items():
        members.setdefault(group, []).append(via)
    heuristic = cut_mode(snapshot.stated) == "heuristic"
    choices: list[CutChoice] = []
    for group, vias in sorted(
        members.items(), key=lambda g: min(order[v] for v in g[1])
    ):
        vias.sort(key=lambda v: order[v])
        cuts = sorted({c for v in vias for c in targets[v]})
        named = [v for v in vias if v in stated]
        if named:
            axes = {stated[v][0] for v in named}
            unnamed = [v for v in vias if v not in stated]
            if unnamed or len(axes) > 1:
                raise LayoutError(
                    f"{name}: {stated[named[0]][1]}: the vias "
                    f"{', '.join(vias)} take their cuts alike, as mirror images or "
                    "a crossing's: name them all, along one axis"
                )
            ways: tuple[str | None, ...] = (axes.pop(),)
            wire = line = None
        else:
            wire = _wire_axis(graph, nodes, vias)
            line = _line_axis(tech, graph, nodes, pins, vias, cuts)
            ways = (line or wire or "x", None) if heuristic else ("x", "y", None)
        choices.append(
            CutChoice(
                group,
                tuple((v, frozenset(targets[v])) for v in vias),
                tuple(tuple((cut, way) for cut in cuts) for way in ways),
                wire,
                line,
            )
        )
    return choices


def _stated_two_cuts(
    snapshot: Snapshot,
    graph: Graph,
    nodes: Mapping[str, Node],
    targets: Mapping[str, Collection[str]],
) -> dict[str, tuple[str, TwoCuts]]:
    """The vias of the graph that the block's statements of two cuts name,
    each with its axis and the statement (`Layout.two_cuts`): a LayoutError
    for one that names a wire or an access of the routing, or a via that
    makes no connection by one cut (none of ``targets``)."""
    name = snapshot.schematic.name
    two = stated_two_cut_vias(snapshot.stated)
    stated = {v: given for v, given in two.items() if v in nodes}
    kinds = {
        **{s.name: "a wire" for s in graph.segments},
        **{a.name: "an access" for a in graph.accesses},
    }
    for via, (_, statement) in sorted(stated.items()):
        if not isinstance(nodes[via], Via):
            raise LayoutError(
                f"{name}: {statement}: {via} is a "
                f"{type(nodes[via]).__name__.lower()} of the routing, not a via"
            )
        if via not in targets:
            raise LayoutError(
                f"{name}: {statement}: {via} makes no connection by one cut, so "
                "the lowering chooses nothing there: name the vias whose cuts it "
                "chooses, as the layout reports them (DrawnGraph.routed.cuts_chosen)"
            )
    for via in sorted(kinds.keys() & two.keys()):
        statement = two[via][1]
        raise LayoutError(
            f"{name}: {statement}: {via} is {kinds[via]} of the routing, not a via"
        )
    return stated


def room_targets(
    tech: Tech,
    graph: Graph,
    nodes: Mapping[str, Node],
    pins: Mapping[str, Shape],
    first: FirstPass,
    snapshot: Snapshot,
) -> dict[str, set[str]]:
    """The vias whose cut, of a cut layer, a connection makes alone by the
    vias' rooms, by name, each with those cut layers, but on the nets that
    ``snapshot`` keeps single whole (decisions/authored_routing.md, "The
    lowering's objective is lexicographic: ...", the connections by one
    cut): a connection two pieces either side of a cut layer, each one
    net's conductor on one layer as the IR and the rows give it, the wires
    that meet at a point, the pads of the vias at their points, an access's
    escape from its pin to its landing, a via's pad on the track that it
    lands on, and a pin's window with the metal of its own row that it
    touches, where that is one piece (the snapshot's shapes, as it places
    them, each row's apart by the native rows' owners and anchors, and
    those of no row together, as the single-cut pass's solve moves each
    row rigidly): a window over several, as a tap's rail over its
    contacts' metal that it joins below the layer, binds its pin to
    whichever its landing comes to touch, which the solve places; by one
    cut where one via joins it and that via's room, as the single-cut pass
    drew it (``first.drawn``, before any cut is realized), is one cut. The
    realization's cuts count for nothing, nor do shapes that the solve
    brings to touch, a row's and another's among them."""
    parent: dict[tuple[str, ...], tuple[str, ...]] = {}

    def find(key: tuple[str, ...]) -> tuple[str, ...]:
        while parent.setdefault(key, key) != key:
            key = parent[key]
        return key

    def join(a: tuple[str, ...], b: tuple[str, ...]) -> None:
        parent[find(a)] = find(b)

    def standing(name: str) -> str:
        node = nodes[name]
        while isinstance(node, Via) and node.at is not None:
            node = nodes[node.at]
        return node.name

    for s in graph.segments:
        join((standing(s.start), s.layer), (standing(s.end), s.layer))
    for n in graph.nodes:
        if isinstance(n, Via) and n.on is not None:
            join((standing(n.name), n.bottom), (standing(n.on[0]), n.bottom))
    for a in graph.accesses:
        pin = nodes[a.pin]
        if isinstance(pin, Pin) and pin.source in pins:
            layer = pins[pin.source].layer
            join((standing(a.pin), layer), (standing(a.landing), layer))
    native, single = snapshot.native_rows, single_nets(snapshot.stated)
    owners = native.owners if native is not None else {}
    anchors = native.anchors if native is not None else {}
    by_row: dict[tuple[str, str], list[Shape]] = {}
    for shape in snapshot.shapes:
        by_row.setdefault((shape.layer, owners.get(shape, "")), []).append(shape)
    pieces = {
        key: cut_connections.pieces([s.rect for s in shapes], [s.net for s in shapes])
        for key, shapes in by_row.items()
    }
    for n in graph.nodes:
        if isinstance(n, Pin) and n.source in pins:
            window = pins[n.source]
            key = (window.layer, anchors.get(n.source, ""))
            touched = {
                str(pieces[key][i])
                for i, shape in enumerate(by_row.get(key, ()))
                if shape.net == window.net and shape.rect.overlaps(window.rect)
            }
            if len(touched) == 1:
                join((n.name, window.layer), ("$native", *key, touched.pop()))
    rooms: dict[tuple[str, str], int] = {}
    for owner, shape in first.drawn:
        if tech.is_cut(shape.layer) and isinstance(nodes.get(owner), Via):
            rooms[owner, shape.layer] = rooms.get((owner, shape.layer), 0) + 1
    joined: dict[tuple[str, tuple[str, ...], tuple[str, ...]], list[str]] = {}
    for n in graph.nodes:
        if not isinstance(n, Via) or first.nets.get(n.name) in single:
            continue
        bottom = n.bottom
        for cut in tech.stack(n.bottom, n.top):
            low, bottom = bottom, cut.above
            key = (
                cut.name,
                find((standing(n.name), low)),
                find((standing(n.name), bottom)),
            )
            joined.setdefault(key, []).append(n.name)
    found: dict[str, set[str]] = {}
    for (cut_name, _, _), vias in joined.items():
        if len(vias) == 1 and rooms.get((vias[0], cut_name), 1) == 1:
            found.setdefault(vias[0], set()).add(cut_name)
    return found


def stated_vias(
    snapshot: Snapshot,
    graph: Graph,
    first: FirstPass,
    nodes: Mapping[str, Node],
    targets: Collection[str],
) -> frozenset[str]:
    """The vias of ``graph`` that the block states keep one cut
    (`Layout.single_cuts`'s ``at``), which the lowering makes no room at,
    and which `drew` notes as found for `Layout.finish`, which refuses a
    name that no lowering that drew found. A LayoutError for a name of
    ``graph``'s that isn't a
    via, a via that isn't on the statement's nets, as the first solve
    drew it, and one of ``targets``, which make a connection by one cut,
    whose mirror image among them, as the lowering takes them alike
    (`mirror_groups`), the block doesn't name too."""
    single = single_vias(snapshot.stated)
    if not single:
        return frozenset()
    kinds = {
        **{n.name: f"a {type(n).__name__.lower()}" for n in graph.nodes},
        **{s.name: "a wire" for s in graph.segments},
        **{a.name: "an access" for a in graph.accesses},
    }
    name = snapshot.schematic.name
    found = frozenset(v for v in single if v in kinds)
    for via in sorted(found):
        statement = single[via]
        if not isinstance(nodes.get(via), Via):
            raise LayoutError(
                f"{name}: {statement}: {via} is {kinds[via]} of the routing, not a via"
            )
        net = first.nets.get(via, "")
        if net not in statement.nets:
            raise LayoutError(
                f"{name}: {statement}: {via} is a via of {net}, not of the "
                "statement's nets"
            )
    named = [v for v in targets if v in found]
    if named:
        groups = mirror_groups(graph, targets)
        for via in sorted(named):
            images = sorted(
                w for w, g in groups.items() if g == groups[via] and w not in found
            )
            if images:
                one = len(images) == 1
                raise LayoutError(
                    f"{name}: {single[via]}: names {via} but not its mirror "
                    f"{'image' if one else 'images'} {' and '.join(images)}, "
                    f"at which the lowering would make room for a second cut: "
                    f"name {'it' if one else 'them'} too, as mirror images take "
                    "their cuts alike"
                )
    return found


def drew(
    tech: Tech,
    drawn: DrawnGraph,
    stated: frozenset[str],
    two: frozenset[str] = frozenset(),
) -> DrawnGraph:
    """``drawn``, a lowering that drew, with the vias of ``stated`` found,
    and the cuts that they drew, which `finish` records in the cell for the
    redundant cuts' check, and those that statements of two cuts name
    (``two``) found, in what its caller applies (`Layout.apply`, which
    counts it for `Layout.state` and `Layout.finish`)."""
    if not stated and not two:
        return drawn
    cuts = {c.name for c in tech.rules.cuts}
    return replace(
        drawn,
        routed=replace(
            drawn.routed,
            vias_found=stated | two,
            named_cuts=tuple(
                NamedCut(owner, shape)
                for owner, shape in drawn.shapes
                if owner in stated and shape.layer in cuts
            ),
        ),
    )


def mirror_groups(graph: Graph, targets: Collection[str]) -> dict[str, str]:
    """Each of ``targets``, vias, with the name of its group: the vias that
    a correspondence of the graph's pairs, which take their cuts alike, as
    the IR states them alone, never a drawing (decisions/authored_routing.md,
    "A via's group follows from the IR by a fixed rule, ...")."""
    parent = {v: v for v in targets}

    def find(v: str) -> str:
        while parent[v] != v:
            parent[v] = parent[parent[v]]
            v = parent[v]
        return v

    for c in graph.correspondences:
        for a, b in c.pairs:
            if a in parent and b in parent:
                ra, rb = find(a), find(b)
                if ra != rb:
                    parent[max(ra, rb)] = min(ra, rb)
    return {v: find(v) for v in targets}


def coupled_groups(
    graph: Graph, nodes: Mapping[str, Node], groups: Mapping[str, str]
) -> dict[str, str]:
    """Mirror groups with a crossing's cut choices held together too: a
    room taken at one end's lifts alone could change their overlap with
    the crossing's pads differently on the two nets, even though each lift
    still mirrors its image. And the vias of an access's envelope, its
    landing and those on its collector's track, which its bounds by the
    native metal in its lane take together (`graph_footprints._accesses_bounded`),
    each way of one choice of theirs bounding them as drawn."""
    parent = {g: g for g in groups.values()}

    def find(g: str) -> str:
        while parent[g] != g:
            parent[g] = parent[parent[g]]
            g = parent[g]
        return g

    envelopes = [[a.landing, *a.envelope] for a in graph.accesses]
    for together in (*_crossing_groups(graph, nodes), *envelopes):
        members = [groups[v] for v in together if v in groups]
        for a, b in pairwise(members):
            ra, rb = find(a), find(b)
            parent[max(ra, rb)] = min(ra, rb)
    return {v: find(g) for v, g in groups.items()}


def _crossing_groups(graph: Graph, nodes: Mapping[str, Node]) -> list[list[str]]:
    """Vias whose cut choices a crossing takes together: its two vias at
    opposite ends of mirrored segments, and the lifts on their shared
    metal at all four ends, grouped by their bottom and top layers.
    These are choices of cuts, not new correspondences of coordinates."""

    def point(name: str) -> str:
        node = nodes[name]
        while isinstance(node, Via) and node.at is not None:
            node = nodes[node.at]
        return node.name

    at: dict[str, dict[tuple[str, str], list[str]]] = {}
    for node in graph.nodes:
        if not isinstance(node, Via):
            continue
        at.setdefault(point(node.name), {}).setdefault(
            (node.bottom, node.top), []
        ).append(node.name)
    segments = {
        (s.layer, frozenset((point(s.start), point(s.end)))): s for s in graph.segments
    }
    together: list[list[str]] = []
    seen: set[frozenset[str]] = set()
    for c in graph.correspondences:
        pairs = [(point(a), point(b)) for a, b in c.pairs]
        images = dict((*pairs, *((b, a) for a, b in pairs)))
        for s in graph.segments:
            start, end = point(s.start), point(s.end)
            if start not in images or end not in images:
                continue
            ends = (start, end, images[start], images[end])
            if len(set(ends)) != 4:
                continue
            mate = segments.get((s.layer, frozenset(ends[2:])))
            if mate is None or frozenset((s.name, mate.name)) in seen:
                continue
            seen.add(frozenset((s.name, mate.name)))
            pads = [at.get(end, {}) for end in ends]
            kinds = {kind for p in pads for kind in p if s.layer in kind}
            crossing = False
            for kind in kinds:
                present = tuple(bool(p.get(kind)) for p in pads)
                if present in ((True, False, False, True), (False, True, True, False)):
                    together.append([v for p in pads for v in p.get(kind, ())])
                    crossing = True
            if crossing:
                for kind in kinds:
                    if all(p.get(kind) for p in pads):
                        together.append([v for p in pads for v in p[kind]])
    return together


def _wire_axis(
    graph: Graph, nodes: Mapping[str, Node], vias: Sequence[str]
) -> str | None:
    """The axis that the wires of ``vias``, a group's, all run along, as the
    graph states them, those that end at each via or at the point where it
    stands: "x" or "y", or None where they run along both or none."""

    def point(name: str) -> str:
        node = nodes[name]
        while isinstance(node, Via) and node.at is not None:
            node = nodes[node.at]
        return node.name

    at = {point(v) for v in vias} | set(vias)
    axes = {
        "x" if s.horizontal else "y"
        for s in graph.segments
        if s.start in at or s.end in at or point(s.start) in at or point(s.end) in at
    }
    return axes.pop() if len(axes) == 1 else None


def _line_axis(
    tech: Tech,
    graph: Graph,
    nodes: Mapping[str, Node],
    pins: Mapping[str, Shape],
    vias: Sequence[str],
    cuts: Collection[str],
) -> str | None:
    """The axis of the line that a group's cuts stand on, which two cuts
    along continue, and two across make a short line that ends at each
    cut, each end a pad that the PDK's end-pad guideline asks for; None
    where it asks for none at ``cuts`` (`Tech.end_pad_layers`). By the
    group's first via and its lowest cut, from the IR alone: an access's
    landing along its escape, up or down; a via at a pin on the cut's
    layers along the pin's longer side; one on a track along it; else along
    the wires that meet it on the cut's lower layer, or its upper, where
    they run one way; else the lower layer's usual way."""
    if not any(tech.end_pad_layers(cut) for cut in cuts):
        return None
    via = nodes[vias[0]]
    assert isinstance(via, Via)
    cut = tech.stack(via.bottom, via.top)[0]
    low = next(layer for layer in cut.below if layer in tech.conductors)
    if low == via.bottom and any(a.landing == via.name for a in graph.accesses):
        return "y"
    at = nodes.get(via.at) if via.at is not None else None
    pin = pins.get(at.source) if isinstance(at, Pin) else None
    if pin is not None and pin.layer in (low, cut.above):
        return "x" if pin.rect.width >= pin.rect.height else "y"
    if via.on is not None and low == via.bottom:
        return "x"
    points = {via.name, *((via.at,) if via.at is not None else ())}
    for layer in (low, cut.above):
        axes = {
            "x" if s.horizontal else "y"
            for s in graph.segments
            if s.layer == layer and (s.start in points or s.end in points)
        }
        if len(axes) == 1:
            return axes.pop()
    return "x" if primitives._default_horizontal(tech, low) else "y"


def way(option: Sequence[tuple[str, str | None]]) -> str | None:
    """An option of a choice of cuts as the kind's way that it takes: one
    cut (None), or two along "x" or "y", alike at each cut."""
    return option[0][1]


def every_way(choice: CutChoice) -> CutChoice:
    """``choice`` as the decide pass takes it: its options every way of its
    cuts, two along x, two along y and one, and those that its own don't
    hold, which a statement or the kind's mode leaves out, left out of the
    solve; so that what the lowering reads before the solve, the pads'
    footprints and sides, the runs' least lengths and the proofs of the
    orders, is the same whether a statement gives the choice's value or
    not, read by the groups that the vias form without statements where
    `single_cuts` splits one (`free_groups`; decisions/authored_routing.md,
    "The lowering's input, the IR and the statements, ...")."""
    cuts = [cut for cut, _ in choice.options[0]]
    ways = {way(o) for o in choice.options}
    return replace(
        choice,
        options=tuple(tuple((cut, way) for cut in cuts) for way in ("x", "y", None)),
        left_out=frozenset(w for w in ("x", "y", None) if w not in ways),
    )


def axes_of(
    option: Sequence[tuple[str, str | None]], cuts: Collection[str]
) -> dict[str, str]:
    """The axes of ``option``'s two cuts at those of ``cuts``, by cut: the
    cuts that it keeps at one stand out."""
    return {cut: axis for cut, axis in option if cut in cuts and axis is not None}
