"""The arrays' rule in the one solve (decisions/authored_routing.md, "Where
the lowering's cuts make a cluster ..."): the pairs of vias that it holds
apart, selected in the discovery problem, and the check of the drawn cuts
that the PDK's decks would read as an array."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import replace
from functools import reduce
from itertools import combinations, product
from math import gcd

import numpy as np
from scipy import ndimage

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.graph_rows import OrderSpaces, order_differences
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint
from ic.ledare.layout.routing.lowering.proofs import separated
from ic.ledare.layout.routing.lowering.results import Clusters, CutChoice
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk_pb2


def _cut_gaps(a: Rect, b: Rect) -> tuple[int, int]:
    """How far apart two cuts are along x and along y: negative along an
    axis where they overlap, so that they face each other across the
    other."""
    return (max(b.x0 - a.x1, a.x0 - b.x1), max(b.y0 - a.y1, a.y0 - b.y1))


def _cut_distance(a: Rect, b: Rect) -> float:
    """How far apart two cuts are, corner to corner, as a space check
    measures them."""
    dx = max(b.x0 - a.x1, a.x0 - b.x1, 0)
    dy = max(b.y0 - a.y1, a.y0 - b.y1, 0)
    return (dx * dx + dy * dy) ** 0.5


def _closed(rects: Sequence[Rect], half: int) -> list[int]:
    """Which of the clusters that growing ``rects`` by ``half`` each way,
    merging them and shrinking them back by as much makes each of them
    stands in, numbered from 0: a morphological closing, computed on the
    grid that their coordinates share, where a cut is joined to another
    across a gap of at most twice ``half`` that they face, or through what
    other cuts' grown squares fill between them, but not where their grown
    squares meet only at a corner."""
    x0 = min(r.x0 for r in rects) - 2 * half
    y0 = min(r.y0 for r in rects) - 2 * half
    step = reduce(
        gcd,
        (v for r in rects for v in (r.x0 - x0, r.y0 - y0, r.x1 - x0, r.y1 - y0)),
        half,
    )
    width = (max(r.x1 for r in rects) + 2 * half - x0) // step
    height = (max(r.y1 for r in rects) + 2 * half - y0) // step
    grown = np.zeros((width, height), dtype=np.uint8)
    k = half // step
    for r in rects:
        grown[
            (r.x0 - x0) // step - k : (r.x1 - x0) // step + k,
            (r.y0 - y0) // step - k : (r.y1 - y0) // step + k,
        ] = 1
    shrunk = ndimage.minimum_filter1d(grown, 2 * k + 1, axis=0, mode="constant")
    shrunk = ndimage.minimum_filter1d(shrunk, 2 * k + 1, axis=1, mode="constant")
    labels, _ = ndimage.label(shrunk)
    return [int(labels[(r.x0 - x0) // step, (r.y0 - y0) // step]) - 1 for r in rects]


def _cluster_gaps(
    tech: Tech, cuts: Sequence[tuple[str, Shape]]
) -> dict[tuple[str, frozenset[str]], int]:
    """The gaps that ``cuts``, each with its via's name ("" for one drawn
    before the lowering), ask between vias where the descriptor says how
    the PDK's decks read cuts as one array (`Cut.array_reach_nm`): each
    layer's cuts in the clusters that growing them by half the reach,
    merging them and shrinking them back makes (`_closed`), as the decks
    make them; a cluster of as many cuts as an array of `array_cuts` both
    ways, at least `array_extent_nm` across both ways, an array; every cut
    at most the reach from one of an array's, either way, transitively,
    held to the array's space, corner to corner; and where two of those
    stand nearer than it, each two of their vias whose cuts stand at most
    the reach apart either way ask a gap: the array's space where both
    keep it among their own cuts, so that they are one array at its space;
    else a grid step past the reach, which parts them. Cuts drawn before
    the lowering count, and ask nothing of it. Contacts ask nothing: the
    rows keep their own arrays, and a guard ring's column its contacts
    from them (rows/rings.py)."""
    by: dict[str, list[tuple[str, Rect]]] = defaultdict(list)
    for owner, shape in cuts:
        if (
            tech.is_cut(shape.layer)
            and shape.layer != "contact"
            and tech.cut(shape.layer).array_reach_nm
        ):
            by[shape.layer].append((owner, shape.rect))
    found: dict[tuple[str, frozenset[str]], int] = {}
    for layer, placed in by.items():
        cut = tech.cut(layer)
        n, space, reach = cut.array_cuts, cut.array_space_nm, cut.array_reach_nm
        extent = cut.array_extent_nm
        # Cuts at most the reach apart stand in neighbouring cells.
        cell = reach + cut.size_nm
        cells: dict[tuple[int, int], list[int]] = defaultdict(list)
        for i, (_, r) in enumerate(placed):
            cells[(r.x0 // cell, r.y0 // cell)].append(i)
        near = list(range(len(placed)))

        def root(i: int) -> int:
            while near[i] != i:
                near[i] = near[near[i]]
                i = near[i]
            return i

        # The pairs at most the reach apart either way, which hold a
        # cluster's every closing cluster too.
        pairs: list[tuple[int, int]] = []
        for (cx, cy), members in cells.items():
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    for j in cells.get((cx + dx, cy + dy), ()):
                        for i in members:
                            if (
                                i < j
                                and max(_cut_gaps(placed[i][1], placed[j][1])) <= reach
                            ):
                                pairs.append((i, j))
                                near[root(i)] = root(j)
        components: dict[int, list[int]] = defaultdict(list)
        for i in range(len(placed)):
            components[root(i)].append(i)
        held = set()
        for key, members in components.items():
            box = Rect.bounding(placed[i][1] for i in members)
            if len(members) < n * n or box.width < extent or box.height < extent:
                continue
            closed: dict[int, list[int]] = defaultdict(list)
            for i, c in zip(
                members, _closed([placed[i][1] for i in members], reach // 2)
            ):
                closed[c].append(i)
            for group in closed.values():
                inner = Rect.bounding(placed[i][1] for i in group)
                if len(group) >= n * n and min(inner.width, inner.height) >= extent:
                    held.add(key)
        under = {
            root(i)
            for i, j in pairs
            if root(i) in held and _cut_distance(placed[i][1], placed[j][1]) < space
        }
        if not under:
            continue
        # The vias whose own cuts stand nearer than the array's space.
        tight = {
            placed[i][0]
            for i, j in pairs
            if placed[i][0] == placed[j][0]
            and _cut_distance(placed[i][1], placed[j][1]) < space
        }
        for i, j in pairs:
            a, b = placed[i][0], placed[j][0]
            if root(i) not in under or a == b or not a or not b:
                continue
            need = reach + tech.grid if a in tight or b in tight else space
            pair = (layer, frozenset((a, b)))
            found[pair] = max(found.get(pair, 0), need)
    return found


def _array_rule(
    tech: Tech,
    constraints: Constraints,
    footprints: Sequence[Footprint],
) -> Clusters:
    """The pairs of vias that the arrays' rule holds apart, selected before
    the solve (decisions/authored_routing.md, "Where the lowering's cuts
    make a cluster ..."), on each cut layer whose array the descriptor
    describes (`Cut.array_reach_nm`): a via whose own cuts are an array,
    `array_cuts` by `array_cuts` or more, with every via whose cuts the
    differences don't prove more than the reach from its own; and two vias
    whose cuts a width makes a block of two by two or more, as no other
    via's cuts stand in the solve, where the differences don't prove them
    more than the reach apart, and the blocks so joined, transitively, hold
    `array_cuts` squared cuts or more. Each via's cuts stand at every
    room's, a single cut's grown to two along either axis, and the
    differences are the discovery problem's (`selected`), so that no
    statement changes the pairs."""
    by: dict[str, dict[str, list[Footprint]]] = defaultdict(lambda: defaultdict(list))
    for f in footprints:
        if (
            tech.is_cut(f.layer)
            and f.layer != "contact"
            and tech.cut(f.layer).array_reach_nm
        ):
            by[f.layer][f.owner].append(f)
    pairs: set[tuple[str, frozenset[str]]] = set()
    gaps: dict[str, tuple[int, int]] = {}
    tight: set[tuple[str, str]] = set()
    for layer, vias in by.items():
        cut = tech.cut(layer)
        gaps[layer] = (cut.array_space_nm, cut.array_reach_nm + tech.grid)
        tight |= {
            (v, layer) for v, fs in vias.items() if _tight(fs, cut.array_space_nm)
        }
        pairs |= {(layer, pair) for pair in _arrays_near(tech, constraints, vias, cut)}
    return Clusters(frozenset(pairs), gaps, frozenset(tight))


def selected(
    constraints: Constraints,
    graph: Graph,
    spaces: OrderSpaces,
    held: Collection[SpatialOrder],
    footprints: Sequence[Footprint],
    choices: Sequence[CutChoice],
) -> OrderSpaces:
    """``spaces`` with the vias that the arrays' rule holds apart
    (`_array_rule`), selected in the discovery problem, which
    ``constraints`` hold now (decisions/authored_routing.md, "The lowering's
    input, the IR and the statements, ..."), held by the rooms of
    ``choices`` (`Clusters.held`): the gaps that the rule holds, its
    result, aren't among them, so the graph's orders but ``held``'s that
    keep two of its vias' cuts apart are stated again with them."""
    clustered = _array_rule(spaces.tech, constraints, footprints)
    spaces = spaces._replace(clustered=clustered.held(choices))
    vias = {v for _, pair in clustered.pairs for v in pair}
    for i, order in enumerate(graph.orders):
        if order not in held and any(
            f.owner in vias for item in order.items for f in spaces.extents[item]
        ):
            for difference in order_differences(spaces, order, order.label(i)):
                constraints.add(*difference)
    return spaces


def _tight(cuts: Sequence[Footprint], space: int) -> bool:
    """Whether a via's ``cuts`` on a layer, at its point, stand nearer than
    an array's ``space`` among themselves."""
    return any(
        _cut_distance(_offsets(a), _offsets(b)) < space
        for a, b in combinations(cuts, 2)
        if a.x0.variable == b.x0.variable and a.y0.variable == b.y0.variable
    )


def _offsets(f: Footprint) -> Rect:
    """``f``'s rectangle about its variables."""
    return Rect(f.x0.offset, f.y0.offset, f.x1.offset, f.y1.offset)


def _arrays_near(
    tech: Tech,
    constraints: Constraints,
    vias: Mapping[str, Sequence[Footprint]],
    cut: pdk_pb2.Cut,
) -> set[frozenset[str]]:
    """The pairs of ``vias``, each a via's cuts on one cut layer, that the
    arrays' rule holds there (`_array_rule`)."""
    n, reach = cut.array_cuts, cut.array_reach_nm

    def extent(fs: Sequence[Footprint]) -> int:
        """How many cuts it has, across or up, the fewer."""
        across = {(f.x0.variable, f.x0.offset) for f in fs}
        up = {(f.y0.variable, f.y0.offset) for f in fs}
        return min(len(across), len(up))

    def box(fs: Sequence[Footprint]) -> Footprint:
        """Its cuts' box, a single cut's grown to two along either axis,
        as every room's."""
        f = fs[0]
        grow = (cut.size_nm + cut.space_nm + 1) // 2 if len(fs) == 1 else 0
        return replace(
            f,
            x0=Expr(f.x0.variable, min(g.x0.offset for g in fs) - grow),
            y0=Expr(f.y0.variable, min(g.y0.offset for g in fs) - grow),
            x1=Expr(f.x1.variable, max(g.x1.offset for g in fs) + grow),
            y1=Expr(f.y1.variable, max(g.y1.offset for g in fs) + grow),
        )

    blocks = {v for v, fs in vias.items() if extent(fs) >= 2}
    arrays = {v for v in blocks if extent(vias[v]) >= n}
    boxes = {v: box(fs) for v, fs in vias.items()}

    def near(a: str, b: str) -> bool:
        return not separated(constraints, boxes[a], boxes[b], reach + tech.grid)

    found = {
        frozenset((a, b)) for a in sorted(arrays) for b in vias if b != a and near(a, b)
    }
    small = sorted(blocks)
    parent = {v: v for v in small}

    def root(v: str) -> str:
        while parent[v] != v:
            parent[v] = parent[parent[v]]
            v = parent[v]
        return v

    joined = [(a, b) for a, b in combinations(small, 2) if near(a, b)]
    for a, b in joined:
        parent[root(b)] = root(a)
    count: dict[str, int] = defaultdict(int)
    for v in small:
        count[root(v)] += len(vias[v])
    return found | {frozenset(ab) for ab in joined if count[root(ab[0])] >= n * n}


def check_clusters(
    tech: Tech, cuts: Sequence[tuple[str, Shape]], before: Sequence[Shape]
) -> None:
    """Refuse, as the lowering's fault, the drawn ``cuts``, each with its
    via's name, where the PDK's decks would read some of them, with those
    drawn ``before`` the lowering, as an array under its space
    (`_cluster_gaps`) and two of its vias stand nearer than the gap that the
    arrays' rule asks (decisions/authored_routing.md, "Where the lowering's
    cuts make a cluster ..."): the rule's selection before the solve didn't
    hold them, and the lowering never solves again for it."""
    asked = _cluster_gaps(tech, [*cuts, *(("", shape) for shape in before)])
    by: dict[tuple[str, str], list[Rect]] = defaultdict(list)
    for owner, shape in cuts:
        by[(owner, shape.layer)].append(shape.rect)
    reach = {layer: tech.cut(layer).array_reach_nm for layer, _ in asked}
    unheld = sorted(
        (layer, sorted(pair), gap)
        for (layer, pair), gap in asked.items()
        if not all(
            _cut_distance(r, q) >= gap
            if gap <= reach[layer]
            else max(_cut_gaps(r, q)) >= gap
            for r, q in product(*(by[(v, layer)] for v in sorted(pair)))
        )
    )
    if unheld:
        raise LayoutError(
            f"{tech.name}'s decks would read the lowering's cuts as an array under "
            "its space, where the arrays' rule held no gap between the vias, a "
            f"fault of the lowering: {unheld}"
        )
