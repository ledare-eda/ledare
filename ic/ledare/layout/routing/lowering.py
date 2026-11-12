"""Realize explicit routing on placed native terminals and obstacles.

No topology, layer or obstacle-side search is performed here, but for the
side of a matched device's gate that a shape stands on where a statement of
the same metal keeps the routing off the gates (graph.SameMetal), and where
along a row of them a shape crosses where it covers them alike, which the
metric solve chooses as it chooses a coordinate.
"""

from __future__ import annotations

from bisect import bisect_right
from collections import defaultdict
from collections.abc import (
    Callable,
    Collection,
    Iterable,
    Iterator,
    Mapping,
    Sequence,
)
from dataclasses import dataclass, field, replace
from functools import partial, reduce
from itertools import chain, combinations, pairwise, product
from math import gcd, prod
from typing import NamedTuple

import numpy as np
from scipy import ndimage

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import abutment, cut_room, primitives
from ic.ledare.layout.cell import NamedCut, Shape
from ic.ledare.layout.geometry import Rect, covered, union_area
from ic.ledare.layout.layout import Layout, LayoutError, Routed, Snapshot
from ic.ledare.layout.routing.constraints import Constraints, Difference
from ic.ledare.layout.routing.graph import (
    AccessBound,
    Boundary,
    Graph,
    Junction,
    NativeAccess,
    Node,
    Pin,
    Segment,
    Side,
    Spacing,
    Via,
    Width,
)
from ic.ledare.layout.routing.metric import (
    BINARY,
    CHOICE,
    BoxDependent,
    Conflict,
    ConstraintError,
    Determined,
    FrameGap,
    Room,
    Row,
    RowGap,
    Unanchored,
    UnspecifiedGeometry,
    WorkLimit,
)
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.transforms import transformed_side
from ic.ledare.layout.rows import native as native_rows
from ic.ledare.layout.rows.native import (
    AtLeast,
    NativeFrame,
    NativeRow,
    NativeRows,
    Stepped,
)
from ic.ledare.layout.spacing import capacitor_spaces, layer_space, plate_obstacles
from ic.ledare.layout.tech import Tech
from ic.ledare.layout.techniques import (
    COVERING,
    EQUAL_METAL,
    AllowUnrelatedConductors,
    LeastSpaces,
    Ordered,
    SameMetal,
    Spaced,
    TwoCuts,
    covered_area,
    least_spacing,
    spaced,
    spacing_problem,
    stated_problem,
    unequal_shares,
    widened,
    width_problem,
)
from ic.ledare.layout.techniques import gates as techniques_gates
from ic.ledare.pdk import pdk_pb2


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
    # For a fill, the routing objects whose shapes it joins, which a lack
    # of its proof names, so that an order between them and what it lacks
    # apart from can give the fill room (`_check_separation`).
    of: tuple[str, ...] = ()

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
    need = high.offset - low.offset + gap
    distance = constraints.distance(high.variable, low.variable)
    if distance is not None and distance >= need:
        return True
    if not metric:
        return False
    distance = constraints.bound(high.variable, low.variable)
    return distance is not None and distance >= need


@dataclass(frozen=True)
class _Least:
    """The distance that a spacing asks between two nets' shapes on a
    layer, and the spacing, as a reason names it."""

    distance: int
    by: str


# By the two nets and the layer.
_Spaced = Mapping[tuple[frozenset[str], str], _Least]


class _Asked(dict[tuple[frozenset[str], str], _Least]):
    """What spacings ask between two nets on a metal (`_spaced`), and the
    space at which the layout draws any two nets' metal apart, its drawn
    space by metal (`drawn`, `Tech.relaxed_space`), where no `least_spaces`
    statement (`least`) lets them stand at the least."""

    def __init__(self) -> None:
        super().__init__()
        self.drawn: dict[str, int] = {}
        self.least: tuple[LeastSpaces, ...] = ()
        # What `_least` finds between two nets on a layer: the proof asks it
        # of millions of pairs.
        self.found: dict[tuple[str, str, str], _Least | None] = {}

    def __bool__(self) -> bool:
        return bool(self.drawn) or len(self) > 0

    def between(self, tech: Tech, layer: str, a: str, b: str) -> int:
        """The space at which the layout draws nets `a`'s and `b`'s shapes
        apart on `layer`: its drawn space between two nets, where no
        statement lets them stand at the least; else the least."""
        drawn = self.drawn.get(layer)
        if (
            drawn is None
            or not a
            or not b
            or a == b
            or any(s.covers(a, b, layer) for s in self.least)
        ):
            return tech.space(layer)
        return drawn


# Why two nets' shapes stand further apart than the least.
DRAWN = "Ledare's relaxed space, which least_spaces(...) would let stand at the least"


def _spaced(
    tech: Tech, spacings: Sequence[Spacing], statements: Sequence[LeastSpaces] = ()
) -> _Asked:
    """What ``spacings`` ask, by the two nets and the metal (m2 and up): the
    largest distance that any of them asks there; and the layout's drawn
    space between any two nets on each metal, Ledare's relaxed space
    (`Tech.relaxed_space`) on a PDK that gives the figure, but where a
    `least_spaces` statement (`statements`) lets them stand at the least."""
    found = _Asked()
    found.least = tuple(statements)
    for layer in tech.metals:
        relaxed = tech.relaxed_space(layer)
        if relaxed is not None:
            found.drawn[layer] = relaxed
    for spacing in spacings:
        by = (
            spacing.name
            if spacing.name.startswith("spacing(")
            else f"spacing {spacing.name}"
        )
        for layer in tech.metals[1:]:
            least = _Least(least_spacing(tech, layer, spacing.times), by)
            for a in spacing.a:
                for b in spacing.b:
                    key = (frozenset((a, b)), layer)
                    if key not in found or found[key].distance < least.distance:
                        found[key] = least
    return found


def _least(spaced: _Spaced, a: Footprint, b: Footprint) -> _Least | None:
    """What a spacing asks between two shapes: on one layer, of the nets it
    keeps apart; or, where that is less, the layout's drawn space between
    two nets (`_Asked.drawn`)."""
    if a.layer != b.layer:
        return None
    if not isinstance(spaced, _Asked):
        return spaced.get((frozenset((a.net, b.net)), a.layer)) if spaced else None
    key = (a.layer, a.net, b.net)
    if key in spaced.found:
        least = spaced.found[key]
    else:
        least = spaced.found[key] = _asked(spaced, a.layer, a.net, b.net)
    return least


def _asked(spaced: _Asked, layer: str, a: str, b: str) -> _Least | None:
    """What `_least` finds between nets `a` and `b` on `layer`: what a
    spacing asks, or the drawn space between two nets where that is more
    and no `least_spaces` statement covers them."""
    found = spaced.get((frozenset((a, b)), layer))
    if not a or not b or a == b:
        return found
    drawn = spaced.drawn.get(layer)
    if (
        drawn is not None
        and (found is None or found.distance < drawn)
        and not any(s.covers(a, b, layer) for s in spaced.least)
    ):
        return _Least(drawn, DRAWN)
    return found


@dataclass(frozen=True)
class _Clusters:
    """The arrays' rule as the one solve holds it (decisions/
    authored_routing.md, "Where the lowering's cuts make a cluster ..."):
    the pairs of vias, by cut layer, that it holds apart, which it selects
    before the solve (`_array_rule`); each such layer's array's space and
    a grid step past its reach (``gaps``); and the vias whose own cuts on
    a layer stand nearer than the array's space, by via and layer
    (``tight``): a width's block of cuts, and in a pass, a via that it
    holds at a room of two (`held`)."""

    pairs: frozenset[tuple[str, frozenset[str]]] = frozenset()
    gaps: Mapping[str, tuple[int, int]] = field(default_factory=dict)
    tight: frozenset[tuple[str, str]] = frozenset()

    def gap(
        self, a: Footprint, b: Footprint, tight: Collection[tuple[str, str]] = ()
    ) -> int:
        """The gap that the rule holds between ``a`` and ``b``, two cuts of
        different vias on one layer, or 0: the array's space where both keep
        it among their own cuts, else a grid step past the reach, ``tight``
        held at a room of two here too."""
        if a.layer != b.layer or a.owner == b.owner:
            return 0
        if (a.layer, frozenset((a.owner, b.owner))) not in self.pairs:
            return 0
        space, past = self.gaps[a.layer]
        held = (a.owner, a.layer), (b.owner, b.layer)
        if any(t in self.tight or t in tight for t in held):
            return past
        return space

    def held(self, choices: Sequence[_CutChoice]) -> _Clusters:
        """The rule where each of ``choices`` with one option takes it: the
        vias that it holds at a room of two tight on the cuts of its
        room."""
        tight = {
            (via, cut)
            for c in choices
            if len(c.options) == 1
            for via, cuts in c.members
            for cut, way in c.options[0]
            if way is not None and cut in cuts
        }
        return replace(self, tight=self.tight | tight)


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
) -> _Clusters:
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
    differences are the discovery problem's (`_selected`), so that no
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
    return _Clusters(frozenset(pairs), gaps, frozenset(tight))


def _selected(
    constraints: Constraints,
    graph: Graph,
    spaces: _OrderSpaces,
    held: Collection[SpatialOrder],
    footprints: Sequence[Footprint],
    choices: Sequence[_CutChoice],
) -> _OrderSpaces:
    """``spaces`` with the vias that the arrays' rule holds apart
    (`_array_rule`), selected in the discovery problem, which
    ``constraints`` hold now (decisions/authored_routing.md, "The lowering's
    input, the IR and the statements, ..."), held by the rooms of
    ``choices`` (`_Clusters.held`): the gaps that the rule holds, its
    result, aren't among them, so the graph's orders but ``held``'s that
    keep two of its vias' cuts apart are stated again with them."""
    clustered = _array_rule(spaces.tech, constraints, footprints)
    spaces = spaces._replace(clustered=clustered.held(choices))
    vias = {v for _, pair in clustered.pairs for v in pair}
    for i, order in enumerate(graph.orders):
        if order not in held and any(
            f.owner in vias for item in order.items for f in spaces.extents[item]
        ):
            for difference in _order_differences(spaces, order, order.label(i)):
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
        return not _separated(constraints, boxes[a], boxes[b], reach + tech.grid)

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


def _check_clusters(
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


def _separated(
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
        _proven(constraints, low, high, space, metric=False) for low, high in directions
    ) or any(_proven(constraints, low, high, space) for low, high in directions)


@dataclass(frozen=True)
class Lack:
    """Two shapes that the separation proof lacks apart: each one's owner,
    as the lowering names it, and layer; for a fill, one of the objects
    whose shapes it joins (`Footprint.of`), with the fill's owner, else
    "": a fill's lack names the objects whose pads it joins, not the shape
    too near it (`draw`)."""

    first: str
    first_layer: str
    second: str
    second_layer: str
    first_fill: str = ""
    second_fill: str = ""


class Unproven(UnspecifiedGeometry):
    """Every separation that one lowering's proof lacks, in the graph's
    order; the message names the first."""

    def __init__(self, message: str, lacks: Sequence[Lack]) -> None:
        super().__init__(message)
        self.lacks = tuple(lacks)


# The relations that a picture draws between two objects that the
# separation proof can't relate (`Lack`), the orders that the lowering's
# solve takes between them: one, a pair in one line or one column; by line,
# then left to right, a diagonal pair; none where the picture relates them
# not (pictures/expansion.py, ``_order_options``).
Relations = Callable[[Lack], tuple[SpatialOrder, ...]]


@dataclass(frozen=True)
class _Opened:
    """The orders that a picture leaves open, as the solve takes them
    (`_open_orders`): ``stated``, each a pair's one relation, or the one of
    two that holds wherever the coordinates stand; ``choices``, each pair's
    two relations by their binaries, by line first; and the rows that hold
    each relation where its binary is 1."""

    stated: tuple[SpatialOrder, ...] = ()
    choices: tuple[tuple[tuple[str, SpatialOrder], ...], ...] = ()
    rows: tuple[Row, ...] = ()

    @property
    def binaries(self) -> list[str]:
        return [z for options in self.choices for z, _ in options]

    def chosen(self, decided: Mapping[str, int]) -> tuple[SpatialOrder, ...]:
        """The stated orders, and of each choice the relation whose binary
        ``decided`` sets."""
        return (
            *self.stated,
            *(
                next((o for z, o in options if decided.get(z, 0) > 0), options[0][1])
                for options in self.choices
            ),
        )


def _ordered(order: SpatialOrder) -> Ordered:
    """``order``, of two objects, as `order` states it."""
    first, second = order.items
    relation = {
        "left_to_right": "left of",
        "bottom_to_top": "below",
        "top_to_bottom": "above",
    }[order.direction]
    return Ordered(first, second, relation, tuple(order.layers))


def _stated_orders(
    snapshot: Snapshot, graph: Graph, objects: Mapping[str, Rect]
) -> tuple[Graph, tuple[Ordered, ...]]:
    """``graph`` with the orders that the layout states (`order`) between
    two of its objects, or its native objects, among its orders; and those
    statements, which `Layout.finish` refuses where no lowering held them."""
    names = {
        *(n.name for n in graph.nodes),
        *(s.name for s in graph.segments),
        *objects,
    }
    used = tuple(
        s
        for s in snapshot.stated
        if isinstance(s, Ordered) and s.first in names and s.second in names
    )
    stated = tuple(map(_spatial, used))
    return (replace(graph, orders=(*graph.orders, *stated)) if stated else graph), used


def _spatial(s: Ordered) -> SpatialOrder:
    """An order that the layout states (`order`) as the graph holds it, the
    inverse of `_ordered`."""
    return SpatialOrder(
        "left_to_right" if s.relation in ("left of", "right of") else "bottom_to_top",
        (s.first, s.second)
        if s.relation in ("left of", "below")
        else (s.second, s.first),
        layers=s.layers,
    )


def _held_orders(snapshot: Snapshot, graph: Graph) -> tuple[SpatialOrder, ...]:
    """The orders of ``graph`` that the layout states (`order`), which a
    picture's open orders hold at their stated side (`_held_open`)."""
    stated = {_spatial(s) for s in snapshot.stated if isinstance(s, Ordered)}
    return tuple(o for o in graph.orders if o in stated)


def _side(
    order: SpatialOrder,
) -> tuple[frozenset[str], str, tuple[tuple[str, str], ...], frozenset[str]]:
    """An order's pair, axis and side, however its direction is spelt, and
    the layers that it keeps the two apart on, none every layer."""
    return frozenset(order.items), order.axis, order.edges(), frozenset(order.layers)


def _held_open(
    opened: _Opened,
    held: Sequence[SpatialOrder],
    forced: Sequence[SpatialOrder],
    pairs: Sequence[tuple[SpatialOrder, ...]],
    constraints: Constraints,
    spaces: _OrderSpaces,
) -> _Opened:
    """``opened`` with the orders that the layout states (``held``) held at
    their stated side, as the contract's whole choices are pinned
    (decisions/authored_routing.md, "The lowering's input, the IR and the
    statements, ..."): the open orders were found and resolved without
    them, so that none proves a pair apart that the open orders take an
    order for; a choice's other relations barred from the solve, as
    `_every_way` bars a room's, and the others stated after them all
    (`_holding_orders`)."""
    rows, late = _holding_orders(opened, held, forced, pairs)
    for order in late:
        for difference in _order_differences(spaces, order, order.label(0)):
            constraints.add(*difference)
    return replace(opened, stated=(*opened.stated, *late), rows=(*opened.rows, *rows))


def _holding_orders(
    opened: _Opened,
    held: Sequence[SpatialOrder],
    forced: Sequence[SpatialOrder],
    pairs: Sequence[tuple[SpatialOrder, ...]],
) -> tuple[list[Row], list[SpatialOrder]]:
    """How the orders that the layout states (``held``) are held among the
    open orders (``opened``, of the candidates ``forced`` and ``pairs``):
    the rows that bar the other relations of a pair's choice where one of
    them is the stated order, its side and its layers alike (`_side`); and
    the stated orders that stand on their own, after them all: one whose
    side and layers its pair's choice doesn't offer, whose pair resolves to
    another relation or scope, or that holds no pair of the picture's. A
    pair that the pass leaves open, or that the differences rule out, is
    left as it is open."""
    found = {frozenset(o.items) for o in forced} | {
        frozenset(o[0].items) for o in pairs
    }
    stated = {frozenset(o.items): o for o in opened.stated}
    choices = {frozenset(c[0][1].items): c for c in opened.choices}
    rows: list[Row] = []
    late: list[SpatialOrder] = []
    for own in held:
        pair = frozenset(own.items)
        options = choices.get(pair, ())
        barred = [z for z, o in options if _side(o) != _side(own)]
        if len(barred) < len(options):
            why = f"{own.label(0)}: stated {_ordered(own).relation}"
            rows += [Row(((z, 1),), 0, 0, why, tuple(own.items)) for z in barred]
        elif (
            options
            or pair not in found
            or (pair in stated and _side(stated[pair]) != _side(own))
        ):
            late.append(own)
    return rows, late


def _order_terms(
    opened: _Opened, graph: Graph, places: _Places
) -> tuple[list[Row], dict[str, int], list[str]]:
    """The objective's terms of ``opened``'s choices: each taken left to
    right rather than by line counts 1, a choice and its images under the
    graph's correspondences once, its images' binaries held to its own; and
    the graph's order, by line first, each choice by its two items' places
    (decisions/authored_routing.md, "The lowering's objective is
    lexicographic: ..."). The rows that hold the images alike, the
    preference and the ties."""
    by_ends = {frozenset((s.start, s.end)): s.name for s in graph.segments}
    images: list[dict[str, str]] = []
    for c in graph.correspondences:
        image = {a: b for a, b in c.pairs} | {b: a for a, b in c.pairs}
        for s in graph.segments:
            if s.start in image and s.end in image:
                found = by_ends.get(frozenset((image[s.start], image[s.end])))
                if found is not None:
                    image[s.name] = found
        images.append(image)

    def kinds(options: Sequence[tuple[str, SpatialOrder]]) -> dict[bool, str]:
        return {o.direction == "left_to_right": z for z, o in options}

    def key(options: Sequence[tuple[str, SpatialOrder]]) -> list[tuple[object, ...]]:
        return sorted(places.of(item) for item in options[0][1].items)

    choices = sorted(opened.choices, key=key)
    at = {frozenset(options[0][1].items): k for k, options in enumerate(choices)}
    parent = list(range(len(choices)))

    def find(k: int) -> int:
        while parent[k] != k:
            parent[k] = parent[parent[k]]
            k = parent[k]
        return k

    for k, options in enumerate(choices):
        for image in images:
            items = options[0][1].items
            if not all(i in image for i in items):
                continue
            other = at.get(frozenset(image[i] for i in items))
            if (
                other is not None
                and kinds(choices[other]).keys() == kinds(options).keys()
            ):
                a, b = find(k), find(other)
                if a != b:
                    parent[max(a, b)] = min(a, b)
    rows: list[Row] = []
    preference: dict[str, int] = {}
    ties: list[str] = []
    for k, options in enumerate(choices):
        own = kinds(options)
        if find(k) != k:
            first = kinds(choices[find(k)])
            rows += [
                Row(
                    ((z, 1), (first[beside], -1)),
                    0,
                    0,
                    f"the orders of {' and '.join(options[0][1].items)}: as their "
                    "images' under the picture's symmetry",
                    tuple(options[0][1].items),
                )
                for beside, z in own.items()
            ]
            continue
        if True in own:
            preference[own[True]] = 1
            ties.append(own[True])
    return rows, preference, ties


def _open_orders(
    constraints: Constraints,
    forced: Sequence[SpatialOrder],
    pairs: Sequence[tuple[SpatialOrder, ...]],
    differences: Callable[[SpatialOrder], list[Difference]],
    big: int,
    *,
    choose: bool,
) -> _Opened:
    """The orders of `_order_candidates`' pairs in ``constraints``: a pair's
    one relation stated, as the graph's orders are, unless the differences
    rule it out, which leaves the pair for the separation proof to report.
    Of a pair's two relations, those
    that the differences rule out drop out; one left is stated, as is one
    that holds wherever the coordinates stand; two are a choice of the
    solve's where ``choose``, each relation's rows relaxed by as little as
    the differences allow where its binary is 0 (``big`` at most), and
    otherwise left open, for a pass that decides nothing."""
    grid = constraints.grid
    units_big = -(-big // grid)
    stated: list[SpatialOrder] = []
    choices: list[tuple[tuple[str, SpatialOrder], ...]] = []
    rows: list[Row] = []

    def ruled_out(a: str, b: str, distance: int) -> bool:
        ua, ub, units = constraints.unpinned(a, b, distance)
        if ua == ub:
            return units > 0
        back = constraints.distance(ub, ua)
        return back is not None and back + units * grid > 0

    for order in forced:
        found = differences(order)
        if any(ruled_out(a, b, d) for a, b, d, _, _ in found):
            continue
        for difference in found:
            constraints.add(*difference)
        stated.append(order)
    for i, options in enumerate(pairs):
        taken: list[tuple[str, SpatialOrder]] = []
        rows_of: list[Row] = []
        holds: SpatialOrder | None = None
        for k, order in enumerate(options):
            z = f"$binary.order.{i}.{k}"
            rows_k: list[Row] = []
            found = differences(order)
            if any(ruled_out(a, b, d) for a, b, d, _, _ in found):
                continue
            for a, b, distance, why, of in found:
                ua, ub, units = constraints.unpinned(a, b, distance)
                if ua == ub:
                    continue
                low = constraints.distance(ua, ub)
                slack = (
                    units_big if low is None else min(units_big, units - low // grid)
                )
                if slack > 0:
                    rows_k.append(
                        Row(
                            ((ub, 1), (ua, -1), (z, -slack)),
                            units - slack,
                            None,
                            why,
                            of,
                        )
                    )
            if not rows_k:
                holds = order
                break
            taken.append((z, order))
            rows_of += rows_k
        if holds is not None or len(taken) == 1:
            order = holds if holds is not None else taken[0][1]
            for difference in differences(order):
                constraints.add(*difference)
            stated.append(order)
        elif taken and choose:
            rows += rows_of
            rows.append(
                Row(
                    tuple((z, 1) for z, _ in taken),
                    1,
                    None,
                    f"the orders of {' and '.join(taken[0][1].items)}: one of the "
                    "relations that the picture draws between them",
                    tuple(taken[0][1].items),
                )
            )
            choices.append(tuple(taken))
    return _Opened(tuple(stated), tuple(choices), tuple(rows))


@dataclass(frozen=True)
class _Places:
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
        routing shape, by its holder (`_holder`), its layer, its rectangle
        in its holder's frame, pinned or not, and its net's place."""
        if base is None:
            return (0, self.of(f.owner), self.layer(f.layer))
        (dx, dy), r = self.frames.get(f.owner, (0, 0)), base.rect
        box = (r.x0 - dx, r.y0 - dy, r.x1 - dx, r.y1 - dy)
        return (1, self.of(f.owner), self.layer(base.layer), box, self.net(base.net))


def _places(snapshot: Snapshot, graph: Graph) -> _Places:
    """The graph's order for ``graph`` lowered on ``snapshot``'s rows."""
    places = {n.name: i for i, n in enumerate(graph.nodes)}
    places.update({s.name: len(graph.nodes) + i for i, s in enumerate(graph.segments)})
    nets = {n: i for i, n in enumerate(snapshot.schematic.module.netlist.nets)}
    layers: dict[str, int] = {}
    for cut in snapshot.tech.rules.cuts:
        for layer in (*cut.below, cut.name, cut.above):
            layers.setdefault(layer, len(layers))
    native: dict[str, tuple[int, int, tuple[int, int, int, int], int]] = {}
    placed = snapshot.native_rows
    frames = _frames_of(placed)
    if placed is not None:
        rows = {r.declaration.name: k for k, r in enumerate(placed.rows)}
        for name, rect in placed.objects.items():
            if name.startswith("row."):
                role, net = 0, ""
            elif name.startswith("metal."):
                role, net = 2, name.rsplit(".", 1)[1]
            elif name.startswith("native."):
                pin = placed.pins.get(name.removeprefix("native."))
                role = 1 if name.endswith(".rail") else 3
                net = pin.net if pin is not None else ""
            else:
                role, net = 4, ""
            at = rows.get(placed.anchors.get(name, ""), len(placed.rows))
            dx, dy = frames[name]
            native[name] = (
                at,
                role,
                (rect.x0 - dx, rect.y0 - dy, rect.x1 - dx, rect.y1 - dy),
                nets.get(net, len(nets)),
            )
    return _Places(places, native, layers, nets, frames)


def _frames_of(placed: NativeRows | None) -> dict[str, tuple[int, int]]:
    """Where the frame of each of ``placed``'s objects stands, x and y, in
    the layout's: its row's frame's left edge and the row's offset as
    placed, or the layout's origin where no row holds it."""
    if placed is None:
        return {}
    frames = {f.name: f.envelope.x0 for f in placed.frames}
    rows = {r.declaration.name: (frames.get(r.frame, 0), r.offset) for r in placed.rows}
    return {n: rows.get(placed.anchors.get(n, ""), (0, 0)) for n in placed.objects}


def _holder(objects: Mapping[str, Rect], rect: Rect, places: _Places) -> str:
    """The native object that holds a shape drawn before the routing at
    ``rect``: the smallest whose rectangle contains it, by area, the first
    by the native objects' key among those as small (``places``); "existing
    geometry" where none does."""
    containing = [
        (box.area, places.of(name), name)
        for name, box in objects.items()
        if box.x0 <= rect.x0
        and box.y0 <= rect.y0
        and box.x1 >= rect.x1
        and box.y1 >= rect.y1
    ]
    return min(containing)[2] if containing else "existing geometry"


def _order_candidates(
    tech: Tech,
    constraints: Constraints,
    footprints: Sequence[Footprint],
    base: Sequence[Footprint],
    ways: Mapping[str, Mapping[str | None, Sequence[Shape]]],
    spaced: _Spaced,
    clustered: _Clusters,
    one: Callable[[Footprint, Footprint], bool],
    given_orders: Sequence[SpatialOrder],
    relations: Relations,
) -> tuple[list[SpatialOrder], list[tuple[SpatialOrder, ...]]]:
    """The orders that a picture leaves open, a structure pass: every pair
    of shapes that the differences prove apart on none of its four sides, a
    choice via's pad at one cut about its point, with
    the relations that the picture draws between their objects
    (``relations``), merged by the pair of objects, but those that an order
    of the graph's already keeps apart on those layers: those with one
    relation, forced; those with two, by line and left to right."""
    routing: list[Footprint] = []
    for f in footprints:
        if f.owner in ways:
            boxes = [s.rect for s in ways[f.owner].get(None, ()) if s.layer == f.layer]
            if boxes:
                f = _at(
                    f.owner,
                    f.owner,
                    Shape(f.layer, Rect.bounding(boxes), f.net),
                    f.joins,
                )
        routing.append(f)
    constraints.check_differences()
    found: dict[frozenset[str], dict[str, SpatialOrder]] = {}

    def gap_of(a: Footprint, b: Footprint) -> int:
        gap = layer_space(tech, a.layer, b.layer)
        if a.layer != b.layer and not gap:
            return 0
        if a.layer == b.layer and tech.is_conductor(a.layer):
            gap = max(
                gap,
                tech.wide_space(a.layer, _static_width(a)),
                tech.wide_space(b.layer, _static_width(b)),
            )
        least = _least(spaced, a, b)
        if least is not None and least.distance > gap:
            gap = least.distance
        return max(gap, clustered.gap(a, b))

    def consider(a: Footprint, b: Footprint) -> None:
        gap = gap_of(a, b)
        if not gap or any(
            _proven(constraints, low, high, gap, metric=False)
            for low, high in ((b.x0, a.x1), (a.x0, b.x1), (b.y0, a.y1), (a.y0, b.y1))
        ):
            return
        options = relations(Lack(a.owner, a.layer, b.owner, b.layer))
        if not options:
            return
        merged = found.setdefault(frozenset(options[0].items), {})
        for o in options:
            known = merged.get(o.direction)
            if known is None:
                merged[o.direction] = o
            elif known.layers and o.layers:
                layers = tuple(dict.fromkeys((*known.layers, *o.layers)))
                merged[o.direction] = replace(known, layers=layers)
            else:
                merged[o.direction] = replace(known, layers=())

    for a, b in _facing(tech, routing):
        if not one(a, b):
            consider(a, b)
    for a, b in _facing(tech, routing, base):
        if a.net != b.net:
            consider(a, b)

    def given(order: SpatialOrder) -> bool:
        return any(
            o.items == order.items
            and (
                not o.layers
                or (bool(order.layers) and set(order.layers) <= set(o.layers))
            )
            for o in given_orders
        )

    forced: list[SpatialOrder] = []
    choices: list[tuple[SpatialOrder, ...]] = []
    for merged in found.values():
        if any(given(o) for o in merged.values()):
            continue
        options = sorted(merged.values(), key=lambda o: o.direction == "left_to_right")
        if len(options) == 1:
            forced.append(options[0])
        else:
            choices.append(tuple(options))
    return forced, choices


@dataclass(frozen=True)
class DrawnGraph:
    points: tuple[tuple[str, int, int], ...]
    shapes: tuple[tuple[str, Shape], ...]
    constraints: int
    runs: tuple[tuple[str, tuple[str, ...]], ...] = ()
    access_bounds: tuple[AccessBound, ...] = ()
    # The native rows that the lowering drew on: those of the layout's
    # snapshot, which it may have placed again, wider (Snapshot.widened).
    native: NativeRows | None = None
    # The orders that a picture leaves open, as the lowering's solve stated
    # or chose them (``relations``), which the separation proof needed.
    orders: tuple[SpatialOrder, ...] = ()
    # What it drew, which its caller applies to the layout (Layout.apply):
    # with the snapshot that it drew on, so no part of what the lowering
    # drew to compare (its shapes and points are).
    routed: Routed = field(kw_only=True, compare=False, repr=False)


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
        raise ConstraintError("contradictory geometry: directed straight-run cycle")
    return tuple(runs)


def apply_lowering(
    layout: Layout,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None = None,
    object_layers: Mapping[str, Sequence[str]] | None = None,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    *,
    widen: bool = True,
    alike: Sequence[Sequence[int]] = (),
) -> DrawnGraph:
    """Lowers ``graph`` on a snapshot of ``layout`` and applies what it drew
    to ``layout``: the caller's side of a lowering, for a caller that only
    lowers and applies. ``lower`` is the lowering, a pure function that
    draws nothing into the layout; this applies its result
    (``Layout.apply``), which a caller that tries lowerings, or reads one
    before applying it, does itself."""
    drawn = lower(
        layout.snapshot(),
        graph,
        pins,
        objects,
        object_layers,
        object_spaces,
        widen=widen,
        alike=alike,
    )
    layout.apply(drawn.routed)
    return drawn


def lower(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None = None,
    object_layers: Mapping[str, Sequence[str]] | None = None,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    *,
    widen: bool = True,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
) -> DrawnGraph:
    """Compile a selected segment graph against already placed native
    geometry, a snapshot of a layout (``Layout.snapshot``), drawing nothing
    into the layout: the result says what it drew (``DrawnGraph.routed``),
    which its caller applies (``Layout.apply``).

    Its shapes are drawn only where structure, window, order and modeled
    separation checks pass. Modeled separation is conservative; final DRC
    and LVS are still required.

    ``object_layers`` gives the layers that some of the ``objects`` stand
    for, such as a native row's own (``NativeRows.object_layers``): an order
    keeps an item's shapes from such an object as from shapes on those
    layers, by the rules' space between the two layers, else by a grid. An
    object without layers stands for every layer, and an order keeps every
    shape the largest space of the graph's layers from it. ``object_spaces``
    gives some objects a space of their own, by layer, which isn't a rule
    between layers, such as a capacitor row's bound, whose bottom plate
    keeps other metal of its layer the capacitor rules' space
    (``NativeRows.object_spaces``): an order keeps an item's shapes on such
    a layer at least that from the object. Zero gives a projection no
    margin, even on nonmetal layers. The proof keeps every shape that space
    from a MIM capacitor's bottom plate drawn before the routing, on other
    nets. On its descriptor's no-straddle layers a top plate instead needs a
    proof of disjointness, with no margin, or of enclosure by the whole
    shape, whatever its net.

    The vias' cuts, the gaps between native rows that ``Layout.place_rows``
    was given as at least a value (``at_least``, ``auto``) and the orders
    that a picture leaves open between two of its objects (``relations``,
    ``draw``'s) are decided in one solve with the coordinates
    (`_lower_cut_choices`), under the objective of
    decisions/authored_routing.md ("The lowering's objective is
    lexicographic: ..."); the rows are placed again where the solve put
    them, on the lowering's snapshot (``Snapshot.widened``), with what of
    ``pins`` and ``objects`` moves with a row moved with it, and each set of
    ``alike``, gaps by their place in ``NativeRows.adjacent``, held equal: a
    picture's gaps that its declarations keep each other's images
    (``draw``). The result reports the orders that the solve took
    (``DrawnGraph.orders``).

    Constraints that can't all hold raise ConstraintError with a conflict
    among them; on native rows, where they relate coordinates across the
    rows, with the room between the rows that they need too
    (``ConstraintError.room``): the least gaps at which they hold, which on
    rows whose gaps are free in the solve widen none of those, and where
    ``widen`` is False, the room with every gap free. Where frames of rows
    stand side by side (``Layout.place_frames``), the gaps between the
    frames and between each frame's rows that the layout lets widen are the
    one solve's too, with the frames' offsets across (decisions/
    authored_routing.md, "Frames side by side are placed in the one solve,
    ..."): what moves with a row moves across with its frame, every row's x
    kept within its frame, and the room gives the gaps between the frames
    beside each frame's rows'; the room holds each set of ``alike`` equal.
    """
    _current(snapshot, pins, objects or {})
    graph, used = _stated_orders(snapshot, graph, objects or {})
    native = snapshot.native_rows
    try:
        drawn = _lower_cut_choices(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
            relations=relations,
        )
    except ConstraintError as error:
        conflict = error.conflict
        # The failed trial's constraints, for the room that they need.
        found = error.made
        if found is None or not found[0].pinned or conflict is None or native is None:
            raise
        if any(m.coverage == "equal" for m in graph.same_metals):
            # The room at one cut, the single-cut pass's constraints, with
            # the crossings that the failed lowering's discovery found, the
            # decide pass's where it or the draw pass failed (`_single_room`).
            found = _single_room(
                snapshot,
                graph,
                pins,
                objects,
                object_layers,
                object_spaces,
                alike,
                relations,
                error.crossings,
            )
            if found is None:
                raise
        if native.frames and error.orders:
            # Frames side by side: the room counts the orders that the
            # failed lowering stated, which hold whatever the gaps.
            stated = replace(graph, orders=(*graph.orders, *error.orders))
            built = _built(
                snapshot,
                stated,
                pins,
                objects,
                object_layers,
                object_spaces,
                alike,
                error.crossings,
            )
            found = built or found
        failed = ConstraintError.of(
            conflict, partial(_reported, found, native, conflict, alike)
        ).with_traceback(error.__traceback__)
        failed.made = found
        failed.orders = error.orders
        failed.crossings = error.crossings
        if widen and native.any_free:
            failed = failed.whatever_the_gaps()
        raise failed from None
    return replace(drawn, routed=replace(drawn.routed, orders_found=used))


def _current(
    snapshot: Snapshot, pins: Mapping[str, Shape], objects: Mapping[str, Rect]
) -> None:
    """Refuse pins and objects of the layout's native rows as they stood
    before a lowering placed them again, wider: what was drawn on them would
    stand where the rows aren't."""
    native = snapshot.native_rows
    if native is None:
        return
    stale = [n for n, shape in pins.items() if native.pins.get(n, shape) != shape]
    stale += [n for n, rect in objects.items() if native.objects.get(n, rect) != rect]
    if stale:
        raise LayoutError(
            f"{snapshot.schematic.name}: {stale[0]} is where a native row stood before "
            "a lowering placed the rows again, wider: take the pins and objects "
            "from layout.native_rows, as the rows stand now"
        )


class _Built(Exception):
    """A lowering's constraints are made (``_lower``'s ``build_only``):
    ``made``, for the room that they need, and the shapes that cross a
    matched band under equal coverage, as it found or took them
    (``crossings``, `_kept_off`)."""

    def __init__(self, made: _Made, crossings: frozenset[_Crossed]) -> None:
        super().__init__()
        self.made = made
        self.crossings = crossings


def room(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None = None,
    object_layers: Mapping[str, Sequence[str]] | None = None,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    *,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """The least gaps between the layout's native rows at which the
    constraints that lowering ``graph`` there would state hold, every row's
    order and x kept, each gap at least as placed and those that the layout
    pins held (see ``ConstraintError.room``), without solving them as
    placed; None where the rows aren't native, or they couldn't be found.
    ``draw`` widens the rows by it, for a graph of the orders that it needs.
    Each of ``alike``, gaps by their place in ``NativeRows.adjacent``, is
    held equal: the gaps that a picture's declarations keep each other's
    images, so that the rows stand as their images do."""
    native = snapshot.native_rows
    made = _built(snapshot, graph, pins, objects, object_layers, object_spaces, alike)
    if native is None or made is None:
        return None
    return _lowest_room(*made, native, hold=True, alike=alike)


def _built(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]] = (),
    crossings: Collection[_Crossed] | None = None,
) -> _Made | None:
    """The constraints that lowering ``graph`` on ``snapshot`` would state
    on the rows as placed, every via one cut, for the room that they need
    (``_lower``'s ``build_only``), the shapes that cross a matched band
    under equal coverage those that the discovery problem proves
    (`_kept_off`): as a failed lowering found them there (``crossings``),
    else as the decide pass's finds them (`_discovery_crossings`), each set
    of ``alike`` held equal; None where they couldn't be made."""
    if crossings is None:
        crossings = _discovery_crossings(
            snapshot, graph, pins, objects, object_layers, object_spaces, alike
        )
        if crossings is None:
            return None
    built = _build(
        snapshot, graph, pins, objects, object_layers, object_spaces, alike, crossings
    )
    return None if built is None else built.made


def _discovery_crossings(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
) -> frozenset[_Crossed] | None:
    """The shapes that cross a matched band under equal coverage as the
    lowering of ``graph`` finds them in its discovery problem (`_kept_off`):
    the decide pass's, of the single-cut pass's choices (`_choices_of`),
    each with every way of its cuts (`_deciding`), built rather than
    solved; where the single-cut pass fails, as it found them, which its
    error's room reads (`_lower_cut_choices`). None where they couldn't be
    found."""
    try:
        found = _choices_of(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
        )
        _deciding(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            every=[_every_way(c) for c in found.choices],
            alike=alike,
            relations=None,
            build_only=True,
        )
    except _Built as built:
        return built.crossings
    except ConstraintError as error:
        return error.crossings
    except WorkLimit:
        raise
    except LayoutError:
        return None
    else:  # pragma: no cover - _lower raises _Built when build_only
        raise AssertionError("a decide pass that builds only drew")


def _build(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
    crossings: Collection[_Crossed],
) -> _Built | None:
    """What ``_lower``'s ``build_only`` makes on ``snapshot`` on the rows
    as placed, every via one cut, with ``crossings`` (`_built`); None
    where it couldn't make it."""
    try:
        _lower(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            build_only=True,
            crossings=crossings,
            alike=alike,
        )
    except _Built as built:
        return built
    except WorkLimit:
        raise
    except LayoutError:
        return None
    else:  # pragma: no cover - _lower raises _Built when build_only
        raise AssertionError("a lowering that builds only drew")


# A difference that the lowering states, b >= a + distance (Constraints.add).
_Edge = tuple[str, str, int, str, tuple[str, ...]]

# The bounds of native accesses' landings, by the constraints that prove
# what they keep clear of (see _lower's bounds).
_Bounds = Callable[[Constraints], tuple[list[_Edge], list[AccessBound]]]

# A lowering's constraints, as many of what they were given (added) as came
# before the accesses' bounds, and those bounds.
_Made = tuple[Constraints, int, _Bounds]


@dataclass(frozen=True)
class _CutChoice:
    """Vias whose cuts the solve chooses together, an open choice of its
    (decisions/authored_routing.md, "The lowering makes room for a second
    cut at every via ..."), named after its first via: mirror images, or a
    crossing's coupled vias, each with the cuts of its stack that a
    connection has alone at it; the options, each a way of those cuts, by
    cut, two along "x" or "y" or one cut (None), alike at each cut, in the
    order in which the graph's order takes the first that the objective
    allows; the axis that the vias' wires all run along, which the
    objective prefers, None where they run along both or none; and the
    axis of the line that their cuts stand on where the PDK asks for end
    pads at them, which the pads' line ends count rooms across
    (`_line_axis`, `_choose_cuts`); the ways that the solve never takes,
    which the decide pass holds for what it reads before the solve
    (`_every_way`); and the group that its vias form without statements,
    by which that reads them (``free``, `_free_groups`), its own name where
    none splits it."""

    name: str
    members: tuple[tuple[str, frozenset[str]], ...]
    options: tuple[tuple[tuple[str, str | None], ...], ...]
    axis: str | None = None
    line: str | None = None
    left_out: frozenset[str | None] = frozenset()
    free: str = ""


class _Checked(NamedTuple):
    """A graph as `_checked` checks it against its snapshot."""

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


def _checked(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect],
    object_layers: Mapping[str, Sequence[str]],
    object_spaces: Mapping[str, Mapping[str, int]],
) -> _Checked:
    """``graph`` checked against ``snapshot``, ``pins`` and ``objects``,
    with the objects' layers and spaces of their own, a LayoutError where
    it doesn't hold together: the names of its nodes, segments and
    objects; each node by name; the pins' terminals; the metals that each
    node reaches; each point's alias, a via at a pin or a junction being
    at it; the landings on tracks; the graph with each segment that
    continues a rail as wide as the rail (`_continuing`), and those
    segments; its boundaries and reaching junctions, by name; and each
    node's net."""
    tech = snapshot.tech
    for name, on in object_layers.items():
        if name not in objects or not on:
            raise LayoutError(f"{name}: layers need an object, and at least one")
    for name, by in object_spaces.items():
        if name not in objects or not by:
            raise LayoutError(f"{name}: spaces need an object, and at least one")
        for layer, nm in by.items():
            on = object_layers.get(name)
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
    # The landings on tracks (Via.on), by name.
    landings = {n.name: n for n in graph.nodes if isinstance(n, Via) and n.on}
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
    graph, continued = _continuing(snapshot, graph, nodes, terminals)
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


class _Lanes(NamedTuple):
    """What `_access_bounds` reads of a lowering's: its graph, the pads at
    each node (``caps``), the accesses whose cuts the solve chooses, the
    shapes and pins as placed, what is drawn before the routing by layer,
    the space that a layerless object keeps, the stated spaces, and what
    moves with each row and frame."""

    tech: Tech
    graph: Graph
    nodes: Mapping[str, Node]
    caps: Mapping[str, list[Shape]]
    access_choice: Mapping[str, Sequence[_CutChoice]]
    placed_shapes: Sequence[Shape]
    placed_terminals: Mapping[str, Shape]
    drawn_by_layer: Mapping[str, list[Shape]]
    default_space: int
    spaced: _Asked
    shape_rows: Mapping[Shape, str]
    shape_frames: Mapping[Shape, str]
    rows_at: Mapping[str, int]


def _access_bounds(
    lanes: _Lanes,
    proofs: Constraints,
    capsf: Callable[[str], Sequence[Shape]] | None = None,
    only: str | None = None,
) -> tuple[list[_Edge], list[AccessBound]]:
    """The bounds of the accesses' landings by native metal in their
    lanes, but for metal that ``proofs`` already prove them clear of:
    ``constraints``, as the rows are placed, or the same relations with
    the rows free (``_room``), where a proof holds wherever they move.
    The pads at each node as ``capsf`` gives them (``caps``'); those of
    the access ``only`` alone where given, else of each access but
    those whose cuts the solve chooses (``access_choice``), which the
    caller bounds by option."""
    (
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
    ) = lanes
    access_bounds: list[AccessBound] = []
    access_edges: list[_Edge] = []
    caps_here = capsf or caps.__getitem__
    for access in graph.accesses:
        if only is not None and access.name != only:
            continue
        if only is None and access.name in access_choice:
            continue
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
        below: list[Shape] = []
        above: list[Shape] = []
        own_pads = [s for s in caps_here(access.landing) if s.layer == terminal.layer]
        feet = [
            (_at(access.landing, access.landing, own, frozenset()), own)
            for own in own_pads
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
                _separated(
                    proofs,
                    foot,
                    _moving(proofs, "native", shape, shape_rows, rows_at, shape_frames),
                    max(
                        spaced.between(tech, shape.layer, terminal.net, shape.net),
                        tech.wide_space(shape.layer, min(r.width, r.height)),
                        tech.wide_space(
                            own.layer, min(own.rect.width, own.rect.height)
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
        if below:
            obstacle = max(
                below, key=lambda s: (s.rect.y1, s.net, s.rect.x0, s.rect.x1)
            )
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
            access_bounds.append(AccessBound(access.name, obstacle, "above", limit))
        if above:
            obstacle = min(
                above, key=lambda s: (s.rect.y0, s.net, s.rect.x0, s.rect.x1)
            )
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
            access_bounds.append(AccessBound(access.name, obstacle, "below", limit))
    return access_edges, access_bounds


def _correspondences(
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
    free centre, or alike where the transform keeps the axis."""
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
                    )
                elif c.transform in ("half_turn", "mirror_" + axis):
                    reason = f"{pair} about {p}, {q} ({axis})"
                    if twice_total % 2:
                        raise ConstraintError(
                            f"{reason}: reflection is incompatible with the grid"
                        )
                    rows = about_rows if axis == "y" else about_frames
                    constraints.reflected(
                        a + "." + axis,
                        b + "." + axis,
                        twice_total // 2 - sum(rows_at[r] for r in rows),
                        reason,
                        (a, b, p, q),
                        rows,
                    )
                else:
                    constraints.equal(
                        a + "." + axis,
                        b + "." + axis,
                        f"{pair} alike in {axis}",
                        (a, b),
                    )


class _OrderSpaces(NamedTuple):
    """What `_order_differences` reads of a lowering's: each object's
    footprints (``extents``), what widens some, the objects' layers and
    spaces of their own, the space that a layerless object keeps, the
    stated spaces and the clusters' gaps; and its caches, of the space
    between two layers' shapes and of each shape's wide metal's."""

    tech: Tech
    extents: Mapping[str, list[Footprint]]
    widened_by: Mapping[str, str]
    object_layers: Mapping[str, Sequence[str]]
    object_spaces: Mapping[str, Mapping[str, int]]
    default_space: int
    spaced: _Asked
    clustered: _Clusters
    gaps: dict[
        tuple[tuple[str, ...], tuple[str, ...] | None, tuple[str, ...] | None],
        int | None,
    ]
    wide: dict[int, int]


def _layers_of(
    object_layers: Mapping[str, Sequence[str]], f: Footprint
) -> tuple[str, ...] | None:
    """A shape's layer; an object's own, else None: every layer."""
    if f.layer:
        return (f.layer,)
    on = object_layers.get(f.owner)
    return tuple(on) if on else None


def _order_differences(
    spaces: _OrderSpaces, order: SpatialOrder, label: str
) -> list[_Edge]:
    """The differences that ``order`` states, as ``constraints.add``
    takes them: every pair of its items' shapes kept the space that the
    order's layers and theirs ask (`_order_gap`), each shape's wide metal's,
    an object's own, a stated space and a cluster's gap, the largest."""
    (
        tech,
        extents,
        widened_by,
        object_layers,
        object_spaces,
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
                tech.wide_space(f.layer, _static_width(f))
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
    out: list[_Edge] = []
    for a, b in order.edges():
        sizes = "".join(
            f", {item} {widened_by[item]}" for item in (a, b) if item in widened_by
        )
        reason = f"{label}: {a} {word} {b}{on}{sizes}"
        for first in extents[a]:
            for second in extents[b]:
                key = (
                    order.layers,
                    _layers_of(object_layers, first),
                    _layers_of(object_layers, second),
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
                own, of = _own_space(object_spaces, order.layers, first, second)
                if own > gap or (of and own == 0):
                    gap = own
                    why = f"{reason}, {_um(own)} um apart on {of}"
                least = _least(spaced, first, second)
                if least is not None and least.distance > gap:
                    gap = least.distance
                    why = (
                        f"{reason}, {_um(gap)} um apart on {first.layer} by {least.by}"
                    )
                array = clustered.gap(first, second)
                if array > gap:
                    gap = array
                    why = f"{reason}, {_um(gap)} um apart on {first.layer} as cuts of an array"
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


def _graph_orders(
    constraints: Constraints,
    graph: Graph,
    spaces: _OrderSpaces,
    held: Collection[SpatialOrder] = (),
) -> None:
    """The differences of the graph's orders but ``held``'s (`_held_open`),
    each checked: a supported direction, items that it names once, each an
    object with shapes, on the order's layers where it names them."""
    extents, object_layers = spaces.extents, spaces.object_layers
    for i, order in enumerate(graph.orders):
        label = order.label(i)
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
                (on := _layers_of(object_layers, f)) is None
                or set(on) & set(order.layers)
                for f in extents[name]
            ):
                raise LayoutError(
                    f"{label}: {name} has no shape on {', '.join(order.layers)}"
                )
        for d in () if order in held else _order_differences(spaces, order, label):
            constraints.add(*d)


def _filled(
    snapshot: Snapshot,
    graph: Graph,
    nodes: Mapping[str, Node],
    alias: Mapping[str, str],
    terminals: Mapping[str, Shape],
    caps: Mapping[str, list[Shape]],
    runs: Sequence[tuple[Segment, ...]],
    tracks: Mapping[str, _Track],
    continued: Mapping[str, str],
    base_shapes: Sequence[Shape],
    footprints: list[Footprint],
    coordinates: Mapping[str, int],
    at: Callable[[Footprint], Shape],
) -> Callable[[Footprint, Footprint], bool]:
    """``footprints``, as the solve placed them (``at``), with the fills of
    the small same-net notches that the drawing leaves appended: between an
    access's pad and its native bar or other native metal of its net,
    between two via pads on one run, between two shapes of one net that the
    proof takes as one conductor, and between a run's pad and the native
    metal that holds its pin. Returns what the proof takes as one conductor,
    with the fills."""
    tech = snapshot.tech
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
                (access.landing,),
            )
        )
    # And between a landing's pad and other native metal of its net, which
    # the proof doesn't keep a spacing from: the pad of a gate's access that
    # overhangs its bar towards the row, by a diode's drain strap (the bank
    # once its rows stood for their own layers alone, see object_layers).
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
            fill, _ = _between(a, b, ar, br, "x" if horizontal else "y")
            footprints.append(replace(fill, owner=f"$pad_join:{first.name}:{i}"))
    # And between any two shapes of one net that the proof takes as one
    # conductor, and so doesn't hold apart, where they face each other
    # across a gap under the space that the net's metal leaves open: two
    # pads either side of the axis on one run, over what joins them between
    # that is less tall than they are.
    sources = {n.name: n.source for n in graph.nodes if isinstance(n, Pin)}
    held = _held(snapshot, graph, terminals, sources, footprints, continued)
    one = partial(_one_conductor, continued=continued, sources=sources, held=held)
    footprints += _joined_gaps(tech, footprints, base_shapes, one, at)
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
    return one


def _lacks(
    snapshot: Snapshot,
    constraints: Constraints,
    coordinates: Mapping[str, int],
    footprints: Sequence[Footprint],
    base_shapes: tuple[Shape, ...],
    objects: Mapping[str, Rect],
    places: _Places,
    spaced: _Asked,
    clustered: _Clusters,
    at: Callable[[Footprint], Shape],
    one: Callable[[Footprint, Footprint], bool],
) -> tuple[list[tuple[Lack, str]], int]:
    """Every separation that the proof lacks, of two of ``footprints`` but
    those that it takes as one conductor (``one``), and of one of them and
    a shape drawn before the routing, of another net, or a capacitor's
    plate's edge; and how many pairs lack one, a fill's lack being one for
    each of its objects."""
    tech = snapshot.tech
    lacks: list[tuple[Lack, str]] = []
    # How many pairs lack one: a fill's lack is one for each of its objects.
    pairs = 0
    for a, b in _facing(tech, footprints):
        if one(a, b):
            continue
        found = _check_separation(
            snapshot,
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
        footprint = _fixed(_holder(objects, shape.rect, places), shape)
        base.append(footprint)
        if i >= len(base_shapes):
            edges.add(id(footprint))
        elif shape in bottom:
            plates[id(footprint)] = bottom[shape]
    for a, b in _facing(tech, footprints, base):
        edge = id(b) in edges
        if edge and a.layer != b.layer:
            continue
        plate = plates.get(id(b), 0) if a.layer == b.layer else 0
        if a.net == b.net and not edge:
            continue
        found = _check_separation(
            snapshot, constraints, coordinates, a, b, spaced, at, plate, edge
        )
        pairs += bool(found)
        lacks += found
    return lacks, pairs


def _drawn_graph(
    snapshot: Snapshot,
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
    gates: Sequence[_Gate],
    constraints: Constraints,
    access_bounds: Sequence[AccessBound],
    opened: _Opened,
    kept: Sequence[Spaced],
    choices: Sequence[_CutChoice],
    chosen: Mapping[str, int],
    chosen_of: Mapping[str, tuple[_CutChoice, frozenset[str]]],
) -> DrawnGraph:
    """What the lowering draws, ``footprints`` at the solved
    ``coordinates``, its exports checked: each node's point, the shapes,
    the runs, the accesses' bounds, the orders that the solve took, and
    what its caller applies (``DrawnGraph.routed``), with the exports'
    pins, the wires at the cell's edges, the spacings and widths that
    ``finish`` checks, and the cuts chosen; a LayoutError for an export
    that the graph doesn't hold, and for a shape that the snapshot can't
    draw, and where other nets' metal stands on a matched group's gates
    beyond the keep-off (`_check_kept_off`)."""
    segment_names = {s.name for s in graph.segments}
    ports = {p.name for p in snapshot.schematic.module.ports}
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
    drawn = list(
        (f.owner, f.shape(coordinates))
        for f in sorted(footprints, key=lambda f: (f.owner, f.layer))
    )
    # The gates where their rows stand as the solve placed them.
    at_rows = {**rows_at, **coordinates}
    _check_kept_off(
        [replace(g, channel=g.at.shape(at_rows).rect) for g in gates],
        drawn,
        base_shapes,
    )
    for _, shape in drawn:
        snapshot.check_drawable(shape)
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
        snapshot.check_open()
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
    return DrawnGraph(
        tuple((n, coordinates[n + ".x"], coordinates[n + ".y"]) for n in sorted(nodes)),
        tuple(drawn),
        len(constraints.edges) + len(constraints.sums),
        tuple((run[0].name, tuple(s.name for s in run)) for run in runs),
        tuple(access_bounds),
        snapshot.native_rows,
        opened.stated,
        routed=Routed(
            snapshot,
            tuple(shape for _, shape in drawn),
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
                if _way(c.options[chosen[c.name]]) is None
                and c.name not in snapshot.single_vias()
            ),
            cuts_chosen=tuple(
                sorted(
                    (v, _way(c.options[chosen[c.name]]) or "one")
                    for v, (c, _) in chosen_of.items()
                )
            ),
            orders_chosen=tuple(_ordered(o) for o in opened.stated),
        ),
    )


def _opened_orders(
    snapshot: Snapshot,
    graph: Graph,
    constraints: Constraints,
    footprints: Sequence[Footprint],
    base_shapes: Sequence[Shape],
    objects: Mapping[str, Rect],
    places: _Places,
    moving: Callable[[str, Shape], Footprint],
    kind_pads: Mapping[str, Mapping[str | None, Sequence[Shape]]],
    spaced: _Asked,
    clustered: _Clusters,
    terminals: Mapping[str, Shape],
    continued: Mapping[str, str],
    relations: Relations,
    order_spaces: _OrderSpaces,
    big: int,
    dry: bool,
) -> tuple[_Opened, dict[str, int], list[str]]:
    """The orders that a picture leaves open (``relations``) and the solve
    states or chooses, in the graph's order (`_order_candidates`,
    `_open_orders`), with the objective's term of the choices other than the
    picture draws them and their ties (`_order_terms`): the pass that
    decides nothing (``dry``) states those that it needn't choose."""
    held = _held_orders(snapshot, graph)
    sources_of = {n.name: n.source for n in graph.nodes if isinstance(n, Pin)}
    held_by = _held(snapshot, graph, terminals, sources_of, footprints, continued)
    forced, pairs = _order_candidates(
        snapshot.tech,
        constraints,
        footprints,
        [moving(_holder(objects, shape.rect, places), shape) for shape in base_shapes],
        kind_pads,
        spaced,
        clustered,
        partial(_one_conductor, continued=continued, sources=sources_of, held=held_by),
        [o for o in graph.orders if o not in held],
        relations,
    )
    # In the graph's order, by their two items' places.
    forced.sort(key=lambda o: sorted(places.of(item) for item in o.items))
    pairs.sort(key=lambda os: sorted(places.of(item) for item in os[0].items))
    try:
        opened = _open_orders(
            constraints,
            forced,
            pairs,
            lambda order: _order_differences(order_spaces, order, order.label(0)),
            big,
            choose=not dry,
        )
        opened = _held_open(opened, held, forced, pairs, constraints, order_spaces)
    except ConstraintError as error:
        # The room of frames side by side counts the orders that it states
        # (`lower`).
        error.orders = tuple(forced)
        raise
    images, order_preference, order_ties = _order_terms(opened, graph, places)
    if opened.rows:
        constraints.transient((*opened.rows, *images), opened.binaries, ())
    return opened, order_preference, order_ties


def _decide(
    constraints: Constraints,
    choices: Sequence[_CutChoice],
    decision: _Decision,
    spans: Sequence[tuple[str, Mapping[str, int]]],
    opened: _Opened,
    order_preference: Mapping[str, int],
    order_ties: Sequence[str],
    row_ties: Sequence[str],
    placed: NativeRows | None,
    row_names: Sequence[str],
    free_rows: Sequence[str],
    rows_at: Mapping[str, int],
    discovered: tuple[_Clusters, frozenset[_Crossed]],
    dry: bool,
    drawing: bool,
    own_variables: Sequence[str] = (),
) -> dict[str, int]:
    """The option that the solve takes of each of ``choices``: where any
    choice, gap or order is open, or a decide pass has choices, of their
    every way (`_every_way`), the solve under the objective's terms in
    their order (decisions/authored_routing.md, "The lowering's objective
    is lexicographic: ..."), which ends the decide pass, raising _Decided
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
    opened: _Opened,
    placed: NativeRows | None,
    free_rows: Sequence[str],
    rows_at: Mapping[str, int],
    discovered: tuple[_Clusters, frozenset[_Crossed]],
    row_names: Sequence[str],
) -> _Decided:
    """What a decide pass decided (`_Decided`): ``chosen``, each choice's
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
            found = _frame_gaps_at(placed, decided)
            if found is not None:
                gaps, apart = found
        else:
            gaps = _gaps_at(placed, row_names, rows_at, decided)
    return _Decided(
        dict(chosen),
        {name: decided[name] for name in free_rows},
        gaps,
        opened.chosen(decided),
        apart,
        *discovered,
    )


def _lower(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    build_only: bool = False,
    dry: bool = False,
    clustered: _Clusters | None = None,
    crossings: Collection[_Crossed] | None = None,
    choices: Sequence[_CutChoice] = (),
    free_gaps: bool = False,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
    drawing: bool = False,
) -> DrawnGraph:
    """One lowering of ``lower``'s, on ``snapshot``: with
    ``build_only``, it raises _Built with its constraints once it has made
    them, but for the accesses' bounds, rather than solve them; a
    ConstraintError that it raises after that carries them (``made``), for
    the room that reads a failed lowering's constraints. The vias of
    ``choices`` take the cuts that the solve chooses for them among each
    choice's options (`_choose_cuts`), their pads' edges variables of the
    solve where the options' pads differ, kept apart from what they may
    come near by a side that the solve chooses (`_near_sides`); every other
    via is one cut, as ``_contact_cuts`` fills it after the solve. With
    ``free_gaps``, the gaps between native rows that the layout lets widen
    are variables of the solve, each at least as placed, the rows' span the
    least after the fewest single cuts, each set of ``alike`` held equal
    (`_free_rows`). Where a choice has more than one option, or the rows'
    gaps are free, the lowering is a decide pass: it raises _Decided once the
    solve has decided them, rather than draw, for its caller to draw on the
    rows placed again there with every choice as decided
    (`_lower_decided`). With ``dry`` every gap between the rows is free,
    the pinned too, the rows' shapes, pins and objects moved with them in
    its relations rather than placed again, and it raises _Dried once it has
    solved and placed the cuts, rather than draw them, with what it would
    draw (`_FirstPass`) and its constraints on the rows as given, whether
    or not its proof lacks a separation: what counts is the proof of the
    pass that draws, as no layout stands where that pass places it. The
    orders and the separation proof keep the gaps that the arrays' rule
    holds between the vias of ``clustered``, else of the decide pass's
    selection (`_selected`), but in the single-cut pass; the drawing
    refuses cuts that the decks would read as an array that it doesn't
    hold (`_check_clusters`)."""
    tech = snapshot.tech
    objects = objects or {}
    places = _places(snapshot, graph)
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
    ) = _checked(snapshot, graph, pins, objects, object_layers, object_spaces)
    base_shapes = tuple(snapshot.shapes)
    graph, stated, widened_by = _widths(snapshot, graph, nets, pins, base_shapes)
    runs = straight_runs(graph.segments, alias)
    tracks = _tracks(landings, runs, alias)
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
                widened_by[r.rail.obstacle] = f"{_um(r.rail.shape.rect.height)} um tall"
    native_area: set[tuple[str, str]] = set()
    kept = _check_spacings(snapshot, graph, nets, pins, base_shapes)
    spaced = _spaced(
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
    rows_at, pin_rows, object_rows, pin_frames, object_frames = _anchored(
        placed, graph, pins, objects
    )
    shape_rows = {s: "$row." + r for s, r in placed.owners.items()} if placed else {}
    shape_frames = _shape_frames(placed)
    # The rows whose offsets the solve decides, in the single-cut and the
    # decide passes, whatever the layout pins: each but the bottom row, as
    # the room frees them.
    row_names, free_rows = _free_rows(placed, free_gaps)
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
    # do the cuts that ``_contact_cuts`` fills there.
    around, within = _matched_vias(snapshot, graph, nodes, pins)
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
    # its pin that its first cut keeps by option (`_within_two`); its
    # footprints, of edges that the solve places where the options differ,
    # and those edges; what of `caps` its options' pads are, at each node
    # that holds them; and each choice's options' differences, which
    # `_choose_cuts` states.
    chosen_of = {v: (c, cuts) for c in choices for v, cuts in c.members}
    option_pads: dict[str, list[list[Shape]]] = {}
    kind_pads: dict[str, dict[str | None, list[Shape]]] = {}
    option_within: dict[str, list[Rect | None]] = {}
    choice_fps: dict[str, list[Footprint]] = {}
    edge_vars: dict[str, list[str]] = {}
    choice_ids: set[int] = set()
    choice_at: dict[str, list[str]] = {}
    option_rows = _OptionRows({c.name: [[] for _ in c.options] for c in choices})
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
            regions = _arrays(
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
                    _within_two(tech, n, terminals, axes, squares)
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
                        regions=_two_cuts(tech, n, regions, axes, around.get(n.name)),
                        around=around.get(n.name),
                    )
                kind_pads[n.name] = ways
                option_pads[n.name] = [ways[_way(o)] for o in choice.options]
                option_within[n.name] = [inside[_way(o)] for o in choice.options]
                pads = option_pads[n.name][0]
            if stated_regions:
                # Its arrays' pads, which a width makes, as a conflict says.
                across = max(max(r.width, r.height) for r in stated_regions.values())
                widened_by[n.name] = (
                    f"its cuts arrays, its pads up to {_um(across)} um across by "
                    f"{_named(graph.widths, nets[n.name])}"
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
                fps, variables, rows = _choice_footprints(
                    n.name, nets[n.name], option_pads[n.name], alias[n.name], tech.grid
                )
                for k, option_differences in enumerate(rows):
                    option_rows.by[choice.name][k] += option_differences
                for a, b, distance, why, of in _edge_bounds(rows):
                    constraints.add(a, b, distance, why, of)
                choice_fps[n.name] = fps
                edge_vars[n.name] = variables
                footprints.extend(fps)
            else:
                footprints.extend(
                    _at(n.name, n.name, s, frozenset((alias[n.name],))) for s in pads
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

    def choices_at(*at: str) -> list[_CutChoice]:
        """The choices of the vias whose pads ``caps`` holds at ``at``."""
        found: dict[str, _CutChoice] = {}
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
                f"at the end of a wire {_um(max(ending))} um wide by "
                f"{_named(graph.widths, nets[n.name])}"
            )
    for s in graph.segments:
        wide = _wide(tech, s)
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
            found = least_lengths[key] = _least_length(tech, run, before, after, wide)
        return found

    physical: list[Footprint] = [f for f in footprints if f.owner not in local_segments]
    for run in runs:
        first, last = run[0], run[-1]
        wide = _wide(tech, first)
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
            # options of the choices there need (`_site_picks`), which that
            # combination holds; at least the least of them, which any does.
            picks = _site_picks(ending, area, kept=True)
            lengths = [
                least_length(first, caps_of(before, p), caps_of(after, p), wide)
                for p in picks
            ]
            least_run = min(
                least_length(first, caps_of(before, p), caps_of(after, p), wide)
                for p in _free_picks(ending, area)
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
    _unstacked(tech, landings, tracks, footprints, alias)
    # Every pin is a landing window, shrunk by its selected native footprints.
    # An exported pin needs no routing of its own: its point is in its window.
    exported = {e.segment for e in graph.exports}
    # A rail's height where a via of a stated width's arrays lands on it,
    # as a conflict says, as the rail holds the via's pads.
    held = {
        n.at: f", in a rail {_um(terminals[n.at].rect.height)} um tall"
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
                    f" (the {terminal.layer} that lands on it, {_um(landing)} um "
                    f"{word}, is {'wider' if axis == 'x' else 'taller'} than the "
                    f"window, {_um(size)} um)"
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
                and _axes_of(c.options[pick[c.name]], chosen_of[v][1])
            )
        return window(name, terminal, native, centred, held.get(name, ""))

    _pin_windows(
        terminals,
        choices_at,
        caps,
        exported,
        rails,
        window_of,
        option_rows,
        constraints,
    )
    for node, axis, value, reason in _anchors(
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
    # vias form without statements, each alone (`_free_groups`).
    by_option = {
        node: [{c.name: k} for c in choices_at(node) for k in range(len(c.options))]
        for node in choice_at
    }
    least = {
        node: [picks for _, picks in _free_groups(choices_at(node), node)]
        for node in choice_at
    }
    flat = {
        n: [*picks, *chain.from_iterable(least[n])] for n, picks in by_option.items()
    }
    edge_rows = {n: [[] for _ in picks] for n, picks in flat.items()}

    def edge_option(node: str, i: int, difference: Difference) -> None:
        edge_rows[node][i].append(difference)

    _edges(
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
            for difference in _edge_bounds(free):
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
            _at(n.name, n.name, s, frozenset((alias[n.name],)))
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
    order_spaces = _OrderSpaces(
        tech,
        extents,
        widened_by,
        object_layers,
        object_spaces,
        default_space,
        spaced,
        (clustered or _Clusters()).held(choices),
        {},
        {},
    )
    stated_held = _held_orders(snapshot, graph) if relations is not None else ()
    _graph_orders(constraints, graph, order_spaces, stated_held)
    _correspondences(
        constraints, graph, nodes, terminals, pin_rows, pin_frames, rows_at
    )
    pulls = _reach(constraints, graph, reaching)
    # The solve's own variables break its ties before the graph's
    # coordinates: the cell's edges, by side, then the pulls' distances as
    # _reach adds them, where they came when ties went by name ($ sorts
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
    # option (`_site_picks`).
    access_choice: dict[str, list[_CutChoice]] = {}
    for access in graph.accesses:
        found = choices_at(access.landing, access.pin, *access.envelope)
        if found:
            access_choice[access.name] = found

    # The shapes and pins as placed, which the accesses' bounds read, for
    # the room too, after the single-cut pass moves them with its rows.
    placed_shapes, placed_terminals = base_shapes, dict(terminals)

    bounds = partial(
        _access_bounds,
        _Lanes(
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
    # (`_discovered`); and the same metal over matched devices' gates: every
    # shape kept off their gates, on a side of each that the solve chooses.
    _discovered(constraints, placed if free_rows else None, row_names, alike)
    gates, ruled_out, crossed = _kept_off(
        snapshot,
        graph,
        constraints,
        footprints,
        base_shapes,
        shape_rows,
        shape_frames,
        rows_at,
        _classifying(graph, crossings, row_names, free_rows),
    )
    made: _Made = (constraints, len(constraints.added), bounds)
    if build_only:
        raise _Built(made, crossed)
    # The rows' span, the least after the fewest single cuts, then each row
    # from the bottom up, and the statements' bounds held after the
    # discovery (`_rows_in_solve`), after the relations that a failure
    # carries (``made``), as the room states them itself.
    big = _big([*base_shapes, *terminals.values()])
    spans, row_ties, own_variables, later = _rows_in_solve(
        constraints, tech, placed if free_rows else None, row_names, alike, big, dry
    )
    opened = _Opened()

    def moving(owner: str, shape: Shape) -> Footprint:
        """``shape``, ``owner``'s, drawn before the routing, moving with its
        row and its frame."""
        return _moving(constraints, owner, shape, shape_rows, rows_at, shape_frames)

    # The graph's pins' sources, which the proof reads.
    sources = {n.name: n.source for n in graph.nodes if isinstance(n, Pin)}
    # The one solve, as decisions/authored_routing.md's contract reads: the
    # candidates of its choices, the orders that the picture leaves open
    # (`_opened_orders`) and the pads that a room brings near other shapes
    # (`_near_sides`); the choices as rows of the solve, the vias' rooms and
    # the pads' sides (`_choose_cuts`); the solve under the objective
    # (`_decide`); and the realization from the solved geometry, the fills
    # (`_filled`), the proof (`_lacks`), the cuts (`_contact_cuts`) and what
    # it draws (`_drawn_graph`).
    try:
        if ruled_out is not None:
            raise ConstraintError.of(ruled_out)
        if clustered is None and not dry:
            order_spaces = _selected(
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
            opened, order_preference, order_ties = _opened_orders(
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
            for i, pick in enumerate(_site_picks(found, name, kept=True)):
                try:
                    edges_k, bounds_k = bounds(
                        constraints, partial(_picked, caps_of, pick), name
                    )
                except UnspecifiedGeometry as obstructed:
                    # Native metal in the option's lane rules it out.
                    option_rows.drop(pick, str(obstructed))
                    continue
                option_rows.of(pick).extend(edges_k)
                if i == 0:
                    access_bounds += bounds_k
        near_pairs = (
            _near_sides(
                tech,
                constraints,
                footprints,
                [(moving(_holder(objects, s.rect, places), s), s) for s in base_shapes],
                kind_pads,
                spaced,
                clustered,
                partial(_one_conductor, continued=continued, sources=sources),
                _holding(snapshot, graph, terminals, sources, continued),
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
        decision = _choose_cuts(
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
                if _way(c.options[chosen[c.name]]) in pair.ways:
                    side_ties += _side_choice(constraints, f"side.{i}", pair, big)[
                        :0:-1
                    ]
            constraints.ties[:0] = side_ties
        coordinates = constraints.settle(constraints.solve())
        if choices:
            # The chosen pads, about their points, as a via of those cuts
            # draws them, for what follows the solve: its realization and the
            # separation proof.
            footprints[:] = _chosen_footprints(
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
            by_shape = _moves(moved, shape_frames, shape_rows)
            by_pin = _moves(moved, pin_frames, pin_rows)
            by_object = _moves(moved, object_frames, object_rows)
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

        one = _filled(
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
        lacks, pairs = _lacks(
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
            raise _Dried(
                _FirstPass(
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
        footprints = _contact_cuts(
            tech, graph, nets, footprints, base_shapes, at, around
        )
        _check_clusters(
            tech,
            [(f.owner, at(f)) for f in footprints if tech.is_cut(f.layer)],
            [shape for shape in base_shapes if tech.is_cut(shape.layer)],
        )
        return _drawn_graph(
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


@dataclass(frozen=True)
class _Gate:
    """A matched device's gate that a statement of the same metal holds
    the routing's metal over: the statement, its coverage, the member,
    its channel, and the channel as a footprint that moves with its row
    and frame."""

    statement: str
    coverage: str
    member: str
    channel: Rect
    at: Footprint


def _kept_off(
    snapshot: Snapshot,
    graph: Graph,
    constraints: Constraints,
    footprints: Sequence[Footprint],
    base_shapes: Sequence[Shape],
    shape_rows: Mapping[Shape, str],
    shape_frames: Mapping[Shape, str],
    rows_at: Mapping[str, int],
    crossings: Collection[_Crossed] | None,
) -> tuple[list[_Gate], Conflict | None, frozenset[_Crossed]]:
    """The gates that ``graph``'s statements of the same metal hold its
    metal over: each of the members' channels among the shapes drawn
    before the routing (``techniques.gates``), moving with its row and
    frame; and ``constraints`` that keep each of ``footprints`` on
    a conductor that the matching test reads (``techniques.COVERING``) off
    them, where the differences don't already. The gates of one extent in
    y, of one row, are a band, from left to right. A footprint that the
    differences hold across a band in y, as a column over its row, stands
    in one of the places beside its gates or between two of them where it
    fits; one that they hold across it in x, as a track along it, below
    or above it; any other on one side of each gate, left, right, below or
    above. The metric solve chooses (``Constraints.one_of``), as it
    chooses coordinates. A statement of equal coverage keeps them off its
    gates likewise, but for the shapes of a fixed extent that cross a
    band, columns and tracks (``_crossing``), which the solve places so
    that each member's share under them is the same
    (``_covered_equally``), as the discovery problem reads them, or as it
    found them (``crossings``, `_classifying`), on rows that the gaps pin.
    With them, the conflict of a choice whose every option the other
    constraints' differences rule out, if one is, and the crossings."""
    statements = graph.same_metals
    # The matched groups that ask for no unrelated conductors, but those
    # that the layout allows them over (`allow_unrelated_conductors`): the
    # routing of a net other than a member's terminals' is kept off its
    # gates, within MP.10's 1 % of its gate area (decisions/
    # authored_routing.md, "The lowering keeps other nets' routing off the
    # gates of a matched group that asks for no unrelated conductors ...").
    allowed = {
        frozenset(s.members)
        for s in snapshot.stated
        if isinstance(s, AllowUnrelatedConductors)
    }
    known = snapshot.mosfets()
    intent_groups: list[tuple[str, tuple[str, ...]]] = []
    own: dict[str, frozenset[str]] = {}
    for intent in snapshot.schematic.module.netlist.intents:
        if (
            intent.WhichOneof("kind") != "match"
            or circuit_pb2.MatchGroup.NO_UNRELATED_CONDUCTORS
            not in intent.match.geometry
        ):
            continue
        members = tuple(m for m in intent.match.members if m in known)
        if len(members) < 2 or frozenset(intent.match.members) in allowed:
            continue
        intent_groups.append(
            (f"no unrelated conductors over {'/'.join(members)}", members)
        )
        for m in members:
            own[m] = frozenset((known[m].d, known[m].g, known[m].s, known[m].b))
    intents = {name for name, _ in intent_groups}
    if not statements and not intent_groups:
        return [], None, frozenset()
    names = [m.name for m in statements]
    equal = {m.name for m in statements if m.coverage == "equal"}
    mosfets = snapshot.mosfets()
    gates: list[_Gate] = []

    def gate_at(member: str, rect: Rect) -> Footprint:
        # A member's gate, moving with its row and its frame.
        shape = Shape("diff", rect, "")
        row, frame = shape_rows.get(shape), shape_frames.get(shape)
        up = rows_at.get(row, 0) if row else 0
        across = rows_at.get(frame, 0) if frame else 0
        x, y = frame or "$zero", row or "$zero"
        return Footprint(
            f"{member}'s gate",
            "diff",
            "",
            Expr(x, rect.x0 - across),
            Expr(y, rect.y0 - up),
            Expr(x, rect.x1 - across),
            Expr(y, rect.y1 - up),
        )

    for m in statements:
        if not m.name or m.name.startswith("$") or names.count(m.name) > 1:
            raise LayoutError(
                f"same_metal {m.name!r}: statements of the same metal need "
                "unique, nonempty names without a $ prefix"
            )
        statement = SameMetal(m.members, m.coverage)
        wrong = stated_problem(statement) or snapshot.same_metal_problem(statement)
        if wrong:
            raise LayoutError(f"same_metal {m.name}: {wrong}")
        held = techniques_gates(base_shapes, statement, mosfets)
        short = [
            f"{member} has {len(channels)} of its "
            f"{mosfets[member].fingers * mosfets[member].multiplier} fingers"
            for member, channels in held.items()
            if len(channels) != mosfets[member].fingers * mosfets[member].multiplier
        ]
        if short:
            raise LayoutError(
                f"same_metal {m.name}: {'; '.join(short)} drawn before the "
                "routing, whose gates it would keep its metal off"
            )
        for member, channels in held.items():
            for rect in channels:
                at = gate_at(member, rect)
                gates.append(_Gate(m.name, m.coverage, member, rect, at))
    # Each member's gate area and the area of it under the conductors of
    # other nets that are drawn before the routing, which the routing's
    # share of MP.10's 1 % leaves out.
    area: dict[str, int] = {}
    fixed: dict[str, int] = {}
    for name, members in intent_groups:
        held = techniques_gates(base_shapes, SameMetal(members, "none"), mosfets)
        for member, channels in held.items():
            area[member] = sum(c.width * c.height for c in channels)
            fixed[member] = sum(
                union_area(
                    Rect(
                        max(r.x0, c.x0),
                        max(r.y0, c.y0),
                        min(r.x1, c.x1),
                        min(r.y1, c.y1),
                    )
                    for s in base_shapes
                    if s.layer in COVERING
                    and s.net not in own[member]
                    and (r := s.rect).overlaps(c)
                )
                for c in channels
            )
            for rect in channels:
                gates.append(_Gate(name, "none", member, rect, gate_at(member, rect)))
    if not gates:
        return [], None, frozenset()
    stated_gates = [g for g in gates if g.statement not in intents]
    try:
        constraints.check_differences()
    except ConstraintError:
        # The solve reports the contradiction; nothing can be proven.
        return stated_gates, None, frozenset()
    bands: dict[tuple[object, ...], list[_Gate]] = {}
    for gate in gates:
        a = gate.at
        key = (gate.statement, a.y0, a.y1, a.x0.variable)
        bands.setdefault(key, []).append(gate)
    for band in bands.values():
        band.sort(key=lambda g: (g.at.x0.offset, g.member))
    # More than any distance between two coordinates of the solve: the
    # drawing's extent, twice round, and 0.1 mm.
    box = Rect.bounding(s.rect for s in base_shapes)
    big = 2 * (box.width + box.height) + 100_000
    pending: list[tuple[list[tuple[Difference, ...]], str, str]] = []
    # The shapes that cross the gates of each statement of equal coverage.
    crossing: dict[str, list[_Crossing]] = {}
    crossed_bands: set[_Crossed] = set()
    grid = snapshot.tech.grid
    # Where the routing crosses an edge of a gate of a group that asks for
    # no unrelated conductors: by member, each crossing's variable, the
    # gate's edge, the sign of its depth (the variable less the edge), and
    # the length of the member's gates that it covers a unit deep.
    crossed_by: dict[str, list[tuple[str, Expr, int, int]]] = {}
    crossed: list[str] = []

    def kept_beyond(
        low: Expr, high: Expr, reason: str, covers: Mapping[str, int], *, into: bool
    ) -> Difference:
        """``high >= low``, where ``high`` is a gate's edge, or a band's,
        that ``low`` stays short of, or ``low`` one that ``high`` stays
        beyond (``into``, where crossing it raises the other): where
        ``covers`` gives the length of each member's gates that crossing it
        a unit deep covers, of a group that asks for no unrelated
        conductors, the other may cross it as deep as the member's share of
        MP.10's 1 % lets it, at a point of the solve's between the edge and
        that depth, which the member's row holds within its share
        (``crossed_by``); else it stays beyond the edge."""
        if not covers:
            return _difference(low, high, reason)
        edge = high if into else low
        deepest = depth(covers)
        name = f"$crossing.{len(crossed)}"
        crossed.append(name)
        deep, shallow = (deepest, 0) if into else (0, deepest)
        constraints.add(edge.variable, name, edge.offset - shallow, reason, ())
        constraints.add(name, edge.variable, -edge.offset - deep, reason, ())
        for member, length in covers.items():
            crossed_by.setdefault(member, []).append(
                (name, edge, 1 if into else -1, length)
            )
        at = Expr(name, 0)
        return _difference(low, at, reason) if into else _difference(at, high, reason)

    def depth(covers: Mapping[str, int]) -> int:
        """How deep a crossing may go into gates that it covers so: the
        least share of MP.10's 1 % of its members' areas, on the grid."""
        if not covers:
            return 0
        deepest = min(
            max(0, area[m] // 100 - fixed[m]) // max(length, 1)
            for m, length in covers.items()
        )
        return deepest // grid * grid

    def cover(band: Sequence[_Gate], along: str, intent: bool) -> dict[str, int]:
        """The length of each member's gates of ``band`` that crossing them
        a unit deep covers, along x or along y: none of a statement's."""
        out: dict[str, int] = {}
        for g in band if intent else ():
            c = g.channel
            out[g.member] = out.get(g.member, 0) + (
                c.width if along == "x" else c.height
            )
        return out

    for f in footprints:
        if f.layer not in COVERING:
            continue
        what = f"{f.owner} ({f.layer}, {f.net})"
        for key, whole in bands.items():
            statement = whole[0].statement
            intent = statement in intents
            # Of a group's gates, those of the members that f's net isn't
            # a terminal of, as MP.10 counts a member's own nets.
            band = [g for g in whole if not intent or f.net not in own[g.member]]
            if not band:
                continue
            first, last = band[0].at, band[-1].at

            if any(
                constraints.holds(*_before(low, high))
                for low, high in (
                    (f.x1, first.x0),
                    (last.x1, f.x0),
                    (f.y1, first.y0),
                    (first.y1, f.y0),
                )
            ):
                continue
            across_y = constraints.holds(*_before(f.y0, first.y0)) and (
                constraints.holds(*_before(first.y1, f.y1))
            )
            across_x = constraints.holds(*_before(f.x0, first.x0)) and (
                constraints.holds(*_before(last.x1, f.x1))
            )
            wide = f.x1.offset - f.x0.offset if f.x0.variable == f.x1.variable else None
            choices: list[tuple[list[tuple[Difference, ...]], str]] = []
            if statement in equal and (
                crossings is None or (f.owner, f.layer, key) in crossings
            ):
                # Equal coverage: the solve sets where it crosses them, and
                # with it each member's share (_covered_equally).
                crosses = _crossing(constraints, f, band)
                if crosses is not None:
                    crossed_bands.add((f.owner, f.layer, key))
                    if crosses[3]:
                        crossing.setdefault(statement, []).append(crosses)
                    continue
            if across_y:
                options: list[tuple[Difference, ...]] = [
                    (
                        kept_beyond(
                            f.x1,
                            first.x0,
                            f"{what} left of {_gate_named(band[0])}",
                            cover(band[:1], "y", intent),
                            into=True,
                        ),
                    )
                ]
                narrow = 0
                for g, h in pairwise(band):
                    # As wide as the gap, and as deep as it may cross each
                    # gate beside it.
                    room = (
                        h.at.x0.offset
                        - g.at.x1.offset
                        + depth(cover((g,), "y", intent))
                        + depth(cover((h,), "y", intent))
                    )
                    if wide is not None and room < wide:
                        narrow += 1
                        continue
                    options.append(
                        (
                            kept_beyond(
                                g.at.x1,
                                f.x0,
                                f"{what} right of {_gate_named(g)}",
                                cover((g,), "y", intent),
                                into=False,
                            ),
                            kept_beyond(
                                f.x1,
                                h.at.x0,
                                f"{what} left of {_gate_named(h)}",
                                cover((h,), "y", intent),
                                into=True,
                            ),
                        )
                    )
                options.append(
                    (
                        kept_beyond(
                            last.x1,
                            f.x0,
                            f"{what} right of {_gate_named(band[-1])}",
                            cover(band[-1:], "y", intent),
                            into=False,
                        ),
                    )
                )
                fits = (
                    f", {narrow} of the gaps between them narrower than it"
                    if narrow
                    else ""
                )
                choices.append(
                    (
                        options,
                        f"{statement}: {what}, across the gates of "
                        f"{_listed_members(band)} from y = {_um(band[0].channel.y0)} "
                        f"to {_um(band[0].channel.y1)} um, beside them or between "
                        f"two where it fits{fits}",
                    )
                )
            elif across_x:
                choices.append(
                    (
                        [
                            (
                                kept_beyond(
                                    f.y1,
                                    first.y0,
                                    f"{what} below {_listed_members(band)}'s gates",
                                    cover(band, "x", intent),
                                    into=True,
                                ),
                            ),
                            (
                                kept_beyond(
                                    first.y1,
                                    f.y0,
                                    f"{what} above {_listed_members(band)}'s gates",
                                    cover(band, "x", intent),
                                    into=False,
                                ),
                            ),
                        ],
                        f"{statement}: {what}, along the gates of "
                        f"{_listed_members(band)} from x = {_um(band[0].channel.x0)} "
                        f"to {_um(band[-1].channel.x1)} um, below or above them",
                    )
                )
            else:
                for g in band:
                    c = g.at
                    sides = (
                        (f.x1, c.x0, "left of", "y", True),
                        (c.x1, f.x0, "right of", "y", False),
                        (f.y1, c.y0, "below", "x", True),
                        (c.y1, f.y0, "above", "x", False),
                    )
                    if any(
                        constraints.holds(*_before(low, high))
                        for low, high, *_ in sides
                    ):
                        continue
                    choices.append(
                        (
                            [
                                (
                                    kept_beyond(
                                        low,
                                        high,
                                        f"{what} {word} {_gate_named(g)}",
                                        cover((g,), along, intent),
                                        into=into,
                                    ),
                                )
                                for low, high, word, along, into in sides
                            ],
                            f"{statement}: {what} off {_gate_named(g)}, on one "
                            "of its sides",
                        )
                    )
            pending += [(options, reason, f.owner) for options, reason in choices]
    placed = snapshot.native_rows
    framed = placed is not None and bool(placed.frames)
    pruned, conflict = _propagated(constraints, pending, framed)
    # Each choice with the options that the others leave it, as the rows
    # are placed; replayed whole (Constraints.freed), for the room between
    # the rows, where the rows move. Where one can't hold, each is stated
    # whole, as the error asks for that room.
    for k, (options, reason, owner) in enumerate(pending):
        left = None if conflict is not None else pruned[k]
        if left is not None and len(left) < len(options):
            out = len(options) - len(left)
            reason += (
                f" ({out} of its {len(options)} places ruled out by the others "
                "as the rows stand)"
            )
        constraints.one_of(str(k), options, reason, (owner,), big, left)
    for number, m in enumerate(statements):
        if m.coverage == "equal":
            _covered_equally(
                constraints,
                number,
                m.name,
                m.members,
                [g for g in gates if g.statement == m.name],
                crossing.get(m.name, ()),
                base_shapes,
                big,
            )
    # Each member's gates under the routing's crossings, with what is drawn
    # over them before it, within MP.10's 1 % of their area.
    budgets: list[Row] = []
    for member, crossed_here in crossed_by.items():
        terms: list[tuple[str, int]] = []
        constant = max(0, area[member] // 100 - fixed[member]) // grid * grid
        for name, edge, sign, length in crossed_here:
            terms += [(name, sign * length), (edge.variable, -sign * length)]
            constant += sign * length * edge.offset
        linear, bound = _relative(constraints, terms, constant)
        divisor = gcd(*(abs(k) for _, k in linear)) if linear else 1
        budgets.append(
            Row(
                tuple((n, -k // divisor) for n, k in linear),
                -(bound // divisor),
                None,
                f"no unrelated conductors over {member}'s gates: the routing's "
                f"crossings of their edges cover at most 1 % of their "
                f"{area[member] / 1e6:g} um2 with what is drawn there before it "
                f"({fixed[member] / 1e6:g} um2)",
                (),
                unit=f"in {divisor * grid / 1e6:g} um2",
            )
        )
    if budgets:
        constraints.transient(budgets, ())
    return stated_gates, conflict, frozenset(crossed_bands)


# A choice of the same metal's, before it is stated: its options, its
# reason and the routing object that it keeps off a gate.
_Pending = tuple[list[tuple[Difference, ...]], str, str]


# A shape of a fixed extent that crosses a band of a statement of equal
# coverage, the band, the axis along which the solve places it, and each
# gate that it can cover (_Span).
_Crossing = tuple[Footprint, list[_Gate], str, list["_Span"]]

# A shape's crossing of a band of a statement of equal coverage, as the
# decide pass classifies it (`_kept_off`): its owner, its layer and the
# band's key.
_Crossed = tuple[str, str, tuple[object, ...]]

# A gate's member, its extent along the axis on which a shape that crosses
# it stands, from its frame or row, and how far across that axis the shape
# covers it, wherever it stands along the axis.
_Span = tuple[str, int, int, int]


def _classifying(
    graph: Graph,
    crossings: Collection[_Crossed] | None,
    names: Sequence[str],
    free: Sequence[str],
) -> Collection[_Crossed] | None:
    """``crossings`` for `_kept_off`: the shapes that cross a matched band
    under ``graph``'s statements of equal coverage as the discovery problem
    found them, or None for the keep-off to find them in this lowering's
    problem, which is the discovery problem where the rows' offsets are
    free (``free``, of ``names``) or there are none; refused on pinned rows
    where the graph states equal coverage, which would prove a crossing
    that only pinned gaps prove (decisions/authored_routing.md, "The
    lowering's input, the IR and the statements, ...")."""
    equal = any(m.coverage == "equal" for m in graph.same_metals)
    if crossings is None and equal and names and not free:
        raise AssertionError(
            "a lowering on pinned rows takes the crossings that the discovery "
            "problem found, and finds none"
        )
    return crossings


def _crossing(
    constraints: Constraints, f: Footprint, band: Sequence[_Gate]
) -> _Crossing | None:
    """How ``f`` crosses ``band``, where the solve can place it for a
    statement of equal coverage: a shape of a fixed width whose overlap
    with the gates in y the differences fix, as a column across the band
    or one that ends at a point in it, placed along x, from the gates'
    frame; or one of a fixed height whose overlap with each gate in x they
    fix, as a track along the band, placed along y, from their row. Its
    area over a gate is then linear in where it stands along that axis,
    between the points where its edges meet the gate's. None where neither
    holds, which the statement keeps off the gates."""
    first = band[0].at
    if f.x0.variable == f.x1.variable:
        low = _clamped(
            constraints, f.y0, first.y0.variable, first.y0.offset, first.y1.offset
        )
        high = _clamped(
            constraints, f.y1, first.y0.variable, first.y0.offset, first.y1.offset
        )
        if low is not None and high is not None:
            return (
                f,
                list(band),
                "x",
                [
                    (g.member, g.at.x0.offset, g.at.x1.offset, high - low)
                    for g in band
                    if high > low
                ],
            )
    if f.y0.variable == f.y1.variable:
        spans: list[_Span] = []
        for g in band:
            low = _clamped(
                constraints, f.x0, g.at.x0.variable, g.at.x0.offset, g.at.x1.offset
            )
            high = _clamped(
                constraints, f.x1, g.at.x0.variable, g.at.x0.offset, g.at.x1.offset
            )
            if low is None or high is None:
                return None
            if high > low:
                spans.append((g.member, g.at.y0.offset, g.at.y1.offset, high - low))
        return f, list(band), "y", spans
    return None


def _clamped(
    constraints: Constraints, edge: Expr, ref: str, low: int, high: int
) -> int | None:
    """Where ``edge`` stands from ``ref``, clamped to ``low`` and ``high``,
    if the differences fix it so: None where it can stand on either side
    of a point between them."""
    least, most = constraints.between(ref, edge.variable)
    if most is not None and most + edge.offset <= low:
        return low
    if least is not None and least + edge.offset >= high:
        return high
    if least is not None and least == most:
        return min(max(least + edge.offset, low), high)
    return None


def _covered_equally(
    constraints: Constraints,
    number: int,
    name: str,
    members: Sequence[str],
    gates: Sequence[_Gate],
    crossing: Sequence[_Crossing],
    base_shapes: Sequence[Shape],
    big: int,
) -> None:
    """``constraints`` that hold the equal coverage of statement ``name``,
    the graph's ``number``, which names its variables, over ``members``'
    ``gates``: on each conductor that the matching test
    reads, the members' shares of their gate area under metal within its
    tolerance of each other (``techniques.EQUAL_METAL``). A member's share
    is the area of its gates under the shapes drawn before the routing,
    which move with the gates, and under the shapes that cross a band of
    them, ``crossing``, which the solve places along an axis
    (``_crossing``). Between the points at which an edge of such a shape
    meets an edge of a gate, the area that it covers of each member's gates
    is linear in where it stands: which of the places between two such
    points it stands in is a binary for each, one of which holds, and how
    far past the place's start a variable of its own, from 0 to the place's
    width where it stands there and 0 elsewhere, so that where it stands,
    and the area, are linear in those (the multiple-choice form of a
    piecewise linear function, whose linear relaxation is the hull of its
    graph). A row for each pair of members and conductor holds their
    shares together. The rows and their variables are the solve's alone
    (``Constraints.transient``), and where the shape stands determines
    them. Each shape's area is counted alone: where two shapes on one
    conductor overlap over a gate, the lowering's check after the solve
    (``_check_kept_off``) measures the union, as the matching test
    does."""
    grid = constraints.grid
    # Further than any coordinate of the solve's from another.
    reach = -(-big // grid) * grid
    channels: dict[str, list[Rect]] = {m: [] for m in members}
    for gate in gates:
        channels[gate.member].append(gate.channel)
    # Each member's gate area, in grid units squared.
    area = {
        m: sum(c.area for c in found) // (grid * grid) for m, found in channels.items()
    }
    rows: list[Row] = []
    auxiliary: list[str] = []
    determined: list[Determined] = []
    # By conductor and member: the area of its gates covered wherever the
    # shapes stand, and each place's variable's coefficient in it.
    fixed: dict[tuple[str, str], int] = {}
    moving: dict[tuple[str, str], dict[str, int]] = {}
    for layer in COVERING:
        on = [s for s in base_shapes if s.layer == layer]
        for m, found in channels.items():
            fixed[(layer, m)] = covered_area(found, on) // (grid * grid)
    for k, (f, band, axis, spans) in enumerate(crossing):
        if axis == "x":
            at, ref, off0, off1 = (
                f.x0.variable,
                band[0].at.x0.variable,
                f.x0.offset,
                f.x1.offset,
            )
            across = (
                f"over the gates of {_listed_members(band)} from y = "
                f"{_um(band[0].channel.y0)} to {_um(band[0].channel.y1)} um"
            )
        else:
            at, ref, off0, off1 = (
                f.y0.variable,
                band[0].at.y0.variable,
                f.y0.offset,
                f.y1.offset,
            )
            across = (
                f"along the gates of {_listed_members(band)} from x = "
                f"{_um(band[0].channel.x0)} to {_um(band[-1].channel.x1)} um"
            )
        low, high = constraints.between(ref, at)
        first = -reach if low is None else low
        last = reach if high is None else high
        points = [
            first,
            *sorted(
                {
                    point
                    for _, g0, g1, _ in spans
                    for point in (g0 - off1, g0 - off0, g1 - off1, g1 - off0)
                    if first < point < last
                }
            ),
        ]
        if last > first:
            points.append(last)

        def covered(point: int, member: str, spans: Sequence[_Span] = spans) -> int:
            """The area of ``member``'s gates under the shape, where it
            stands at ``point`` from the frame or row, in grid units
            squared."""
            return sum(
                max(0, min(point + off1, g1) - max(point + off0, g0)) * w
                for m, g0, g1, w in spans
                if m == member
            ) // (grid * grid)

        what = f"{name}: {f.owner} ({f.layer}, {f.net})"

        def where(point: int, axis: str = axis, ref: str = ref) -> str:
            """``point`` from the frame or row, as a report says it."""
            if ref == "$zero":
                return f"{axis} = {_um(point)} um"
            return f"{ref} {'-' if point < 0 else '+'} {_um(abs(point))} um"

        for member in members:
            fixed[(f.layer, member)] += covered(first, member)
        places: list[str] = []
        inside: list[str] = []
        for j, (p, q) in enumerate(pairwise(points)):
            place = f"$past.{number}.{k}.{j}"
            chosen = f"{BINARY}{number}.{k}.{j}"
            width = (q - p) // grid
            places.append(place)
            inside.append(chosen)
            rows.append(
                Row(
                    ((place, 1),),
                    0,
                    None,
                    f"{what}, {across}: how far it stands past {where(p)}",
                    (f.owner,),
                )
            )
            rows.append(
                Row(
                    ((chosen, width), (place, -1)),
                    0,
                    None,
                    f"{what}, {across}: no further than {where(q)}, where it "
                    "stands between the two",
                    (f.owner,),
                )
            )
            for member in members:
                start_area = covered(p, member) - covered(first, member)
                slope = (covered(q, member) - covered(p, member)) // width
                terms = moving.setdefault((f.layer, member), {})
                if slope:
                    terms[place] = terms.get(place, 0) + slope
                if start_area:
                    terms[chosen] = terms.get(chosen, 0) + start_area
        if not places:
            continue
        if len(places) > 1:
            rows.append(
                Row(
                    tuple((c, 1) for c in inside),
                    1,
                    1,
                    f"{what}, {across}: in one of the places between where its "
                    "edges meet theirs",
                    (f.owner,),
                )
            )
        else:
            rows.append(Row(((inside[0], 1),), 1, 1, f"{what}, {across}", (f.owner,)))
        linear, constant = _relative(
            constraints,
            (
                (at, 1),
                (ref, -1),
                *((place, -1) for place in places),
                *((c, -(points[j] - first) // grid) for j, c in enumerate(inside)),
            ),
            first,
        )
        rows.append(
            Row(
                linear,
                constant,
                constant,
                f"{what}, {across}: where it stands, from {where(first)}",
                (f.owner,),
            )
        )
        auxiliary += places
        auxiliary += inside
        # Where the shape stands decides them, but at a point between two
        # places, where either covers as much.
        determined.append(
            (
                tuple(
                    n for n in (at, ref) if n != "$zero" and n not in constraints.pinned
                ),
                (*places, *inside),
            )
        )
    for layer in COVERING:
        for i, j in combinations(members, 2):
            # Their shares within the tolerance: area[j] times i's covered
            # area less area[i] times j's, within it times both areas,
            # each factor over the areas' greatest common divisor.
            common = gcd(area[i], area[j])
            fi, fj = area[j] // common, area[i] // common
            allowed = area[i] * fi * round(EQUAL_METAL * 10_000) // 10_000
            constant = fi * fixed[(layer, i)] - fj * fixed[(layer, j)]
            terms: dict[str, int] = {}
            for member, factor in ((i, fi), (j, -fj)):
                for place, slope in moving.get((layer, member), {}).items():
                    terms[place] = terms.get(place, 0) + factor * slope
            summed = tuple((place, c) for place, c in terms.items() if c)
            why = (
                f"{name}: {layer} over {i}'s and {j}'s gates, their shares of "
                f"their gate area within {EQUAL_METAL * 100:g} % of each other"
            )
            if not summed:
                if abs(constant) > allowed:
                    shares = ", ".join(
                        f"{m}'s {fixed[(layer, m)] / area[m] * 100:.3g} %"
                        for m in (i, j)
                    )
                    rows.append(
                        Row(
                            (), 1, None, f"{why}, wherever the routing stands: {shares}"
                        )
                    )
                continue
            # Over the coefficients' greatest common divisor, which the
            # integer sum holds within the bounds rounded inwards.
            divisor = gcd(*(c for _, c in summed))
            rows.append(
                Row(
                    tuple((place, c // divisor) for place, c in summed),
                    -((allowed + constant) // divisor),
                    (allowed - constant) // divisor,
                    f"{why}, as {fi} times {i}'s area under it less {fj} times {j}'s",
                    (),
                    unit=(
                        f"in {divisor * grid * grid / 1e6:g} um2, each $past a "
                        f"{grid} nm step"
                    ),
                )
            )
    constraints.transient(rows, auxiliary, determined)


def _relative(
    constraints: Constraints, terms: Sequence[tuple[str, int]], constant: int
) -> tuple[tuple[tuple[str, int], ...], int]:
    """``sum(terms) = constant``, ``constant`` in database units, as a row
    of the solve states it: each variable once, the pinned ones and the
    origin moved to the constant, which is in grid units."""
    kept: dict[str, int] = {}
    for n, k in terms:
        if n in constraints.pinned:
            constant -= k * constraints.pinned[n]
        elif n != "$zero":
            kept[n] = kept.get(n, 0) + k
    assert constant % constraints.grid == 0, constant
    return tuple((n, k) for n, k in kept.items() if k), constant // constraints.grid


def _propagated(
    constraints: Constraints, pending: Sequence[_Pending], framed: bool
) -> tuple[list[list[int]], Conflict | None]:
    """The options of each of ``pending``'s choices that the differences
    leave, by index, and the conflict of a choice that they leave none, if
    one is: an option is ruled out where the differences rule one of its
    differences out (the greatest that they let its ``b - a`` be is less
    than its distance), and a choice left one option takes it, whose
    differences then rule out others', in rounds, as a unit propagates in
    a satisfiability solver, until none changes. The conflict shows each
    choice that it takes from, with each option's rows and what rules each
    out, through the options that the choices before it were left; one that
    relates nothing across the rows first, as frames stand (``framed``)."""
    if not pending:
        return [], None
    rounds = _Rounds(constraints, pending)
    alive = [list(range(len(options))) for options, _, _ in pending]
    while True:
        scratch = rounds.closure(rounds.count)
        new: list[int] = []
        stuck: list[int] = []
        for k, (options, _, _) in enumerate(pending):
            if k in rounds.taken:
                continue
            for i in alive[k]:
                if _ruled_out(scratch, options[i]):
                    rounds.ruled[(k, i)] = rounds.count
            alive[k] = [i for i in alive[k] if (k, i) not in rounds.ruled]
            if not alive[k]:
                stuck.append(k)
            elif len(alive[k]) == 1:
                new.append(k)
        if stuck:
            # Of the choices that can't hold, the first whose conflict
            # relates nothing across the rows (across_rows), which no gap
            # between them changes, else the first.
            found = [rounds.explained(k) for k in stuck]
            return alive, next(
                (c for c in found if not across_rows(c, framed)), found[0]
            )
        if not new:
            return alive, None
        rounds.take({k: alive[k][0] for k in new})
        try:
            rounds.closure(rounds.count).check_differences()
        except ConstraintError as error:
            assert error.conflict is not None
            return alive, rounds.explained(None, error.conflict)


class _Rounds:
    """The rounds in which ``_propagated`` rules choices' options out and
    takes the one option that a choice is left: what rules an option out
    in a round is the differences and the options taken before it, which
    explain each other in the order taken, never in a circle."""

    def __init__(self, constraints: Constraints, pending: Sequence[_Pending]) -> None:
        self.constraints = constraints
        self.pending = pending
        # How many rounds have taken options.
        self.count = 0
        # The option that each choice took, and the round that it took
        # it in.
        self.taken: dict[int, tuple[int, int]] = {}
        # The round in which each option was ruled out, by choice and
        # option.
        self.ruled: dict[tuple[int, int], int] = {}
        # The choice whose option adds each difference, as the edges
        # state it.
        self.by_edge: dict[tuple[str, str, int, str], int] = {}
        self._closures: dict[int, Constraints] = {}

    def take(self, chosen: Mapping[int, int]) -> None:
        """Each of ``chosen``'s choices takes its option, in this round,
        and the next round begins."""
        grid = self.constraints.grid
        for k, option in chosen.items():
            self.taken[k] = (option, self.count)
            for a, b, distance, why, _ in self.pending[k][0][option]:
                a, b, units = self.constraints.unpinned(a, b, distance)
                self.by_edge[(a, b, units * grid, why)] = k
        self.count += 1

    def closure(self, upto: int) -> Constraints:
        """The differences with the options taken in the rounds before
        ``upto``."""
        found = self._closures.get(upto)
        if found is None:
            found = self.constraints.freed([])
            for k, (option, r) in self.taken.items():
                if r < upto:
                    for a, b, distance, why, of in self.pending[k][0][option]:
                        found.add(a, b, distance, why, of)
            self._closures[upto] = found
        return found

    def explained(self, last: int | None, cycle: Conflict | None = None) -> Conflict:
        """The conflict that propagating the choices found: the choice
        ``last``, which none of its options can hold, or a ``cycle`` of
        differences through options that choices took; with each choice
        that it takes from, its rows as ``Constraints.one_of`` states them,
        its binaries shown as the relations that they state, and for each
        option ruled out the longest path of differences that rules it out
        in the round that ruled it out."""
        grid = self.constraints.grid
        rows: list[Row] = []
        shown: set[int] = set()
        todo: list[int] = [] if last is None else [last]
        if cycle is not None:
            for row in cycle.rows:
                after = next((n for n, k in row.terms if k > 0), "$zero")
                before = next((n for n, k in row.terms if k < 0), "$zero")
                k = self.by_edge.get((before, after, row.lower * grid, row.reason))
                if k is not None:
                    todo.append(k)
                else:
                    rows.append(row)
        while todo:
            k = todo.pop(0)
            if k in shown:
                continue
            shown.add(k)
            options, reason, owner = self.pending[k]
            binaries = [f"{CHOICE}{k}.{i}" for i in range(len(options))]
            for i, option in enumerate(options):
                for a, b, distance, why, of in option:
                    a, b, units = self.constraints.unpinned(a, b, distance)
                    terms = _at_zero(((b, 1), (a, -1), (binaries[i], -1)))
                    rows.append(Row(terms, units - 1, None, why, of))
                r = self.ruled.get((k, i))
                if r is None:
                    continue
                closure = self.closure(r)
                a, b, _ = next(
                    self.constraints.unpinned(a, b, distance)
                    for a, b, distance, _, _ in option
                    if (high := closure.between(a, b)[1]) is not None
                    and high < distance
                )
                for edge in closure.path(b, a):
                    key = (edge.before, edge.after, edge.distance, edge.reason)
                    j = self.by_edge.get(key)
                    if j is not None:
                        todo.append(j)
                        continue
                    terms = _at_zero(((edge.after, 1), (edge.before, -1)))
                    rows.append(
                        Row(terms, edge.distance // grid, None, edge.reason, edge.names)
                    )
            rows.append(Row(tuple((b, 1) for b in binaries), 1, None, reason, (owner,)))
        unique = list(dict.fromkeys(rows))
        return Conflict(
            tuple(unique), grid, None, len(self.constraints.edges), chooses=True
        )


def _ruled_out(constraints: Constraints, option: Sequence[Difference]) -> bool:
    """Whether the differences rule ``option`` out: the greatest that they
    let one of its differences' ``b - a`` be is less than its distance."""
    for a, b, distance, _, _ in option:
        _, high = constraints.between(a, b)
        if high is not None and high < distance:
            return True
    return False


def _at_zero(terms: Sequence[tuple[str, int]]) -> tuple[tuple[str, int], ...]:
    """``terms`` without the origin, which is 0."""
    return tuple((n, k) for n, k in terms if n != "$zero")


def _before(low: Expr, high: Expr) -> tuple[str, str, int]:
    """``high >= low`` as a difference ``b >= a + distance``: a, b and the
    distance."""
    return low.variable, high.variable, low.offset - high.offset


def _difference(low: Expr, high: Expr, reason: str) -> Difference:
    """``high >= low``, with ``reason``, a difference of a choice's option,
    which names the routing object that its reason begins with."""
    a, b, distance = _before(low, high)
    return a, b, distance, reason, (reason.split(" ", 1)[0],)


def _gate_named(gate: _Gate) -> str:
    """A gate as a constraint's reason names it."""
    c = gate.channel
    return f"{gate.member}'s gate at x = {_um(c.x0)} to {_um(c.x1)} um"


def _listed_members(band: Sequence[_Gate]) -> str:
    """The members whose gates ``band`` holds, in its order, as a reason
    lists them: ``M1``, ``M1 and M2``, ``M1, M0 and M2``."""
    members = list(dict.fromkeys(g.member for g in band))
    if len(members) == 1:
        return members[0]
    return f"{', '.join(members[:-1])} and {members[-1]}"


def _check_kept_off(
    gates: Sequence[_Gate],
    drawn: Sequence[tuple[str, Shape]],
    base_shapes: Sequence[Shape],
) -> None:
    """Refuse what the lowering draws over a gate that a statement of the
    same metal keeps its metal off, a fill that it draws after its solve,
    at the chosen coordinates, which the solve doesn't place; and shares
    of a statement of equal coverage that the shapes drawn, with those
    drawn before the routing, leave further apart than the matching test
    allows, where shapes on one conductor overlap over a gate, which the
    solve counts once for each (``_covered_equally``), or a fill stands
    over one."""
    for owner, shape in drawn:
        if shape.layer not in COVERING:
            continue
        for gate in gates:
            if gate.coverage == "none" and shape.rect.overlaps(gate.channel):
                raise LayoutError(
                    f"{gate.statement}: {owner} ({shape.layer}, {shape.net}) at "
                    f"{shape.rect} stands over {gate.member}'s gate at "
                    f"{gate.channel}, though the solve kept the routing off it: "
                    "the lowering draws it after the solve, at the chosen "
                    "coordinates"
                )
    found: dict[str, dict[str, list[Rect]]] = {}
    for gate in gates:
        if gate.coverage == "equal":
            found.setdefault(gate.statement, {}).setdefault(gate.member, []).append(
                gate.channel
            )
    if not found:
        return
    covering = [s for s in base_shapes if s.layer in COVERING]
    covering += [s for _, s in drawn if s.layer in COVERING]
    for statement, channels in found.items():
        wrong = unequal_shares(channels, covering)
        if wrong:
            raise LayoutError(
                f"{statement}: {'; '.join(wrong)}, as drawn, though the solve "
                "placed the routing that crosses the gates for shares within "
                "it: shapes on one conductor overlap over a gate, whose area "
                "the solve counts once for each, or the lowering draws a fill "
                "over one after the solve"
            )


def _anchored(
    placed: NativeRows | None,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect],
) -> tuple[
    dict[str, int], dict[str, str], dict[str, str], dict[str, str], dict[str, str]
]:
    """What moves with each of the ``placed`` native rows: the variable of
    each row's offset ($row.<name>) with the offset, which the solve pins
    it at, and where frames stand side by side, of each frame's across
    ($frame.<name>) with its; the variable of the row of each of the
    graph's pins, by its node, and of each object, by name (``_row_of``);
    and the variable of the frame of each, where frames stand side by side.
    Others stay where they are."""
    if placed is None:
        return {}, {}, {}, {}, {}
    rows_at = {"$row." + r.declaration.name: r.offset for r in placed.rows}
    rows_at |= {"$frame." + f.name: f.offset for f in placed.frames}
    frame_of = _frame_of(placed)
    windows = {name: shape.rect for name, shape in placed.pins.items()}
    pin_rows: dict[str, str] = {}
    pin_frames: dict[str, str] = {}
    for n in graph.nodes:
        if isinstance(n, Pin) and n.source in pins:
            row = _row_of(placed, n.source, pins[n.source].rect, windows)
            if row is not None:
                pin_rows[n.name] = "$row." + row
                if row in frame_of:
                    pin_frames[n.name] = frame_of[row]
    object_rows: dict[str, str] = {}
    object_frames: dict[str, str] = {}
    for name, rect in objects.items():
        row = _row_of(placed, name, rect, placed.objects)
        if row is not None:
            object_rows[name] = "$row." + row
            if row in frame_of:
                object_frames[name] = frame_of[row]
    return rows_at, pin_rows, object_rows, pin_frames, object_frames


def _frame_of(placed: NativeRows) -> dict[str, str]:
    """The variable of each row's frame's offset across ($frame.<name>), by
    the row's name, where frames stand side by side; else none."""
    return {
        r.declaration.name: "$frame." + r.frame for r in placed.rows if placed.frames
    }


def _shape_frames(placed: NativeRows | None) -> dict[Shape, str]:
    """The variable of the frame of each of the rows' shapes, where frames
    stand side by side."""
    if placed is None or not placed.frames:
        return {}
    frame_of = _frame_of(placed)
    return {s: frame_of[r] for s, r in placed.owners.items()}


def _row_of(
    placed: NativeRows, name: str, rect: Rect, own: Mapping[str, Rect]
) -> str | None:
    """The row that a pin's window or an object's bound moves with:
    ``placed``'s own, as placed there (``own``, by name); or a window or a
    bound of the routing's own that lies within one row's envelope across
    the rows, and where frames stand side by side, across them too."""
    if own.get(name) == rect and name in placed.anchors:
        return placed.anchors[name]
    within = [
        r.declaration.name
        for r in placed.rows
        if r.envelope.y0 <= rect.y0
        and rect.y1 <= r.envelope.y1
        and (
            not placed.frames or (r.envelope.x0 <= rect.x0 and rect.x1 <= r.envelope.x1)
        )
    ]
    return within[0] if len(within) == 1 else None


def _moved(
    placed: NativeRows,
    moved: NativeRows,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect],
) -> tuple[dict[str, Shape], dict[str, Rect]]:
    """``pins`` and ``objects`` where the rows ``placed`` stand ``moved``:
    each that moves with a row (``_row_of``) by as much as the row, and
    across by as much as its frame."""
    across = {
        f.name: m.offset - f.offset
        for f, m in zip(placed.frames, moved.frames, strict=True)
    }
    by = {
        r.declaration.name: (across.get(r.frame, 0), m.offset - r.offset)
        for r, m in zip(placed.rows, moved.rows, strict=True)
    }
    windows = {name: shape.rect for name, shape in placed.pins.items()}
    new_pins: dict[str, Shape] = {}
    for name, shape in pins.items():
        row = _row_of(placed, name, shape.rect, windows)
        dx, dy = by[row] if row is not None else (0, 0)
        new_pins[name] = replace(shape, rect=shape.rect.moved(dx, dy))
    new_objects: dict[str, Rect] = {}
    for name, rect in objects.items():
        row = _row_of(placed, name, rect, placed.objects)
        new_objects[name] = rect.moved(*(by[row] if row is not None else (0, 0)))
    return new_pins, new_objects


def _moves[K](
    moved: Mapping[str, int], frames: Mapping[K, str], rows: Mapping[K, str]
) -> Callable[[K], tuple[int, int]]:
    """How far what stands on the rows moves, by its key, where the
    single-cut pass moves the rows and the frames by ``moved``, by their
    variables: across with its frame (``frames``), up with its row
    (``rows``)."""
    return lambda key: (
        moved.get(frames.get(key, ""), 0),
        moved.get(rows.get(key, ""), 0),
    )


def _reported(
    found: _Made,
    placed: NativeRows,
    conflict: Conflict,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """The room that an error reports: with the gaps that the layout pins
    held, where it lets some widen and that fits; else with every gap
    free, which says what pinned gap to free; each set of ``alike`` held
    equal either way."""
    if placed.any_free:
        held = _room(*found, placed, conflict, hold=True, alike=alike)
        if held is not None and held.widens:
            return held
    return _room(*found, placed, conflict, alike=alike)


def _moving(
    proofs: Constraints,
    owner: str,
    shape: Shape,
    shape_rows: Mapping[Shape, str],
    rows_at: Mapping[str, int],
    shape_frames: Mapping[Shape, str],
) -> Footprint:
    """``shape`` where it is, but moving with its native row across the rows
    where ``proofs`` don't pin the row, and with its frame across the frames
    where they don't pin the frame."""
    row = shape_rows.get(shape)
    frame = shape_frames.get(shape)
    if row is not None and row in proofs.pinned:
        row = None
    if frame is not None and frame in proofs.pinned:
        frame = None
    if row is None and frame is None:
        return _fixed(owner, shape)
    r = shape.rect
    up = rows_at[row] if row is not None else 0
    across = rows_at[frame] if frame is not None else 0
    return Footprint(
        owner,
        shape.layer,
        shape.net,
        Expr(frame or "$zero", r.x0 - across),
        Expr(row or "$zero", r.y0 - up),
        Expr(frame or "$zero", r.x1 - across),
        Expr(row or "$zero", r.y1 - up),
    )


def _room(
    constraints: Constraints,
    given: int,
    bounds: _Bounds,
    placed: NativeRows | None,
    conflict: Conflict | None,
    *,
    hold: bool = False,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """What room between the ``placed`` rows ``constraints`` need, which
    can't hold as the rows are placed, for its ``conflict``: none to report
    where the conflict relates nothing across the rows (no y, such as a row
    of x alone, which no gap changes); else the least gaps at which they can
    hold, every row's order and x kept, and the room None where none can,
    or where the solve can't determine them, as where its least gaps depend
    on its box or it is unanchored, which it then says
    (``Room.undetermined``).

    The rows' offsets are freed, the bottom row's but kept where it is, and
    each row moves up by as much as the gaps below it widen: every gap at
    least as wide as placed, which kept the rows as far apart as the rules
    between them want, so that, wider, it does too; and each transistor row
    within the latch-up distance of the tap rows that hold it with every gap
    at its least (``NativeRows.reaches``): the one alone, or the two either
    side together, at the bound that every step holding it implies, the one
    rule that keeps rows together, a step's spaces (``NativeRows.stepped``)
    the solve's choice. The least gaps: the top row as low as it can be, the
    rows' span the least, then each row in turn from the bottom up. The
    accesses' landings are bounded by the native metal in their lanes but
    for what the relations prove them clear of with the rows free: a proof
    that holds only where the rows are placed may not hold further apart.

    ``given`` of the relations that ``constraints`` were given come before
    the accesses' ``bounds``, which are made again with the rows free. With
    ``hold``, the gaps that the layout pins (``NativeRows.free``, and
    between frames ``NativeRows.frames_free``) stay as they are."""
    if placed is None or conflict is None or len(placed.rows) < 2:
        return None
    if not across_rows(conflict, bool(placed.frames)):
        return None
    return _lowest_room(constraints, given, bounds, placed, hold=hold, alike=alike)


def across_rows(conflict: Conflict, framed: bool) -> bool:
    """Whether ``conflict`` relates coordinates across native rows, which
    the gaps between them change: a y, or the cell's top or bottom edge;
    and where frames stand side by side (``framed``), an x, or the cell's
    left or right edge, which relate them across the frames. A conflict
    that relates none can't hold whatever the gaps."""
    across = ("$left", "$right") if framed else ()
    return any(
        name.endswith(".y")
        or name in ("$top", "$bottom")
        or (framed and name.endswith(".x"))
        or name in across
        for row in conflict.rows
        for name, _ in row.terms
    )


def _lowest_room(
    constraints: Constraints,
    given: int,
    bounds: _Bounds,
    placed: NativeRows,
    *,
    hold: bool = False,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """The least gaps at which ``constraints`` hold, as ``_room`` finds
    them, whether or not they hold as the rows are placed, and each set of
    ``alike`` equal (``_held_alike``)."""
    if placed.frames:
        return _frames_room(constraints, given, bounds, placed, hold=hold, alike=alike)
    if len(placed.rows) < 2:
        return None
    rows = placed.rows
    names = ["$row." + r.declaration.name for r in rows]
    try:
        freed = constraints.freed(names[:-1], given)
    except LayoutError:
        return None  # the relations don't hold freed as they did pinned
    free = placed.free or (False,) * (len(rows) - 1)
    for upper, lower, u, v, loose in zip(
        rows, rows[1:], names, names[1:], free, strict=False
    ):
        apart = upper.offset - lower.offset
        between = f"{upper.declaration.name} above {lower.declaration.name}"
        freed.add(v, u, apart, f"{between} at least as far as placed")
        if hold and not loose:
            freed.add(u, v, -apart, f"{between} as placed, pinned")
    for reach in placed.reaches:
        freed.add(
            "$row." + reach.upper, "$row." + reach.lower, -reach.most, reach.reason
        )
    try:
        _held_alike(freed, placed, names, alike)
        for edge in bounds(freed)[0]:
            freed.add(*edge)
        lowest = freed.lowest(names[-2::-1], narrow=True)
    except ConstraintError as error:
        return Room(None, conflict=error.conflict)
    except (BoxDependent, Unanchored) as error:
        return Room(None, undetermined=_undetermined(error))
    except UnspecifiedGeometry:
        return Room(None)
    except WorkLimit:
        raise
    except LayoutError:
        return None  # the solver didn't settle it
    lowest[names[-1]] = rows[-1].offset
    return Room(
        tuple(
            RowGap(
                upper.declaration.name,
                lower.declaration.name,
                upper.envelope.y0 - lower.envelope.y1,
                upper.envelope.y0
                - lower.envelope.y1
                + (lowest[u] - upper.offset)
                - (lowest[v] - lower.offset),
                loose,
            )
            for upper, lower, u, v, loose in zip(
                rows, rows[1:], names, names[1:], free, strict=False
            )
        )
    )


def _undetermined(error: BoxDependent | Unanchored) -> str:
    """Why a room's solve couldn't determine its gaps (Room.undetermined),
    as ``error`` says."""
    if isinstance(error, Unanchored):
        return f"its solve is unanchored: nothing anchors {list(error.names)}"
    return (
        "its least gaps depend on the metric solver's box: at them, some "
        "coordinates stand only beyond half of it, where nothing anchors them"
    )


def _held_alike(
    freed: Constraints,
    placed: NativeRows,
    names: Sequence[str],
    alike: Sequence[Sequence[int]],
) -> None:
    """Hold each set of ``alike``'s gaps between ``placed``'s rows (by their
    place in ``NativeRows.adjacent``) equal in ``freed``, whose variables
    ``names`` are the rows' offsets: a gap is the difference of its two
    rows' offsets and what it was placed at beyond it, so two gaps equal are
    a relation of four offsets, of the rows that no relation frees as of
    those that it does. A pinned gap among them is held as placed, so the
    others are held to it."""
    rows = placed.rows

    def gap(k: int) -> tuple[int, int, int, str]:
        u, v = placed.adjacent[k]
        upper, lower = rows[u], rows[v]
        apart = upper.envelope.y0 - lower.envelope.y1
        named = f"{upper.declaration.name} to {lower.declaration.name}"
        return u, v, apart - upper.offset + lower.offset, named

    for images in alike:
        u, v, c, named = gap(images[0])
        for k in images[1:]:
            u2, v2, c2, image = gap(k)
            freed.summed(
                ((names[u], 1), (names[v], -1), (names[u2], -1), (names[v2], 1)),
                c2 - c,
                f"the gap {named} as wide as {image}, its image under the "
                "picture's symmetry",
            )


def _frames_room(
    constraints: Constraints,
    given: int,
    bounds: _Bounds,
    placed: NativeRows,
    *,
    hold: bool = False,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """``_lowest_room`` where frames stand side by side: each frame's rows'
    offsets freed but its aligned row's (``NativeRows.aligned``), held where
    it stands, as the single-cut pass's relations, which free every row,
    don't hold it, so that the alignment holds; and each frame's offset
    across freed but the first's, each gap between the frames at least as
    wide as placed, the rules between their shapes where they stand. With
    ``hold``, the gaps that the layout pins stay as they are, between the
    frames as between the rows. The least gaps: the frames' span the
    least, then their width, then each row in turn, from the aligned row
    on, as near it as it can be, then each frame as far left as it can
    be."""
    rows = placed.rows
    names = ["$row." + r.declaration.name for r in rows]
    top = placed.align == "top"
    bottom = placed.align == "bottom"
    own: dict[str, list[int]] = {}
    for i, r in enumerate(rows):
        own.setdefault(r.frame, []).append(i)
    aligned = dict(zip((f.name for f in placed.frames), placed.aligned, strict=True))
    kept = set(aligned.values())
    frames = ["$frame." + f.name for f in placed.frames]
    try:
        freed = constraints.freed(
            [n for i, n in enumerate(names) if i not in kept] + frames[1:], given
        )
    except LayoutError:
        return None  # the relations don't hold freed as they did pinned
    for i in kept:
        why = "the alignment, where it stands"
        freed.add("$zero", names[i], rows[i].offset, why)
        freed.add(names[i], "$zero", -rows[i].offset, why)
    for (u, v), loose in zip(placed.adjacent, placed.free, strict=True):
        upper, lower = rows[u], rows[v]
        apart = upper.offset - lower.offset
        between = f"{upper.declaration.name} above {lower.declaration.name}"
        freed.add(names[v], names[u], apart, f"{between} at least as far as placed")
        if hold and not loose:
            freed.add(names[u], names[v], -apart, f"{between} as placed, pinned")
    for (a, b), loose in zip(pairwise(placed.frames), placed.frames_free, strict=True):
        apart = b.offset - a.offset
        between = f"frame {b.name} right of frame {a.name}"
        freed.add(
            "$frame." + a.name,
            "$frame." + b.name,
            apart,
            f"{between} at least as far as placed",
        )
        if hold and not loose:
            freed.add(
                "$frame." + b.name, "$frame." + a.name, -apart, f"{between}, pinned"
            )
    for reach in placed.reaches:
        freed.add(
            "$row." + reach.upper, "$row." + reach.lower, -reach.most, reach.reason
        )
    # The frames' span, from the aligned rows to the furthest of the others'
    # envelopes, below them and above them, and their width, to the last
    # frame's envelope.
    ties: list[str] = []
    for f in placed.frames:
        indices = own[f.name]
        if not bottom:
            lowest = rows[indices[-1]]
            freed.add(
                "$floor",
                "$row." + lowest.declaration.name,
                lowest.offset - f.envelope.y0,
                "the frames' span",
            )
        if not top:
            upper = rows[indices[0]]
            freed.add(
                "$row." + upper.declaration.name,
                "$ceiling",
                f.envelope.y1 - upper.offset,
                "the frames' span",
            )
        # Each row as near the aligned one as it can be, from it on: below
        # it, as high as it can be, its image as low; above it, as low.
        at = indices.index(aligned[f.name])
        for i in indices[at + 1 :]:
            freed.reflected(
                "$high." + rows[i].declaration.name, names[i], 0, "a row's height"
            )
            ties.append("$high." + rows[i].declaration.name)
        ties += [names[i] for i in indices[at - 1 :: -1] if at > 0]
    last = placed.frames[-1]
    freed.add(frames[-1], "$width", last.envelope.x1 - last.offset, "the frames' width")
    ties += frames[1:]
    span = (
        {"$floor": -1}
        if top
        else {"$ceiling": 1}
        if bottom
        else {"$ceiling": 1, "$floor": -1}
    )
    try:
        _held_alike(freed, placed, names, alike)
        for edge in bounds(freed)[0]:
            freed.add(*edge)
        values = freed.least(span, {"$width": 1}, ties)
    except ConstraintError as error:
        return Room(None, conflict=error.conflict, framed=True)
    except (BoxDependent, Unanchored) as error:
        return Room(None, framed=True, undetermined=_undetermined(error))
    except UnspecifiedGeometry:
        return Room(None, framed=True)
    except WorkLimit:
        raise
    except LayoutError:
        return None  # the solver didn't settle it
    for i in kept:
        values[names[i]] = rows[i].offset
    values[frames[0]] = placed.frames[0].offset
    gaps = tuple(
        RowGap(
            rows[u].declaration.name,
            rows[v].declaration.name,
            rows[u].envelope.y0 - rows[v].envelope.y1,
            rows[u].envelope.y0
            - rows[v].envelope.y1
            + (values[names[u]] - rows[u].offset)
            - (values[names[v]] - rows[v].offset),
            loose,
            rows[u].frame,
        )
        for (u, v), loose in zip(placed.adjacent, placed.free, strict=True)
    )
    between = tuple(
        FrameGap(
            a.name,
            b.name,
            b.envelope.x0 - a.envelope.x1,
            b.envelope.x0
            - a.envelope.x1
            + (values["$frame." + b.name] - b.offset)
            - (values["$frame." + a.name] - a.offset),
            loose,
        )
        for (a, b), loose in zip(
            pairwise(placed.frames), placed.frames_free, strict=True
        )
    )
    return Room(gaps, frames=between, framed=True)


def _frame_rows(
    constraints: Constraints,
    placed: NativeRows,
    names: Sequence[str],
    alike: Sequence[Sequence[int]],
) -> None:
    """The relations of frames side by side in the discovery problem, whose
    rows' and frames' offsets the one solve places (decisions/
    authored_routing.md, "Frames side by side are placed in the one solve,
    ..."): each frame's rows as a stack's (`_gap_rows`); each frame's
    aligned row (`NativeRows.aligned`) level with the first frame's, as
    placed, so that placing the frames again puts every row where the solve
    put it; and each two neighbouring frames' envelopes at least 0 apart."""
    _gap_rows(constraints, placed, names, alike)
    rows = placed.rows
    first, *others = placed.aligned
    for k in others:
        apart = rows[k].offset - rows[first].offset
        why = (
            f"frame {rows[k].frame}'s {rows[k].declaration.name} aligned with "
            f"frame {rows[first].frame}'s {rows[first].declaration.name}"
        )
        constraints.add(names[first], names[k], apart, why)
        constraints.add(names[k], names[first], -apart, why)
    for a, b in pairwise(placed.frames):
        constraints.add(
            "$frame." + a.name,
            "$frame." + b.name,
            (a.envelope.x1 - a.offset) - (b.envelope.x0 - b.offset),
            f"frame {b.name} right of frame {a.name}",
        )


def _frames_later(
    constraints: Constraints,
    tech: Tech,
    placed: NativeRows,
    names: Sequence[str],
    big: int,
    dry: bool,
) -> None:
    """What joins the solve of frames side by side after the discovery: the
    statements' bounds on the gaps (`_stated_gaps`, `_between_frames`), but
    in the single-cut pass (``dry``); the rules between the frames' shapes
    (`_frames_apart`); and the rows' latch-up steps (`_stepped_limits`)."""
    _stated_gaps(constraints, placed, names, dry)
    pinned = {} if dry else _between_frames(constraints, placed)
    _frames_apart(constraints, tech, placed, big, pinned)
    _stepped_limits(constraints, placed, big)


def _between_frames(constraints: Constraints, placed: NativeRows) -> dict[int, int]:
    """Each gap between the frames at least its stated least, between their
    envelopes, the frames' offsets across their variables ($frame.<name>);
    and of the gaps that the layout pins, by the later frame's place, the
    least distance between the frames' offsets that the stated gap asks,
    which `_frames_apart` holds as the larger of it and what the rules
    ask: on the grid, rounded up once, as placement snaps a frame's offset
    up, so that the two bounds are one distance."""
    frames = placed.frames
    pinned: dict[int, int] = {}
    for k, ((a, b), gap, loose) in enumerate(
        zip(pairwise(frames), placed.frame_gaps, placed.frames_free, strict=True)
    ):
        least = gap.nm if isinstance(gap, AtLeast) else gap
        distance = (a.envelope.x1 - a.offset) - (b.envelope.x0 - b.offset) + least
        distance = -(-distance // constraints.grid) * constraints.grid
        constraints.add(
            "$frame." + a.name,
            "$frame." + b.name,
            distance,
            f"frame {b.name} at least {_um(least)} um right of frame {a.name}",
        )
        if not loose:
            pinned[k + 1] = distance
    return pinned


def _frames_apart(
    constraints: Constraints,
    tech: Tech,
    placed: NativeRows,
    big: int,
    pinned: Mapping[int, int],
) -> None:
    """Each two shapes of two frames that placement's rules keep apart
    (`native.facing`), apart across, the later frame right of the earlier
    by what they ask, or up and down, the later's above the earlier's or
    below it, or, a top plate's projection, enclosed by the metal: a choice
    of the solve's, its options that the differences rule out dropped, a
    pair with one left a row; only those whose need across exceeds the
    least that the differences let the frames stand apart. Each gap
    between frames that the layout pins (``pinned``) is the larger of the
    stated gap and the required gap (decisions/authored_routing.md, "Frames
    side by side are placed in the one solve, ..."): no wider than the
    stated gap, or than what a pair of the later frame and any earlier one
    that faces asks, a choice too (`_facing_at`)."""
    frames = placed.frames
    views = [
        replace(
            placed,
            rows=tuple(r for r in placed.rows if r.frame == f.name),
            shapes=f.shapes,
        )
        for f in frames
    ]
    widest: dict[int, list[list[Difference]]] = {k: [] for k in pinned}
    grid = constraints.grid
    n = 0
    for k in range(1, len(frames)):
        for i in range(k):
            a, b = "$frame." + frames[i].name, "$frame." + frames[k].name
            shift = frames[k].offset - frames[i].offset
            low, _ = constraints.between(a, b)
            nearer = (low if low is not None else -big) - shift
            why = (
                f"frames {frames[i].name} and {frames[k].name}: their shapes "
                "apart by the rules between them"
            )
            for f in native_rows.facing(tech, [views[i]], views[k], nearer):
                across = -(-(f.need + shift) // grid) * grid
                options = _sides_apart(f, a, b, shift, across, why)
                kept = [options[0]] + [
                    o
                    for o in options[1:]
                    if all(
                        (high := constraints.between(u, v)[1]) is None or high >= d
                        for u, v, d, _, _ in o
                    )
                ]
                if len(kept) == 1:
                    for difference in kept[0]:
                        constraints.add(*difference)
                else:
                    constraints.one_of(f"frames.{n}", kept, why, (), big)
                    n += 1
                if k in widest:
                    widest[k].append(_facing_at(f, a, b, across, grid, why))
    for k, distance in pinned.items():
        a, b = "$frame." + frames[k - 1].name, "$frame." + frames[k].name
        why = (
            f"frame {frames[k].name} as stated from frame {frames[k - 1].name}, "
            "or as the rules between their shapes ask"
        )
        options = [[(b, a, -distance, why, ())], *widest[k]]
        if len(options) == 1:
            constraints.add(*options[0][0])
        else:
            constraints.one_of(f"frames.pinned.{k}", options, why, (), big)


def _sides_apart(
    f: native_rows.Facing, a: str, b: str, shift: int, across: int, why: str
) -> list[list[Difference]]:
    """The ways that ``f``'s two shapes keep apart, each the differences
    that it holds between the frames' offsets across (``a``, ``b``, ``b``'s
    frame ``shift`` right of ``a``'s as placed) and the rows' offsets that
    the shapes' edges move with (`native.Facing`): across, the later right
    of the earlier by ``across``, on the grid; the later's shape above the
    earlier's, or below it; and a top plate's projection enclosed by the
    metal."""
    (a_low, a_bottom), (a_high, a_top) = f.left_edges
    (b_low, b_bottom), (b_high, b_top) = f.right_edges

    def rows(lower: str, upper: str, distance: int) -> Difference:
        # The row ``upper`` at least ``distance`` above the row ``lower``.
        return ("$row." + lower, "$row." + upper, distance, why, ())

    space = f.space
    above = [rows(a_high, b_low, a_top + space - b_bottom)]
    below = [rows(b_high, a_low, b_top + space - a_bottom)]
    if not f.plate:
        return [[(a, b, across, why, ())], above, below]
    l, r = f.left, f.right
    if f.plate == "left":
        enclosed = [
            (b, a, r.x0 - l.x0 - shift, why, ()),
            (a, b, l.x1 - r.x1 + shift, why, ()),
            rows(b_low, a_low, b_bottom - a_bottom),
            rows(a_high, b_high, a_top - b_top),
        ]
    else:
        enclosed = [
            (a, b, l.x0 - r.x0 + shift, why, ()),
            (b, a, r.x1 - l.x1 - shift, why, ()),
            rows(a_low, b_low, a_bottom - b_bottom),
            rows(b_high, a_high, b_top - a_top),
        ]
    return [[(a, b, across, why, ())], above, below, enclosed]


def _facing_at(
    f: native_rows.Facing, a: str, b: str, across: int, grid: int, why: str
) -> list[Difference]:
    """Where ``f``'s two shapes face each other, nearer than their space
    across y, and the later frame stands no further right of the earlier
    than they ask (``across``, as `_sides_apart` holds it): a pinned gap's
    width that the rules set. Each strict bound is the least on the grid
    above what it exceeds."""
    (a_low, a_bottom), (a_high, a_top) = f.left_edges
    (b_low, b_bottom), (b_high, b_top) = f.right_edges
    space = f.space

    def above(d: int) -> int:
        return (d // grid + 1) * grid

    return [
        (b, a, -across, why, ()),
        # The later's bottom below the earlier's top plus the space, and the
        # earlier's bottom below the later's top plus the space.
        ("$row." + b_low, "$row." + a_high, above(b_bottom - a_top - space), why, ()),
        ("$row." + a_low, "$row." + b_high, above(a_bottom - b_top - space), why, ()),
    ]


def _frames_span(
    constraints: Constraints, placed: NativeRows, names: Sequence[str]
) -> tuple[list[tuple[str, Mapping[str, int]]], list[str], list[str]]:
    """The objective's span of frames side by side, their height, from the
    lowest of their rows' envelopes' bottoms to the highest of their tops,
    and their width, to the last frame's offset across; the ties of their
    gaps, between the frames from left to right and then each frame's
    rows' from the bottom up, each a variable of its own ($gap.<row>, the
    gap below the row); and the variables that it adds."""
    rows = placed.rows
    own: dict[str, list[int]] = {}
    for i, r in enumerate(rows):
        own.setdefault(r.frame, []).append(i)
    ties = ["$frame." + f.name for f in placed.frames[1:]]
    extra = ["$ceiling", "$floor"]
    for f in placed.frames:
        top, bottom = own[f.name][0], own[f.name][-1]
        constraints.add(
            names[top],
            "$ceiling",
            rows[top].envelope.y1 - rows[top].offset,
            "the frames' span",
        )
        constraints.add(
            "$floor",
            names[bottom],
            rows[bottom].offset - rows[bottom].envelope.y0,
            "the frames' span",
        )
        for u, v in reversed(list(pairwise(own[f.name]))):
            gap = "$gap." + rows[u].declaration.name
            constraints.summed(
                ((gap, 1), (names[u], -1), (names[v], 1)),
                0,
                f"the gap below {rows[u].declaration.name}",
            )
            ties.append(gap)
            extra.append(gap)
    levels: list[tuple[str, Mapping[str, int]]] = [
        ("the rows' span", {"$ceiling": 1, "$floor": -1}),
        ("the frames' width", {"$frame." + placed.frames[-1].name: 1}),
    ]
    return levels, ties, extra


def _frame_gaps_at(
    placed: NativeRows, at: Mapping[str, int]
) -> tuple[tuple[int, ...], tuple[int, ...]] | None:
    """The gaps between each frame's rows (``NativeRows.adjacent``) and
    between the frames, left to right, where ``at`` puts the rows' and the
    frames' offsets; None where it puts every one where it stands."""
    rows = placed.rows

    def y(r: NativeRow) -> int:
        return at.get("$row." + r.declaration.name, r.offset) - r.offset

    def x(f: NativeFrame) -> int:
        return at.get("$frame." + f.name, f.offset) - f.offset

    if not any(y(r) for r in rows) and not any(x(f) for f in placed.frames):
        return None
    gaps = tuple(
        rows[u].envelope.y0 - rows[v].envelope.y1 + y(rows[u]) - y(rows[v])
        for u, v in placed.adjacent
    )
    apart = tuple(
        b.envelope.x0 - a.envelope.x1 + x(b) - x(a) for a, b in pairwise(placed.frames)
    )
    return gaps, apart


def _anchors(
    snapshot: Snapshot,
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
    positions = snapshot.pin_positions
    edges = snapshot.schematic.edges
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


def _held(
    snapshot: Snapshot,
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
    found, covered = _holding(snapshot, graph, terminals, sources, continued)
    for end, (source, layer, half) in covered.items():
        pads = [f for f in footprints if f.owner == end and f.layer == layer]
        if pads and all(
            max(-f.x0.offset, f.x1.offset, -f.y0.offset, f.y1.offset) <= half
            for f in pads
        ):
            found.setdefault(end, (source, layer))
    return found


def _holding(
    snapshot: Snapshot,
    graph: Graph,
    terminals: Mapping[str, Shape],
    sources: Mapping[str, str],
    continued: Mapping[str, str],
) -> tuple[dict[str, tuple[str, str]], dict[str, tuple[str, str, int]]]:
    """What `_held` reads: the vias at a pin of a rail or of a resistor
    row's terminal, whatever their pads, with the rail's or terminal's
    source and layer; and the vias that a wire continuing a rail ends at,
    with the rail's source, its layer and the half width within which the
    wire covers a pad centred on its end."""
    native = snapshot.native_rows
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


@dataclass(frozen=True)
class _Track:
    """The track that a landing (``Via.on``) stands on: its straight run, or
    None for a track of one via, which no run joins; and its two ends, the
    left one first."""

    run: tuple[Segment, ...] | None
    ends: tuple[str, str]


def _tracks(
    landings: Mapping[str, Via],
    runs: Sequence[tuple[Segment, ...]],
    alias: Mapping[str, str],
) -> dict[str, _Track]:
    """The track that each landing stands on: the horizontal run on its
    bottom layer through both of its ends, which are ordered along the run,
    as the graph may name them either way round (a transformed collector's
    first via is its rightmost under mirror_x)."""
    found: dict[str, _Track] = {}
    for name, landing in landings.items():
        assert landing.on is not None
        first, last = landing.on
        if first == last:
            found[name] = _Track(None, (first, last))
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
        found[name] = _Track(run, (first, last))
    return found


def _unstacked(
    tech: Tech,
    landings: Mapping[str, Via],
    tracks: Mapping[str, _Track],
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
                        f"{name}: {tech.name}'s rules keep {cut} {_um(space)} um "
                        f"from {layer}, so this landing's {cut} can't stand on "
                        f"{owner}'s {layer}, as it may anywhere along its track: "
                        "a landing stands where its column does, in whichever "
                        "gap between contacts, which the routing doesn't say "
                        "and the lowering doesn't choose. Land the column on a "
                        "contact's via instead"
                    )


def _continuing(
    snapshot: Snapshot,
    graph: Graph,
    nodes: Mapping[str, Node],
    terminals: Mapping[str, Shape],
) -> tuple[Graph, dict[str, str]]:
    """``graph`` with each segment that continues a tap row's rail
    (``Segment.continues``) as wide as the rail is tall, and those segments,
    each with the rail's source. Its sides are the rail's, so that whatever
    else touches the rail joins it through the rail's metal, with no gap
    between them that the metal doesn't fill. Nothing but the mark makes a
    segment continue a rail, and nothing but a rail, along it, left or
    right, may be continued, on its own layer: from a pin of the rail, or
    on from the end of a segment that continues it, the same way, beyond a
    via or a junction there (a landing on the rail's continuation)."""
    tech = snapshot.tech
    native = snapshot.native_rows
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
        if _wide(tech, replace(s, width=across)) != across:
            raise LayoutError(
                f"{s.name}: continues {source}, which is {across / 1000:g} um "
                "across it, an odd number of grid steps, which a wire centred on "
                "its points can't be"
            )
        segments.append(replace(s, width=across))
    return replace(graph, segments=tuple(segments)), found


def _wide(tech: Tech, segment: Segment) -> int:
    """A segment's width: its own, or its layer's least, rounded up to an
    even number of grid steps, so that it is centred on its points."""
    wide = segment.width or tech.width(segment.layer)
    return -(-wide // (2 * tech.grid)) * 2 * tech.grid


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
    snapshot: Snapshot,
    constraints: Constraints,
    caps: Mapping[str, Sequence[Shape]],
    boundaries: Iterable[Boundary],
    rows: NativeRows | None = None,
    rows_at: Mapping[str, int] | None = None,
    options: Mapping[str, Sequence[Sequence[Shape]]] | None = None,
    option: Callable[[str, int, Difference], None] | None = None,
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
    tech = snapshot.tech
    # None where nothing is drawn yet: only the routing bounds the edges.
    drawn = snapshot.extent
    abutting = snapshot.abutting & set(placed.values())
    shapes = snapshot.shapes if drawn is not None and abutting else []
    margins = abutment.margins(tech, shapes)
    for side in sorted(set(placed.values())):
        edge = "$" + side
        outward = side in ("top", "right")
        axis = "y" if side in ("top", "bottom") else "x"
        sign = 1 if outward else -1
        keep = side in snapshot.abutting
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
                snapshot, constraints, rows, rows_at, side, keep, shapes, margins
            )
        elif drawn is not None:
            reason = f"shapes drawn before within the cell's {side} edge"
            native = abutment.reach(drawn, side)
            if keep:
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
                base = "$row." + row.declaration.name
                native -= rows_at[base]
            if outward:
                constraints.add(base, edge, native, reason)
            else:
                constraints.add(edge, base, -native, reason)


def _frames_edge(
    snapshot: Snapshot,
    constraints: Constraints,
    rows: NativeRows,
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
    others = [s for s in snapshot.shapes if (s.layer, s.rect) not in native]
    for f in rows.frames:
        base = {
            "top": "$row." + f.rows[0],
            "bottom": "$row." + f.rows[-1],
        }.get(side, "$frame." + f.name)
        reach = abutment.reach(f.extent, side)
        if keep:
            own = {(s.layer, s.rect) for s in f.shapes}
            reach = sign * max(
                sign * abutment.reach(shape.rect, side) + margin
                for shape, margin in zip(shapes, margins)
                if (shape.layer, shape.rect) in own
            )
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
    spaces: Mapping[str, Mapping[str, int]],
    order: Sequence[str],
    first: Footprint,
    second: Footprint,
) -> tuple[int, str]:
    """The space of its own (``spaces``, by object and layer) that an
    object among ``first`` and ``second`` keeps from the other, a shape, on
    the shape's layer, where an order of ``order``'s layers keeps them apart
    there; and what keeps it, for a reason: 0 where neither does."""
    for shape, other in ((first, second), (second, first)):
        if not shape.layer or other.layer or (order and shape.layer not in order):
            continue
        own = spaces.get(other.owner, {}).get(shape.layer)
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


def _one_conductor(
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
    meet at a point of the graph (their joins); and of one net, what
    touches a native terminal and a wire that continues it, which it joins
    through the terminal, and a via's pad that a rail holds within it and
    what else of its net touches the rail on that layer. ``sources`` are
    the graph's pins' sources, ``held`` the vias whose pads a rail holds
    (`_held`)."""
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


def _joined_gaps(
    tech: Tech,
    footprints: Sequence[Footprint],
    base_shapes: Sequence[Shape],
    one: Callable[[Footprint, Footprint], bool],
    at: Callable[[Footprint], Shape],
) -> list[Footprint]:
    """The fills between two of ``footprints`` of one net on one conductor
    that the proof takes as one conductor (``one``), and so doesn't hold
    apart, where they face each other along x or y across a gap under the
    layer's space, or the wide metal's: the gap, within their common extent
    across it, unless the net's metal, routed (the fills between pads side
    by side on one run among it, which `_lower` draws first, whatever else
    covers their gap) or drawn before the routing (``base_shapes``),
    covers it already, or that extent is under the layer's least width,
    where a fill would trade the notch for a width violation. Two pads
    either side of the axis on one run leave such a gap where what joins
    them between is less tall than they are. The proof holds the layer's
    space between shapes of one net that it doesn't take as one, as
    between two nets', so no fill joins what the routing doesn't.

    The nearest pairs first, then by the fill's own rectangle, its lowest
    x0, then y0, x1 and y1, each fill covering what one after it would. A fill isn't paired with other
    shapes in turn, so it may leave a gap of its own; `Layout.finish`
    names what no fill closes under the layer's least space
    (`connectivity.notches`), and DRC what stays open under the wide
    metal's. A fill's edges are
    those of its two shapes, so that the proof follows them wherever the
    solve could put them, and it joins what they join; it names the
    objects whose shapes it joins (``Footprint.of``). ``at`` draws each
    footprint where the solve put it."""
    groups: dict[tuple[str, str], list[Footprint]] = {}
    for f in footprints:
        if tech.is_conductor(f.layer):
            groups.setdefault((f.layer, f.net), []).append(f)
    native: dict[tuple[str, str], list[Rect]] = {}
    for s in base_shapes:
        native.setdefault((s.layer, s.net), []).append(s.rect)
    fills: list[Footprint] = []
    for (layer, net), members in groups.items():
        rects = [at(f).rect for f in members]
        widest = max(
            (tech.wide_space(layer, min(r.width, r.height)) for r in rects),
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
                space = max(
                    tech.space(layer),
                    tech.wide_space(layer, min(r.width, r.height)),
                    tech.wide_space(layer, min(s.width, s.height)),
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
                    pairs.append(
                        (
                            gap_x if axis == "x" else gap_y,
                            (rect.x0, rect.y0, rect.x1, rect.y1),
                            fill,
                            rect,
                            axis,
                        )
                    )
        mine = native.get((layer, net), [])
        added: list[Rect] = []
        least = tech.width(layer)
        # The nearest first, and of those as near, by the fill's own
        # rectangle, never the order in which the code made the shapes.
        for _, _, fill, rect, axis in sorted(pairs, key=lambda p: (p[0], p[1])):
            if (rect.height if axis == "x" else rect.width) < least:
                # A fill as narrow would trade the notch for a width
                # violation: the gap stays open, for finish to name under
                # the least space, and for DRC between it and the wide
                # metal's.
                continue
            near = [m for m in (*rects, *added, *mine) if m.overlaps(rect)]
            if covered(rect, near):
                continue
            fills.append(replace(fill, owner=f"{fill.owner}:{len(fills)}"))
            added.append(rect)
    return fills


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
    shape covers it, each joining what the pad joins and what the metal
    does (`_held_pins`). The proof keeps no spacing between shapes of one
    net. ``at`` draws each of ``footprints`` at ``coordinates``."""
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
        name = f"$native_notch:{access.name}:{len(fills)}"
        if right - left < tech.width(layer):
            # A fill as narrow would trade the notch for a width violation.
            raise LayoutError(
                f"{name}: {access.name}'s pad and native {layer} ({s.net}) {r} "
                f"leave a notch under the spacing that is {right - left} nm "
                f"across, narrower than {layer}'s least width "
                f"{tech.width(layer)} nm: move the access's landing"
            )
        fill = Footprint(
            name,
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
    the fill through them to a wire that continues one (`_one_conductor`)."""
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
    net, where their facing gap is under the spacing: the facing gap, within
    their common transverse extent, unless a same-net shape covers it, one
    of these too, taken in the order of their own rectangles, the lowest x0,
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
    they face across a gap under the spacing, joining the pad and the pins
    ``held`` on the native metal."""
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
    if min(n1, p1) <= max(n0, p0):
        return None
    across = (
        e0 if p0 >= n0 else Expr("$zero", n0),
        e1 if p1 <= n1 else Expr("$zero", n1),
    )
    space = max(
        tech.space(pad.layer),
        tech.wide_space(pad.layer, min(native.width, native.height)),
        tech.wide_space(pad.layer, min(r.width, r.height)),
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


def _least_length(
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
        return union_area([wire, *start, *(r.moved(dx, dy) for r in end)])

    length = -(-alone // grid) * grid
    while length > grid and area(length - grid) >= need:
        length -= grid
    return min(alone, length)


def _reach(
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
                constraints.at_least_apart(gap, one, two, reason, (end, other))
                constraints.objective[gap] = constraints.objective.get(gap, 0) + 1
                pulls.append(gap)
    return pulls


def _facing(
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
    snapshot: Snapshot,
    constraints: Constraints,
    coordinates: Mapping[str, int],
    a: Footprint,
    b: Footprint,
    spaced: _Spaced | None = None,
    shapes: Callable[[Footprint], Shape] | None = None,
    plate: int = 0,
    edge: bool = False,
    clustered: _Clusters | None = None,
) -> list[tuple[Lack, str]]:
    """Nothing, if the proof keeps ``a`` and ``b`` apart, by the rules or,
    for two nets that a spacing keeps apart on their layer, by its
    distance, or, for two vias' cuts that the PDK's deck would read in one
    array with a space under the array's, by the gap that ``clustered``
    gives them (``_cluster_gaps``), or,
    where ``b`` is a MIM capacitor's bottom plate, by the
    ``plate`` space that it keeps from ``a`` on another net; or enclosure
    of its top plate where ``edge``, a projection with no spacing margin;
    else what it lacks, with its message. The proof is sought
    only on the sides on which the two are that far apart at the chosen
    ``coordinates`` (``_separated``), where ``shapes`` draws each, given
    for many pairs to draw each footprint once."""
    tech = snapshot.tech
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
            _proven(constraints, low, high, 0)
            for low, high in ((b.x0, a.x0), (a.x1, b.x1), (b.y0, a.y0), (a.y1, b.y1))
        )
    ):
        return []
    if edge:
        gap = 0
    elif a.layer == b.layer and tech.is_conductor(a.layer):
        gap = max(
            gap,
            tech.wide_space(a.layer, min(r.width, r.height)),
            tech.wide_space(b.layer, min(s.width, s.height)),
        )
    by = ""
    if edge:
        by = " from a MIM top plate (or proven enclosure of the whole plate)"
    if plate > gap:
        gap = plate
        by = f" of {_um(plate)} um from a MIM capacitor's bottom plate on another net"
    least = None if edge else _least(spaced or {}, a, b)
    if least is not None and least.distance > gap:
        gap, by = least.distance, f" of {_um(least.distance)} um, by {least.by}"
    array = 0 if edge or clustered is None else clustered.gap(a, b)
    if array > gap:
        gap, by = array, f" of {_um(array)} um, as cuts of an array"
    if _separated(constraints, a, b, gap, (r, s)):
        return []
    message = (
        f"{a.owner} ({a.layer}, {a.net}) and {b.owner} ({b.layer}, {b.net}) lack a proven separation{by}; "
        "add a spatial order between the relevant segments, junctions or placed objects, "
        "or change the explicit path. No detour was chosen."
    )
    # A fill's lack is its objects', whose shapes it joins: it stands within
    # what they span, so that orders that keep the other shape from them
    # give it room.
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
            message,
        )
        for first in a.of or (a.owner,)
        for second in b.of or (b.owner,)
    ]


def _check_spacings(
    snapshot: Snapshot,
    graph: Graph,
    nets: Mapping[str, str],
    pins: Mapping[str, Shape],
    drawn: Sequence[Shape],
) -> list[Spaced]:
    """The spacings as statements for ``finish`` to check (``Spaced``),
    once refused where one can't mean anything: without a unique name, as
    written wrongly (``spacing_problem``), naming a net that neither the
    graph nor the pins nor what is drawn before it has, whose two sets of
    nets have no shapes on one metal from m2 up, in the graph or drawn
    before it, which it would keep apart, or of a net from the shield that
    the layout states for it."""
    tech = snapshot.tech
    known = {*nets.values(), *(s.net for s in pins.values()), *(s.net for s in drawn)}
    names = [s.name for s in graph.spacings]
    upper = tech.metals[1:]
    on: dict[str, set[str]] = {}
    for s in graph.segments:
        on.setdefault(nets[s.start], set()).add(s.layer)
    for n in graph.nodes:
        if isinstance(n, Via):
            low, high = tech.metals.index(n.bottom), tech.metals.index(n.top)
            on.setdefault(nets[n.name], set()).update(tech.metals[low : high + 1])
    for shape in drawn:
        on.setdefault(shape.net, set()).add(shape.layer)
    statements: list[Spaced] = []
    for spacing in graph.spacings:
        if (
            not spacing.name
            or spacing.name.startswith("$")
            or names.count(spacing.name) > 1
        ):
            raise LayoutError(
                f"spacing {spacing.name!r}: spacings need unique, nonempty names "
                "without a $ prefix"
            )
        wrong = spacing_problem(spacing.a, spacing.b, spacing.times)
        if wrong:
            raise LayoutError(f"spacing {spacing.name}: {wrong}")
        unknown = sorted({*spacing.a, *spacing.b} - known)
        if unknown:
            raise LayoutError(
                f"spacing {spacing.name}: {' and '.join(unknown)} "
                f"{'is' if len(unknown) == 1 else 'are'} no net of the graph, its "
                "pins or what is drawn before it"
            )
        shared = [
            layer
            for layer in upper
            if any(layer in on.get(n, ()) for n in spacing.a)
            and any(layer in on.get(n, ()) for n in spacing.b)
        ]
        if not shared:
            raise LayoutError(
                f"spacing {spacing.name}: {', '.join(spacing.a)} and "
                f"{', '.join(spacing.b)} have no shapes on one metal of "
                f"{', '.join(upper)}, so it keeps nothing apart"
            )
        statement = spaced(spacing.a, spacing.b, spacing.times)
        wrong = snapshot.routed_spacing_problem(statement)
        if wrong:
            raise LayoutError(f"spacing {spacing.name}: {wrong}")
        statements.append(statement)
    return statements


def _widths(
    snapshot: Snapshot,
    graph: Graph,
    nets: Mapping[str, str],
    pins: Mapping[str, Shape],
    drawn: Sequence[Shape],
) -> tuple[Graph, frozenset[str], dict[str, str]]:
    """``graph`` with each segment of a net that a width (``Graph.widths``)
    sizes, on a metal from m2 up, or on one that the width's layers name,
    that wide: the segments that widths size, and for each, its width as a
    reason says it (``1.5 um wide by width supplies``). Refused where a
    width can't mean anything: without a unique name, as written wrongly
    (``width_problem``), naming a layer that isn't a metal from m2 up,
    naming a net that neither the graph nor its pins nor what is drawn
    before it has, sizing a net that another width sizes too, an odd number
    of grid steps (a wire is centred on its points), narrower than a
    layer's least width where it sizes a segment there, against a segment's
    own ``width``, sizing no segment, or a net of another width already
    stated to the layout. A layer that it names on which a net has no
    segment here, finish checks in the whole cell."""
    if not graph.widths:
        return graph, frozenset(), {}
    tech = snapshot.tech
    known = {*nets.values(), *(s.net for s in pins.values()), *(s.net for s in drawn)}
    names = [w.name for w in graph.widths]
    by_net: dict[str, Width] = {}
    for w in graph.widths:
        what = w.name if w.name.startswith("width(") else f"width {w.name}"
        if not w.name or w.name.startswith("$") or names.count(w.name) > 1:
            raise LayoutError(
                f"width {w.name!r}: widths need unique, nonempty names without a $ "
                "prefix"
            )
        wrong = width_problem(w.nets, w.nm, w.layers)
        if wrong:
            raise LayoutError(f"{what}: {wrong}")
        unknown = sorted(set(w.nets) - known)
        if unknown:
            raise LayoutError(
                f"{what}: {' and '.join(unknown)} "
                f"{'is' if len(unknown) == 1 else 'are'} no net of the graph, its "
                "pins or what is drawn before it"
            )
        if w.nm % (2 * tech.grid):
            raise LayoutError(
                f"{what}: {_um(w.nm)} um is an odd number of {tech.name}'s "
                f"{tech.grid} nm grid steps, which a wire centred on its points "
                "can't be"
            )
        for net in w.nets:
            other = by_net.setdefault(net, w)
            if other is not w:
                raise LayoutError(
                    f"{what}: {net} is sized by {other.name} too: a net's wires are "
                    "one width"
                )
        # A layer that no width sizes (techniques.layers_problem), or a net
        # that the layout states otherwise; a picture's width is named as
        # its statement is written, which the message begins with.
        wrong = snapshot.routed_width_problem(widened(w.nets, w.nm, w.layers))
        if wrong:
            raise LayoutError(wrong if wrong.startswith(what) else f"{what}: {wrong}")
    upper = set(tech.metals[1:])
    segments: list[Segment] = []
    stated: set[str] = set()
    sized: dict[str, str] = {}
    used: set[str] = set()
    for s in graph.segments:
        w = by_net.get(nets[s.start])
        if w is None or s.layer not in upper:
            segments.append(s)
            continue
        if w.layers and s.layer not in w.layers:
            # A metal that the width leaves out: the least, or the
            # segment's own.
            segments.append(s)
            continue
        what = w.name if w.name.startswith("width(") else f"width {w.name}"
        if w.nm < tech.width(s.layer):
            raise LayoutError(
                f"{what}: {s.name} on {s.layer} would be {_um(w.nm)} um wide, under "
                f"{s.layer}'s least width, {_um(tech.width(s.layer))} um"
            )
        if s.width and s.width != w.nm:
            raise LayoutError(
                f"{what}: {s.name} is {_um(s.width)} um wide by its own width, not "
                f"{_um(w.nm)} um: a net's wires are one width"
            )
        segments.append(replace(s, width=w.nm))
        stated.add(s.name)
        sized[s.name] = f"{_um(w.nm)} um wide by {what}"
        used.add(w.name)
    for w in graph.widths:
        what = w.name if w.name.startswith("width(") else f"width {w.name}"
        if w.name not in used:
            raise LayoutError(
                f"{what}: {', '.join(w.nets)} {'has' if len(w.nets) == 1 else 'have'} "
                f"no segment on {', '.join(w.layers or tech.metals[1:])}, so it "
                "sizes nothing"
            )
    # A layer that the width names, on which a net has no segment here, may
    # be drawn by another lowering of the cell, before or after this one, or
    # hold only its vias' pads: finish checks that each net has metal there,
    # a wire or a via's pad, and a wire on one of them, in the whole cell
    # (techniques.narrow_wires).
    return replace(graph, segments=tuple(segments)), frozenset(stated), sized


def _named(widths: Sequence[Width], net: str) -> str:
    """The width that sizes ``net``, as a message names it."""
    w = next(w for w in widths if net in w.nets)
    return w.name if w.name.startswith("width(") else f"width {w.name}"


def _arrays(
    tech: Tech,
    via: Via,
    meeting: Sequence[Segment],
    stated: frozenset[str],
    continuing: frozenset[str],
    terminals: Mapping[str, Shape],
    rails: Collection[str],
    tracks: Mapping[str, _Track],
    left: Collection[str] = (),
    around: Mapping[str, Mapping[str, int]] | None = None,
) -> dict[str, Rect]:
    """The regions about ``via``'s point that its cuts fill with arrays
    (``primitives.via``), by cut: where segments of a stated width meet it.
    A cut between two layers is an array where every segment that meets
    the via on those layers has a stated width, the square of the narrowest
    of them, or with none there, of the narrowest of the via's others; a
    tap row's rail that it lands on, or the track that a landing stands on,
    bounds it across too, but a contact's window, whose metal is the rows',
    has no array, nor does a segment of its layer's least width there: a
    contact's via is one cut here, which ``_contact_cuts`` fills after the
    solve with as many as fit within the rows' metal and its segment. A
    wire that continues a rail is as wide as the rail is tall, which it
    states as a segment's width does. A via that no segment of a stated
    width meets is one cut at every layer here. ``left`` are
    the metals that the via's net's width leaves out (``layers=``): a cut
    to one of them is one cut, even where the via's pad is its only metal
    there, so that the pad on that layer is one cut's, as narrow as the net
    stays there. ``meeting`` are the segments that meet the via's point.
    For the first via above a matched device's metal (``around``,
    `_matched_vias`), whose pads enclose its cuts by the PDK's figure, a
    region is wider, by twice the figure's excess over the layers' own
    enclosure, along a wire and across a track, so that it holds as many
    cuts as another via's there and its pads reach past the wire by the
    excess; across a tap row's rail, whose metal holds the pads, at most as
    tall as the rail, which the rows draw as much taller on a matched net
    (`rows.native._rail_width`)."""
    if not stated:
        return {}
    widths = [s.width for s in meeting if s.name in stated]
    if not widths:
        return {}
    track = tracks.get(via.name)
    regions: dict[str, Rect] = {}
    bottom = via.bottom
    for cut in tech.stack(via.bottom, via.top):
        low, high = bottom, cut.above
        bottom = cut.above
        here = [s for s in meeting if s.layer in (low, high)]
        if any(s.name not in stated | continuing for s in here):
            continue
        if low in left or high in left:
            continue
        side = min([s.width for s in here] or widths)
        across = side
        at = terminals.get(via.at) if via.at is not None else None
        if at is not None and at.layer in (low, high):
            if via.at not in rails:
                continue
            # Along the rail, as wide as the wires; across it, as tall as
            # the rail, which holds the pads.
            across = min(across, at.rect.height)
        if via.on is not None and low == via.bottom and track is not None:
            if track.run is None or track.run[0].name not in stated:
                continue
            across = min(across, track.run[0].width)
        # The inset by which the figure holds the array, past the layers'
        # own (`primitives.array_inset`).
        joined = [layer for layer in (low, high) if layer in tech.conductors]
        excess = primitives.array_inset(
            tech, cut.name, joined, (around or {}).get(cut.name)
        ) - primitives.array_inset(tech, cut.name, joined)
        if excess > 0:
            side += 2 * excess
            across += 2 * excess
            if at is not None and at.layer in (low, high):
                # A rail's metal holds the pads across it.
                across = min(across, at.rect.height)
        regions[cut.name] = Rect(-side // 2, -across // 2, side // 2, across // 2)
    return regions


class _Dried(Exception):
    """A lowering solved and its cuts placed, not drawn (``_lower``'s
    ``dry``): ``first``, what it would draw; and ``made``, its constraints
    on the rows as given, for the room that a failure reports."""

    def __init__(self, first: _FirstPass, made: _Made) -> None:
        super().__init__("solved, not drawn")
        self.first = first
        self.made = made


@dataclass(frozen=True)
class _FirstPass:
    """A lowering solved with every via one cut, before it draws (`_lower`'s
    ``dry``, the single-cut pass of `_lower_cut_choices`): each node's point, by name; the shapes
    that it would draw, each with its owner; what was drawn before it; each
    node's net; and the native pins' shapes, by node."""

    points: Mapping[str, tuple[int, int]]
    drawn: tuple[tuple[str, Shape], ...]
    base: tuple[Shape, ...]
    nets: Mapping[str, str]
    terminals: Mapping[str, Shape]


@dataclass(eq=False)
class _Decided(Exception):
    """A lowering's decide pass (`_lower`): the option that the solve chose
    for each of its choices of vias' cuts, by name; each row's offset where
    it put the rows, and each frame's across, by its variable ($row.<name>,
    $frame.<name>); the gaps between the rows there, top to bottom, or None
    where it put every row where it stands; the orders that it took of
    those that a picture leaves open; the gaps between frames side by side
    there, left to right (``apart``); and what it found in the discovery
    problem, which the draw pass holds too: the vias that the arrays' rule
    holds apart, its selection (``clusters``), and the shapes that cross a
    matched band under equal coverage (``crossings``, `_kept_off`)."""

    chosen: Mapping[str, int]
    offsets: Mapping[str, int]
    gaps: tuple[int, ...] | None
    orders: tuple[SpatialOrder, ...]
    apart: tuple[int, ...]
    clusters: _Clusters
    crossings: frozenset[_Crossed]


def _gaps_at(
    placed: NativeRows,
    names: Sequence[str],
    rows_at: Mapping[str, int],
    at: Mapping[str, int],
) -> tuple[int, ...] | None:
    """The gaps between ``placed``'s rows, top to bottom, where ``at`` puts
    the rows whose offsets' variables ``names`` give, top to bottom, each
    that it doesn't name where it stands (``rows_at``); None where it puts
    every row where it stands."""
    moved = {n: at[n] - rows_at[n] for n in names if n in at}
    if not any(moved.values()):
        return None
    return tuple(
        upper.envelope.y0 - lower.envelope.y1 + moved.get(u, 0) - moved.get(v, 0)
        for upper, lower, u, v in zip(placed.rows, placed.rows[1:], names, names[1:])
    )


def _placed_again(
    snapshot: Snapshot,
    decided: _Decided,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect],
) -> tuple[Snapshot, dict[str, Shape], dict[str, Rect]]:
    """``snapshot`` with its rows placed again at the gaps that ``decided``
    gives (``Snapshot.widened``), and where frames stand side by side the
    frames at the gaps between them, every row's order and x kept, each
    moved across as a whole, and ``pins`` and ``objects`` with them; a
    LayoutError where a row or a frame stands elsewhere than the solve put
    it (`_strays`)."""
    placed = snapshot.native_rows
    assert placed is not None and decided.gaps is not None
    snapshot = snapshot.widened(decided.gaps, decided.apart)
    again = snapshot.native_rows
    assert again is not None
    stray = _strays(again, decided.offsets)
    if stray:
        raise LayoutError(
            f"{snapshot.schematic.name}: rows {', '.join(stray)} placed again at the "
            "gaps that the solve chose stand elsewhere than it put them, which "
            "placing them again moves as a whole"
        )
    moved_pins, moved_objects = _moved(placed, again, pins, objects)
    return snapshot, moved_pins, moved_objects


def _strays(again: NativeRows, offsets: Mapping[str, int]) -> list[str]:
    """The rows and the frames of ``again``, the rows placed again, that
    stand elsewhere than ``offsets``, the solve's, put them, by their
    variables' names ($row.<name>, $frame.<name>)."""
    return [
        r.declaration.name
        for r in again.rows
        if r.offset != offsets.get("$row." + r.declaration.name, r.offset)
    ] + [
        "frame " + f.name
        for f in again.frames
        if f.offset != offsets.get("$frame." + f.name, f.offset)
    ]


def _lower_decided(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    choices: Sequence[_CutChoice],
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
) -> DrawnGraph:
    """``_lower`` in two passes where it has choices of vias' cuts, gaps
    that the layout lets widen, or orders that a picture leaves open
    (``relations``): the first, with each choice's every way
    (`_every_way`), decides them and what the discovery finds (`_Decided`);
    the second draws on the rows placed again there, each choice, order and
    finding as decided, as the same rows pinned and the same choices and
    orders stated draw. Else the first draws."""
    every = [_every_way(c) for c in choices]
    try:
        return _deciding(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            every=every,
            alike=alike,
            relations=relations,
        )
    except _Decided as decided:
        found = decided
    if found.gaps is not None:
        snapshot, pins, objects = _placed_again(snapshot, found, pins, objects or {})
    drawn = _lower(
        snapshot,
        replace(graph, orders=(*graph.orders, *found.orders)),
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        clustered=found.clusters,
        crossings=found.crossings,
        choices=[replace(c, options=(c.options[found.chosen[c.name]],)) for c in every],
        alike=alike,
        drawing=True,
    )
    return replace(
        drawn,
        orders=found.orders,
        routed=replace(
            drawn.routed, orders_chosen=tuple(_ordered(o) for o in found.orders)
        ),
    )


def _deciding(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    every: Sequence[_CutChoice],
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
    build_only: bool = False,
) -> DrawnGraph:
    """The decide pass of `_lower_decided`, whose discovery problem the
    room's crossings are found in too (`_discovery_crossings`): ``_lower``
    with each choice's every way (``every``, `_every_way`), each via's pads
    bounded by all its rooms, and every gap free; with ``build_only``, it
    raises _Built once its constraints are made."""
    return _lower(
        snapshot,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        build_only=build_only,
        choices=every,
        free_gaps=True,
        alike=alike,
        relations=relations,
    )


@dataclass(frozen=True)
class _Choices:
    """What the single-cut pass gives a lowering's solve (`_choices_of`):
    its constraints on the rows as given, for the room that a failure
    reports, which `lower` builds again with the crossings that the failed
    lowering's discovery found (`_single_room`); the graph's nodes by name;
    the vias whose cut a connection has alone, with those cuts, but at the
    vias that statements of single cuts name (``stated``); and the choices
    of those vias' cuts."""

    single: _Made
    nodes: Mapping[str, Node]
    targets: Mapping[str, frozenset[str]]
    stated: frozenset[str]
    choices: list[_CutChoice]


def _choices_of(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
) -> _Choices:
    """The single-cut pass of `_lower_cut_choices`, every via one cut and
    every gap free, which decides nothing: the vias whose cut a connection
    has alone by the rooms (`_room_targets`), each group of them, images or
    a crossing's (`_mirror_groups`, `_coupled_groups`), a choice of its cuts
    (`_cut_choices`), and each that the block states one cut at
    (`_stated_vias`) one of one cut (`_one_cut`), each with its group
    without statements. With ``relations``, it states the orders of a
    picture's that it needn't choose (`_open_orders`), and its drawing may
    lack a separation, which the solve's orders complete; without, a lack is
    the graph's (`Unproven`)."""
    try:
        _single_cut(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
            relations=relations,
        )
    except _Dried as dried:
        first, single = dried.first, dried.made
    else:  # pragma: no cover - _lower raises _Dried when dry
        raise AssertionError("a dry lowering drew")
    nodes = {n.name: n for n in graph.nodes}
    targets = _room_targets(snapshot.tech, graph, nodes, pins, first, snapshot)
    stated = _stated_vias(snapshot, graph, first, nodes, targets)
    free = _coupled_groups(graph, nodes, _mirror_groups(graph, targets))
    ones = [_one_cut(v, targets[v]) for v in sorted(stated) if v in targets]
    targets = {v: cuts for v, cuts in targets.items() if v not in stated}
    groups = _coupled_groups(graph, nodes, _mirror_groups(graph, targets))
    choices = [*_cut_choices(snapshot, graph, nodes, targets, groups, pins), *ones]
    choices = [replace(c, free=free[c.members[0][0]]) for c in choices]
    return _Choices(
        single,
        nodes,
        {v: frozenset(cuts) for v, cuts in targets.items()},
        frozenset(stated),
        choices,
    )


def _single_cut(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
    build_only: bool = False,
    crossings: Collection[_Crossed] | None = None,
) -> DrawnGraph:
    """The single-cut pass of `_choices_of`, ``_lower`` with every via one
    cut and every gap free (``dry``), which raises _Dried once it has
    solved; with ``build_only``, _Built once its constraints are made, the
    room at one cut that a failed lowering reports, with ``crossings``
    (`_single_room`)."""
    return _lower(
        snapshot,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        build_only=build_only,
        dry=True,
        crossings=crossings,
        free_gaps=True,
        alike=alike,
        relations=relations,
    )


def _single_room(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
    crossings: Collection[_Crossed] | None,
) -> _Made | None:
    """The single-cut pass's constraints, which the room that a failed
    lowering reports reads (`_lower_cut_choices`), built again with
    ``crossings``, the shapes that cross a matched band under equal
    coverage as the failed lowering's discovery found them: the room at
    one cut, as designed, but for the crossings, which the discovery
    problem gives (decisions/authored_routing.md, "The lowering's input,
    the IR and the statements, ..."), the decide pass's where it or the
    draw pass failed. None where they couldn't be made."""
    try:
        _single_cut(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
            relations=relations,
            build_only=True,
            crossings=crossings,
        )
    except _Built as built:
        return built.made
    except WorkLimit:
        raise
    except LayoutError:
        return None
    else:  # pragma: no cover - _lower raises _Built when build_only
        raise AssertionError("a single-cut pass that builds only drew")


def _lower_cut_choices(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
) -> DrawnGraph:
    """``_lower``, with the vias' cuts and the rows' gaps decided in one
    solve with the coordinates (decisions/authored_routing.md, "The
    lowering makes room for a second cut at every via ..."). A first
    solve, with every via one cut, decides nothing but which vias the
    choices are about (`_choices_of`). The second solve chooses each
    group's cuts, and the relation of each order that a picture leaves open
    between two (``relations``), the fewest connections by one cut first,
    then the rows' span, then the rest, and the lowering draws on the rows
    placed again there with every choice as decided (`_lower_decided`).
    Every connection that its drawing leaves by one cut is one of those
    vias' or stated, which `_check_single_cuts` holds. Where the second solve can't hold, its error carries the first
    solve's constraints on the rows as given, for the room that it
    reports."""
    found = _choices_of(
        snapshot,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        alike=alike,
        relations=relations,
    )
    try:
        drawn = _lower_decided(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            choices=found.choices,
            alike=alike,
            relations=relations,
        )
    except ConstraintError as error:
        # The room that the failure reports is the single-cut pass's
        # constraints' on the rows as given, at which one cut at every via
        # holds, and so the solve, whose choices hold one cut among their
        # options until they bind the pads; with the crossings that the
        # error carries, the decide pass's (`lower`, `_single_room`).
        if error.made is not None:
            error.made = found.single
        raise
    _check_single_cuts(snapshot, drawn, found.nodes, found.targets, found.stated)
    return _drew(snapshot, drawn, found.stated, _named_two_cuts(snapshot, graph))


def _one_cut(via: str, cuts: Collection[str]) -> _CutChoice:
    """A via whose one cut's room the block states (`single_cuts`'s
    ``at``), at whose ``cuts`` a connection has its cut alone: a choice of
    one option, one cut, which the decide pass takes every way of
    (`_every_way`), as it does a choice open or stated two cuts."""
    return _CutChoice(
        via, ((via, frozenset(cuts)),), (tuple((cut, None) for cut in sorted(cuts)),)
    )


def _named_two_cuts(snapshot: Snapshot, graph: Graph) -> frozenset[str]:
    """The vias of ``graph`` that the block's statements of two cuts
    (`Layout.two_cuts`) name, which `_drew` notes as found."""
    names = {n.name for n in graph.nodes}
    return frozenset(v for v in snapshot.two_cut_vias() if v in names)


def _cut_choices(
    snapshot: Snapshot,
    graph: Graph,
    nodes: Mapping[str, Node],
    targets: Mapping[str, Collection[str]],
    groups: Mapping[str, str],
    pins: Mapping[str, Shape],
) -> list[_CutChoice]:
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
    heuristic = snapshot.cut_mode() == "heuristic"
    choices: list[_CutChoice] = []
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
            line = _line_axis(snapshot.tech, graph, nodes, pins, vias, cuts)
            ways = (line or wire or "x", None) if heuristic else ("x", "y", None)
        choices.append(
            _CutChoice(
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
    stated = {v: two for v, two in snapshot.two_cut_vias().items() if v in nodes}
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
    for via in sorted(kinds.keys() & snapshot.two_cut_vias().keys()):
        statement = snapshot.two_cut_vias()[via][1]
        raise LayoutError(
            f"{name}: {statement}: {via} is {kinds[via]} of the routing, not a via"
        )
    return stated


def _check_single_cuts(
    snapshot: Snapshot,
    drawn: DrawnGraph,
    nodes: Mapping[str, Node],
    targets: Mapping[str, frozenset[str]],
    stated: Collection[str],
) -> None:
    """A LayoutError, the lowering's own fault, where the connections by
    one cut that ``drawn`` makes aren't those that its solve counted, but
    at the vias that a statement of single cuts names (``stated``) or on
    its nets (decisions/authored_routing.md, "The lowering's objective is
    lexicographic: ..."): one of a via's that is none of ``targets``, whose
    cuts the solve chose, and so went unchosen; one at a via whose room the
    solve chose two cuts for; or none at a cut of a via's of ``targets``
    whose room it chose one cut for, which it counted."""
    found = _targets(
        snapshot.tech,
        drawn.routed.snapshot.shapes,
        drawn.shapes,
        nodes,
        snapshot.single_nets(),
    )
    chosen = dict(drawn.routed.cuts_chosen)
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
        raise LayoutError(
            f"{snapshot.schematic.name}: the connections by one cut that the "
            f"lowering drew aren't those that its solve counted, a fault of the "
            f"lowering: {'; '.join(wrong)}"
        )


def _place(
    first: _FirstPass, nodes: Mapping[str, Node], via: str
) -> tuple[int, int, str, str]:
    """Where the first solve placed ``via``, lowest first, then leftmost,
    with its layers, an order of vias that their names don't change."""
    node = nodes[via]
    assert isinstance(node, Via)
    x, y = first.points[via]
    return y, x, node.bottom, node.top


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
    check reads one (`cut_room.connections`)."""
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
        for _, members in cut_room.connections([s.rect for s in drawn], lows, highs):
            if len(members) != 1:
                continue
            shape = drawn[members[0]]
            via = owners.get((shape.layer, shape.rect))
            if via is None or shape.net in single:
                continue
            found.setdefault(via, set()).add(cut.name)
    return found


def _room_targets(
    tech: Tech,
    graph: Graph,
    nodes: Mapping[str, Node],
    pins: Mapping[str, Shape],
    first: _FirstPass,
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
    native, single = snapshot.native_rows, snapshot.single_nets()
    owners = native.owners if native is not None else {}
    anchors = native.anchors if native is not None else {}
    by_row: dict[tuple[str, str], list[Shape]] = {}
    for shape in snapshot.shapes:
        by_row.setdefault((shape.layer, owners.get(shape, "")), []).append(shape)
    pieces = {
        key: cut_room.pieces([s.rect for s in shapes], [s.net for s in shapes])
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


def _stated_vias(
    snapshot: Snapshot,
    graph: Graph,
    first: _FirstPass,
    nodes: Mapping[str, Node],
    targets: Collection[str],
) -> frozenset[str]:
    """The vias of ``graph`` that the block states keep one cut
    (`Layout.single_cuts`'s ``at``), which the lowering makes no room at,
    and which `_drew` notes as found for `Layout.finish`, which refuses a
    name that no lowering that drew found. A LayoutError for a name of
    ``graph``'s that isn't a
    via, a via that isn't on the statement's nets, as the first solve
    drew it, and one of ``targets``, which make a connection by one cut,
    whose mirror image among them, as the lowering takes them alike
    (`_mirror_groups`), the block doesn't name too."""
    single = snapshot.single_vias()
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
        groups = _mirror_groups(graph, targets)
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


def _drew(
    snapshot: Snapshot,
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
    cuts = {c.name for c in snapshot.tech.rules.cuts}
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


def _mirror_groups(graph: Graph, targets: Collection[str]) -> dict[str, str]:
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


def _coupled_groups(
    graph: Graph, nodes: Mapping[str, Node], groups: Mapping[str, str]
) -> dict[str, str]:
    """Mirror groups with a crossing's cut choices held together too: a
    room taken at one end's lifts alone could change their overlap with
    the crossing's pads differently on the two nets, even though each lift
    still mirrors its image. And the vias of an access's envelope, its
    landing and those on its collector's track, which its bounds by the
    native metal in its lane take together (`_lower`'s ``bounds``), each
    way of one choice of theirs bounding them as drawn."""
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


def _way(option: Sequence[tuple[str, str | None]]) -> str | None:
    """An option of a choice of cuts as the kind's way that it takes: one
    cut (None), or two along "x" or "y", alike at each cut."""
    return option[0][1]


def _every_way(choice: _CutChoice) -> _CutChoice:
    """``choice`` as the decide pass takes it: its options every way of its
    cuts, two along x, two along y and one, and those that its own don't
    hold, which a statement or the kind's mode leaves out, left out of the
    solve; so that what the lowering reads before the solve, the pads'
    footprints and sides, the runs' least lengths and the proofs of the
    orders, is the same whether a statement gives the choice's value or
    not, read by the groups that the vias form without statements where
    `single_cuts` splits one (`_free_groups`; decisions/authored_routing.md,
    "The lowering's input, the IR and the statements, ...")."""
    cuts = [cut for cut, _ in choice.options[0]]
    ways = {_way(o) for o in choice.options}
    return replace(
        choice,
        options=tuple(tuple((cut, way) for cut in cuts) for way in ("x", "y", None)),
        left_out=frozenset(w for w in ("x", "y", None) if w not in ways),
    )


def _axes_of(
    option: Sequence[tuple[str, str | None]], cuts: Collection[str]
) -> dict[str, str]:
    """The axes of ``option``'s two cuts at those of ``cuts``, by cut: the
    cuts that it keeps at one stand out."""
    return {cut: axis for cut, axis in option if cut in cuts and axis is not None}


def _choice_footprints(
    via: str,
    net: str,
    options: Sequence[Sequence[Shape]],
    joint: str,
    grid: int,
) -> tuple[list[Footprint], list[str], list[list[Difference]]]:
    """The footprints of a via whose cuts the solve chooses, from its
    pads by option (``options``, each `primitives.via`'s shapes about its
    point): on each layer whose shapes the options draw alike, those
    shapes; on each other, the box of the option's shapes there, cuts'
    or pad's, each of whose edges where the options differ is a variable
    of the solve of its own (``$pad.<via>.<layer>.<edge>``), the edge
    rounded out to the grid, about the via's point by the option's offset.
    With those variables, and each option's differences, which hold its
    edges where its shapes stand (`_choose_cuts` states them)."""
    fps: list[Footprint] = []
    variables: list[str] = []
    rows: list[list[Difference]] = [[] for _ in options]
    joins = frozenset((joint,))
    for layer in dict.fromkeys(s.layer for s in options[0]):
        rects = [[s.rect for s in option if s.layer == layer] for option in options]
        if all(r == rects[0] for r in rects):
            fps.extend(_at(via, via, s, joins) for s in options[0] if s.layer == layer)
            continue
        boxes = [Rect.bounding(r) for r in rects]
        exprs: list[Expr] = []
        for edge in ("x0", "y0", "x1", "y1"):
            point = f"{via}.{edge[0]}"
            # Out to the grid: a low edge down, a high edge up.
            offsets = [
                (
                    getattr(b, edge) // grid
                    if edge.endswith("0")
                    else -(-getattr(b, edge) // grid)
                )
                * grid
                for b in boxes
            ]
            if all(o == offsets[0] for o in offsets):
                exprs.append(Expr(point, offsets[0]))
                continue
            variable = f"$pad.{via}.{layer}.{edge}"
            variables.append(variable)
            exprs.append(Expr(variable, 0))
            why = f"{via}: its {layer} by its cuts"
            for k, o in enumerate(offsets):
                rows[k] += [
                    (point, variable, o, why, (via,)),
                    (variable, point, -o, why, (via,)),
                ]
        x0, y0, x1, y1 = exprs
        fps.append(Footprint(via, layer, net, x0, y0, x1, y1, joins))
    return fps, variables, rows


def _edge_bounds(rows: Sequence[Sequence[Difference]]) -> list[Difference]:
    """The differences that hold wherever any option of ``rows`` (each
    option's differences) holds, which the clearance proofs before the solve
    and the room read: of each pair that every option bounds, the least of
    their distances, and none of a pair that some option leaves free."""
    least: dict[tuple[str, str], Difference] = {}
    for option in rows:
        for d in option:
            if d[:2] not in least or d[2] < least[d[:2]][2]:
                least[d[:2]] = d
    shared = [{d[:2] for d in option} for option in rows]
    return [d for pair, d in least.items() if all(pair in s for s in shared)]


def _free_rows(
    placed: NativeRows | None, free_gaps: bool
) -> tuple[list[str], list[str]]:
    """The native rows' offsets' variables, top to bottom, and where frames
    stand side by side the frames' across, and of them those that the solve
    decides with ``free_gaps``: every row's but the bottom one's, which
    stays where it is, as the room frees them (`_lowest_room`), or with
    frames, as placing them again keeps them (`_frames_free`); every gap
    free, the pinned held after the discovery (`_rows_in_solve`)."""
    if placed is None or len(placed.rows) < 2:
        return [], []
    if placed.frames:
        return _frames_free(placed, free_gaps)
    names = ["$row." + r.declaration.name for r in placed.rows]
    return names, names[:-1] if free_gaps else []


def _frames_free(placed: NativeRows, free: bool) -> tuple[list[str], list[str]]:
    """`_free_rows` of frames side by side: the rows' offsets' variables, top
    to bottom, then the frames' across, left to right, and of them, where
    ``free``, each but the first frame's bottom row's and the first frame's,
    which stay where they are, as placing the frames again keeps them."""
    names = ["$row." + r.declaration.name for r in placed.rows]
    across = ["$frame." + f.name for f in placed.frames]
    if not free:
        return [*names, *across], []
    first = placed.frames[0].name
    bottom = max(i for i, r in enumerate(placed.rows) if r.frame == first)
    return [*names, *across], [
        *(n for i, n in enumerate(names) if i != bottom),
        *across[1:],
    ]


def _discovered(
    constraints: Constraints,
    placed: NativeRows | None,
    names: Sequence[str],
    alike: Sequence[Sequence[int]],
) -> None:
    """The relations of the native rows whose offsets the solve decides, in
    the discovery problem (decisions/authored_routing.md, "The lowering's
    input, the IR and the statements, ..."), which the keep-off reads
    (`_kept_off`), as the orders' candidates and the arrays' selection do:
    a stack's gaps, or each frame's, at least the least that placement
    gives them with no statement (`_gap_rows`), and frames side by side
    related as `_frame_rows` relates them; none where the solve decides no
    row's offset (``placed`` None)."""
    if placed is None:
        return
    rows = names[: len(placed.rows)]
    if placed.frames:
        _frame_rows(constraints, placed, rows, alike)
    else:
        _gap_rows(constraints, placed, rows, alike)


def _rows_in_solve(
    constraints: Constraints,
    tech: Tech,
    placed: NativeRows | None,
    names: Sequence[str],
    alike: Sequence[Sequence[int]],
    big: int,
    dry: bool,
) -> tuple[
    list[tuple[str, Mapping[str, int]]], list[str], list[str], Callable[[], None]
]:
    """The objective's span of the native rows whose offsets the solve
    decides, a stack's or frames' side by side (`_frames_span`), whose
    relations in the discovery problem are `_discovered`'s, its ties and
    the variables of its own; and what joins the solve after the discovery,
    which the lowering calls once it has found the orders that a picture
    leaves open: the bounds that statements give, but in the single-cut
    pass (``dry``), which frees every gap (`_stated_gaps`), the steps of
    the rows' latch-up limits (`_stepped_limits`), and the rules between
    frames' shapes (`_frames_later`); none where the solve decides no row's
    offset (``placed`` None)."""
    if placed is None:
        return [], [], [], lambda: None
    rows = names[: len(placed.rows)]
    if placed.frames:
        spans, ties, own = _frames_span(constraints, placed, rows)
        later = partial(_frames_later, constraints, tech, placed, rows, big, dry)
        return spans, ties, own, later
    later = partial(_stack_later, constraints, placed, rows, big, dry)
    return [("the rows' span", {names[0]: 1})], list(names[-2:0:-1]), [], later


def _stack_later(
    constraints: Constraints,
    placed: NativeRows,
    names: Sequence[str],
    big: int,
    dry: bool,
) -> None:
    """What joins the solve of a stack's rows, ``names`` their offsets'
    variables, after the discovery: the bounds that the layout's statements
    give the gaps, but in the single-cut pass (``dry``), which frees every
    gap (`_stated_gaps`); and the steps of the rows' latch-up limits, which
    the single-cut pass holds too (`_stepped_limits`)."""
    _stated_gaps(constraints, placed, names, dry)
    _stepped_limits(constraints, placed, big)


def _stepped_limits(constraints: Constraints, placed: NativeRows, big: int) -> None:
    """Each transistor row whose latch-up limit steps as the rows move apart
    (``NativeRows.stepped``) at one of its steps, a choice of the solve's:
    the step's reach, and the spaces from an n-well that it needs, each a
    difference of rows' offsets (decisions/rows.md, "As a lowering spreads
    the rows, ...")."""
    # The rows whose steps need the same spaces, each held by the same rows
    # at every step, share one choice's binaries: a point that keeps a
    # step's spaces holds each of those rows' reaches at every step below
    # it, which are no longer, so that the set is the one that a choice for
    # each row gives, with fewer binaries.
    shared: dict[object, list[Stepped]] = {}
    for stepped in placed.stepped:
        held = {(s.reach.lower, s.reach.upper) for s in stepped.steps}
        needs = tuple(
            (s.limit, tuple((a.lower, a.upper, a.least) for a in s.apart))
            for s in stepped.steps
        )
        shared.setdefault(needs if len(held) == 1 else stepped.row, []).append(stepped)
    for rows in shared.values():
        options = [
            [
                *(_reached(r.steps[k].reach) for r in rows),
                *(
                    ("$row." + a.lower, "$row." + a.upper, a.least, a.reason, ())
                    for a in rows[0].steps[k].apart
                ),
            ]
            for k in range(len(rows[0].steps))
        ]
        which = ", ".join(r.row for r in rows)
        constraints.one_of(
            "limit." + rows[0].row,
            options,
            f"rows {which} at a step of their latch-up distance",
            (),
            big,
        )


def _reached(reach: native_rows.Reach) -> Difference:
    """``reach`` as a difference: row ``upper`` at most ``most`` above row
    ``lower``."""
    return ("$row." + reach.upper, "$row." + reach.lower, -reach.most, reach.reason, ())


def _gap_rows(
    constraints: Constraints,
    placed: NativeRows,
    names: Sequence[str],
    alike: Sequence[Sequence[int]],
) -> None:
    """The relations between the rows' offsets, ``names``, of a stack or of
    each frame, in the discovery problem: each gap at least the least that
    placement gives it with no statement (``NativeRows.least``), which the
    rules between the rows' shapes and the wells' spaces set; each
    transistor row within the latch-up distance of the tap rows that hold
    it, as every step of its limit holds it, measured with every gap at its
    least (``NativeRows.reaches``); each set of ``alike`` equal
    (`_held_alike`)."""
    rows = placed.rows
    for (u, v), least in zip(placed.adjacent, placed.least, strict=True):
        between = f"{rows[u].declaration.name} above {rows[v].declaration.name}"
        constraints.add(names[v], names[u], least, f"{between} as far as the rules ask")
    for reach in placed.reaches:
        constraints.add(
            "$row." + reach.upper, "$row." + reach.lower, -reach.most, reach.reason
        )
    _held_alike(constraints, placed, list(names), alike)


def _stated_gaps(
    constraints: Constraints, placed: NativeRows, names: Sequence[str], dry: bool
) -> None:
    """The bounds that the layout's statements give the gaps between the
    rows' offsets, ``names``, after the discovery: each gap at least as
    placed, which holds its stated least, and as placed where the layout
    pins it; none in the single-cut pass (``dry``), which frees every gap."""
    if dry:
        return
    rows = placed.rows
    free = placed.free or (False,) * len(placed.adjacent)
    for (u, v), loose in zip(placed.adjacent, free, strict=True):
        apart = rows[u].offset - rows[v].offset
        between = f"{rows[u].declaration.name} above {rows[v].declaration.name}"
        constraints.add(
            names[v], names[u], apart, f"{between} at least as far as placed"
        )
        if not loose:
            constraints.add(names[u], names[v], -apart, f"{between} as placed, pinned")


def _pin_windows(
    terminals: Mapping[str, Shape],
    landings: Callable[[str], list[_CutChoice]],
    caps: Mapping[str, Sequence[Shape]],
    exported: Collection[str],
    rails: Collection[str],
    window_of: Callable[[str, Shape, Mapping[str, int]], list[Difference]],
    option_rows: _OptionRows,
    constraints: Constraints,
) -> None:
    """Each pin's window (``window_of``), by option of each choice of what
    lands on it (``landings``), where the solve chooses its cuts, a window
    being a min and a max of their pads, but jointly where several land on
    a rail, which centres them all (`_site_picks`): what the option draws
    stays within the pin's window, a first via at a matched device's
    terminal within its metal by the PDK's figure, which encloses it there
    (`_matched_vias`' second value, the squares that its cut keeps within the
    pin); and a via of two cuts that lands on a rail, which its pads, made
    for the two, may not fill across, as its one cut's did, stands at the
    rail's middle across it, so that the images of a picture stand alike
    there whatever the solve's tie-breaks (two tap rows' landings, which no
    correspondence pairs, at the same side of their rails would move the
    rows that the room derives off each other's images). A window that an
    option's pads don't fit rules it out; the least of the windows holds
    always, which any option does, read by the groups that the choices'
    vias form without statements, each alone (`_free_groups`), but jointly
    at a rail that several centre (`_free_picks`)."""
    for name, terminal in terminals.items():
        landing = landings(name)
        if name not in exported and not any(
            s.layer == terminal.layer for s in caps[name]
        ):
            raise LayoutError(
                f"{name}: terminal has no incident segment or via on its layer"
            )
        if not landing:
            for difference in window_of(name, terminal, {}):
                constraints.add(*difference)
            continue
        alone = len(landing) < 2 or name not in rails
        for picks in (
            [[{c.name: k} for k in range(len(c.options))] for c in landing]
            if alone
            else [_site_picks(landing, name, kept=True)]
        ):
            for pick in picks:
                differences = window_of(name, terminal, pick)
                option_rows.of(pick).extend(differences)
                # A window that the option's pads don't fit rules it out.
                bounds_k = {(a, b): d for a, b, d, _, _ in differences}
                if any(
                    (b, a) in bounds_k and d + bounds_k[(b, a)] > 0
                    for (a, b), d in bounds_k.items()
                ):
                    taken = (
                        _way(c.options[pick[c.name]]) or "one cut"
                        for c in landing
                        if c.name in pick
                    )
                    option_rows.drop(
                        pick,
                        f"{name}'s native pin window holds no pad of {', '.join(taken)}",
                    )
        groups = [picks for _, picks in _free_groups(landing, name)]
        if name in rails and len(groups) > 1:
            groups = [_free_picks(landing, name)]
        for picks in groups:
            free = [window_of(name, terminal, p) for p in picks]
            for difference in _edge_bounds(free):
                constraints.add(*difference)


# The most combinations of the options of the choices that meet at a site
# that a bound which couples them reads (`_site_picks`): 3 x 3 at a run's two
# ends, which most sites need at most; more is refused, as a model that grows
# as 3 to the power of the choices would run into the work limit unseen.
_JOINT = 81


def _site_picks(
    choices: Sequence[_CutChoice], site: str, *, kept: bool = False
) -> list[dict[str, int]]:
    """The picks by which a bound at ``site`` that couples ``choices``, the
    choices whose vias' pads meet there, reads their pads: each combination
    of their options, or with ``kept`` of those that their statements and
    the kind's mode keep, so that it holds the pads that the options taken
    draw, never a baseline's, which no way's need hold: minimum area pads
    one cut's (on gf180mcuD an unlanded m2 pad is 520 by 280 nm at one cut,
    380 by 800 at two along y). Each of one choice is its option's, of
    several a joint option (`_OptionRows`). A bound that is a max or a min
    of the pads reads each choice alone instead, by option (`_lower`); a
    LayoutError where more than ``_JOINT`` combinations couple, naming each
    choice's vias and the ways that the bound reads, with the remedy: with
    ``kept``, statements of their rooms, which keep a way each; without,
    which reads every way whatever is stated, fewer vias' pads there."""
    ways = [
        [k for k, o in enumerate(c.options) if not kept or _way(o) not in c.left_out]
        for c in choices
    ]
    count = prod(len(w) for w in ways)
    if count > _JOINT:
        each = "; ".join(
            f"{', '.join(v for v, _ in c.members)} "
            f"({', '.join(_way(c.options[k]) or 'one cut' for k in w)})"
            for c, w in zip(choices, ways, strict=True)
        )
        remedy = (
            "state the rooms of some of their vias (two_cuts, single_cuts), "
            "which keep one way each"
            if kept
            else "the bound reads every way of each, whatever is stated, so "
            "draw fewer vias' pads here, of fewer choices"
        )
        raise LayoutError(
            f"{site}: the pads of {len(choices)} choices' vias meet here, whose "
            f"bound couples {count} combinations of their ways, more than "
            f"{_JOINT}: {each}; {remedy}"
        )
    names = [c.name for c in choices]
    return [dict(zip(names, ks, strict=True)) for ks in product(*ways)]


def _free_groups(
    choices: Sequence[_CutChoice], site: str
) -> list[tuple[list[_CutChoice], list[dict[str, int]]]]:
    """The groups that the vias of ``choices`` form without statements
    (``_CutChoice.free``), each with its choices and its picks, by which what
    the lowering reads before the solve at ``site`` reads their pads: the
    group's choices at one way alike, every way that they all have, so that
    it is the same whether a statement splits the group or not, statements
    barring options in the solve alone (`_every_way`); where the choices
    share no way, as the draw pass's may, each combination of theirs. A
    bound that is a max or a min of the pads holds each group's least, the
    groups being independent; one that couples them reads each combination
    of the groups' picks (`_free_picks`)."""
    groups: dict[str, list[_CutChoice]] = {}
    for c in choices:
        groups.setdefault(c.free or c.name, []).append(c)
    found: list[tuple[list[_CutChoice], list[dict[str, int]]]] = []
    for members in groups.values():
        ways = [[_way(o) for o in c.options] for c in members]
        common = [w for w in ("x", "y", None) if all(w in own for own in ways)]
        found.append(
            (
                members,
                [
                    {c.name: own.index(w) for c, own in zip(members, ways, strict=True)}
                    for w in common
                ]
                or _site_picks(members, site),
            )
        )
    return found


def _free_picks(choices: Sequence[_CutChoice], site: str) -> list[dict[str, int]]:
    """Each combination of the picks of the groups that the vias of
    ``choices`` form without statements (`_free_groups`), by which a bound
    before the solve at ``site`` that couples the groups reads their pads: a
    LayoutError past ``_JOINT``, naming each group's vias and the ways read,
    which statements don't narrow."""
    groups = _free_groups(choices, site)
    count = prod(len(picks) for _, picks in groups)
    if count > _JOINT:
        each = []
        for members, picks in groups:
            first = members[0]
            ways = sorted({p[first.name] for p in picks})
            each.append(
                f"{', '.join(v for c in members for v, _ in c.members)} "
                f"({', '.join(_way(first.options[k]) or 'one cut' for k in ways)})"
            )
        raise LayoutError(
            f"{site}: the pads of {len(groups)} groups' vias meet here, whose bound "
            f"before the solve couples {count} combinations of their ways, more "
            f"than {_JOINT}: {'; '.join(each)}; the bound reads every way of each "
            "group, whatever is stated, so draw fewer vias' pads here, of fewer "
            "groups"
        )
    return [
        {k: v for pick in picks for k, v in pick.items()}
        for picks in product(*(picks for _, picks in groups))
    ]


@dataclass
class _OptionRows:
    """The rows that the choices of vias' cuts hold where their options are
    taken, which `_choose_cuts` states: each option's differences, by
    choice (``by``); each joint option's, a pick of several choices'
    options whose pads meet at a site, which hold where each takes its
    option (``joint``, `_site_picks`); and the options, and the picks, that
    native metal rules out, each with what rules it out."""

    by: dict[str, list[list[Difference]]]
    joint: list[tuple[dict[str, int], list[Difference]]] = field(default_factory=list)
    dropped: dict[str, dict[int, str]] = field(default_factory=dict)
    barred: list[tuple[dict[str, int], str]] = field(default_factory=list)

    def of(self, pick: Mapping[str, int]) -> list[Difference]:
        """The rows of ``pick``: its option's, of one choice, else a joint
        option's, new."""
        if len(pick) == 1:
            ((name, k),) = pick.items()
            return self.by[name][k]
        self.joint.append((dict(pick), []))
        return self.joint[-1][1]

    def drop(self, pick: Mapping[str, int], why: str) -> None:
        """``pick`` ruled out by native metal, ``why``."""
        if len(pick) == 1:
            ((name, k),) = pick.items()
            self.dropped.setdefault(name, {})[k] = why
        else:
            self.barred.append((dict(pick), why))


def _joint_rows(
    constraints: Constraints,
    option_rows: _OptionRows,
    out: Mapping[str, Mapping[int, tuple[str, Sequence[Difference]]]],
    units_big: int,
) -> list[Row]:
    """The rows of ``option_rows``' joint options, by the binaries of the
    options that each choice keeps (``out``): each difference of a pick held
    where each of its choices takes its option, relaxed by ``units_big`` for
    each that doesn't, a choice that keeps one option taking it; none for a
    pick of an option that the solve never takes; and each pick that native
    metal rules out barred, an UnspecifiedGeometry where every choice of it
    keeps its option alone."""

    def deciding(pick: Mapping[str, int]) -> list[str] | None:
        found: list[str] = []
        for name, k in pick.items():
            options = out.get(name, {})
            if k not in options:
                return None
            if len(options) > 1:
                found.append(options[k][0])
        return found

    rows: list[Row] = []
    for pick, differences in option_rows.joint:
        found = deciding(pick)
        if found is None:
            continue
        if not found:
            for difference in differences:
                constraints.add(*difference)
            continue
        n = len(found)
        for a, b, distance, why, of in differences:
            a, b, units = constraints.unpinned(a, b, distance)
            terms = tuple((z, -units_big) for z in found)
            if a != b:
                rows.append(
                    Row(((b, 1), (a, -1), *terms), units - n * units_big, None, why, of)
                )
            elif units > 0:
                rows.append(Row(tuple((z, -1) for z in found), 1 - n, None, why, of))
    for pick, why in option_rows.barred:
        found = deciding(pick)
        if found == []:
            raise UnspecifiedGeometry(f"{', '.join(pick)}: {why}")
        if found:
            rows.append(Row(tuple((z, -1) for z in found), 1 - len(found), None, why))
    return rows


def _picked(
    caps_of: Callable[[str, Mapping[str, int]], list[Shape]],
    pick: Mapping[str, int],
    node: str,
) -> list[Shape]:
    """``caps_of(node, pick)``, for a caller that asks by node alone."""
    return caps_of(node, pick)


def _big(shapes: Sequence[Shape]) -> int:
    """More than any distance between two coordinates of a lowering's solve:
    the extent of what it draws on (``shapes``, what was drawn before it and
    the pins), twice round, and 0.1 mm."""
    if not shapes:
        return 100_000
    box = Rect.bounding(s.rect for s in shapes)
    return 2 * (box.width + box.height) + 100_000


@dataclass(frozen=True)
class _NearPair:
    """A pad of ``via``'s that some of the ways of its cuts make larger than
    its one cut's, near a shape of another net's, or of its own that the
    proof doesn't take as one conductor with it, which no relation proves
    it apart from: ``ways``, those that bring it within the space of the
    shape where the single-cut pass placed the two; ``sides``, the four
    sides of the shape that it may stand on, as differences."""

    via: str
    ways: frozenset[str]
    sides: tuple[Difference, ...]
    why: str
    # The pad's layer, the shape that it comes near, and the shape drawn
    # before the routing that that stands for, where it does: what the
    # choice of its side is keyed by.
    layer: str = ""
    other: Footprint | None = None
    base: Shape | None = None


def _near_sides(
    tech: Tech,
    constraints: Constraints,
    footprints: Sequence[Footprint],
    base: Sequence[tuple[Footprint, Shape]],
    ways: Mapping[str, Mapping[str | None, Sequence[Shape]]],
    spaced: _Spaced,
    clustered: _Clusters,
    one_conductor: Callable[..., bool],
    holding: tuple[Mapping[str, tuple[str, str]], Mapping[str, tuple[str, str, int]]],
) -> list[_NearPair]:
    """The pads of the vias whose cuts the solve chooses, each with the
    ways of its cuts (``ways``, by via, its pads one cut and two along
    either axis) that make it larger than its one cut's, and the shapes
    that they come near: of every footprint and every shape drawn before
    the routing (``base``, moving with its row), those of another net, or
    of the via's own that the proof doesn't take as one conductor with it,
    on a layer that the rules keep a space from the pad's, which no
    relation proves apart from the pad at its largest, and which the pad
    would come within the space of where the single-cut pass placed
    them, each at its largest, by the differences, which bound how near
    they may stand wherever the solve places them: the separation proof
    would otherwise lack them apart, which the solve doesn't see. Each
    way that makes the pad larger and that the proof doesn't take as one
    conductor with the shape, a pad that a wire continuing a rail covers
    being the rail's metal while it stays within the wire (`_holding`),
    takes a side of it, which the solve chooses where the way is taken
    (`_choose_cuts`), by the graph's order where it is taken."""

    def reach(low: Expr, high: Expr) -> float:
        """The least that ``low`` can stand above ``high`` by the
        differences: how far apart they are at the nearest."""
        a, b, _ = constraints.unpinned(high.variable, low.variable, 0)
        if a == b:
            return (
                low.offset
                - high.offset
                + (
                    constraints.pinned.get(low.variable, 0)
                    - constraints.pinned.get(high.variable, 0)
                )
            )
        least = constraints.distance(a, b)
        if least is None:
            return float("-inf")
        shift = constraints.pinned.get(low.variable, 0) - constraints.pinned.get(
            high.variable, 0
        )
        return least + shift + low.offset - high.offset

    by_layer: dict[str, list[Footprint]] = {}
    for f in (*footprints, *(f for f, _ in base)):
        by_layer.setdefault(f.layer, []).append(f)
    drawn_before = {id(f): s for f, s in base}
    # Each choice pad's largest, about its point, for its shape near
    # another's.
    largest: dict[int, Footprint] = {}
    for f in footprints:
        if f.owner in ways:
            box = Rect.bounding(
                s.rect
                for way in ways[f.owner].values()
                for s in way
                if s.layer == f.layer
            )
            largest[id(f)] = _at(f.owner, f.owner, Shape(f.layer, box, f.net), f.joins)
    found: list[_NearPair] = []
    for p in footprints:
        if p.owner not in ways:
            continue
        one = Rect.bounding(s.rect for s in ways[p.owner][None] if s.layer == p.layer)
        larger = {
            way: Rect.bounding(s.rect for s in pads if s.layer == p.layer)
            for way, pads in ways[p.owner].items()
            if way is not None
        }
        larger = {way: box for way, box in larger.items() if box != one}
        if not larger:
            continue
        big = largest[id(p)]
        layers = [
            p.layer,
            *(
                lay
                for lay in by_layer
                if lay != p.layer and layer_space(tech, p.layer, lay)
            ),
        ]
        held, covered = holding
        # Each larger way's pad, about the via's point, and what the proof
        # takes the rails to hold as it stands: a pad that a wire continuing
        # a rail covers is the rail's metal while it stays within the wire.
        way_pads = {
            way: _at(p.owner, p.owner, Shape(p.layer, box, p.net), p.joins)
            for way, box in larger.items()
        }
        way_held = {
            way: {
                **held,
                **{
                    v: (source, layer)
                    for v, (source, layer, half) in covered.items()
                    if v != p.owner
                    or max(-box.x0, box.x1, -box.y0, box.y1) <= half
                    or layer != p.layer
                },
            }
            for way, box in larger.items()
        }
        for layer in layers:
            for q in by_layer.get(layer, ()):
                apart = set(larger)
                if id(q) in drawn_before:
                    if q.net == p.net:
                        continue
                else:
                    apart = {
                        way
                        for way in larger
                        if not one_conductor(way_pads[way], q, held=way_held[way])
                    }
                    if not apart:
                        continue
                gap = layer_space(tech, p.layer, q.layer)
                if p.layer == q.layer and tech.is_conductor(p.layer):
                    gap = max(gap, tech.wide_space(q.layer, _static_width(q)))
                least = _least(spaced, p, q)
                if least is not None and least.distance > gap:
                    gap = least.distance
                gap = max(gap, clustered.gap(p, q, ((p.owner, p.layer),)))
                if not gap:
                    continue
                if any(
                    _proven(constraints, upper, lower, gap, metric=False)
                    for upper, lower in (
                        (q.x0, big.x1),
                        (big.x0, q.x1),
                        (q.y0, big.y1),
                        (big.y0, q.y1),
                    )
                ):
                    continue
                # Near wherever the differences let the two stand, the other
                # at its largest: each of the pad's ways that may come near it
                # wherever the solve places them, by its own pad, as the ways
                # together, larger than any of them, would come near shapes
                # that none of them does.
                other = largest.get(id(q), q)
                close = frozenset(
                    way
                    for way in apart
                    if all(
                        reach(pad_low, other_high) < gap
                        and reach(other_low, pad_high) < gap
                        for pad_low, pad_high, other_low, other_high in (
                            (way_pads[way].x0, way_pads[way].x1, other.x0, other.x1),
                            (way_pads[way].y0, way_pads[way].y1, other.y0, other.y1),
                        )
                    )
                )
                if not close:
                    continue
                why = (
                    f"{p.owner}: its pads two cuts apart from {q.owner} "
                    f"({q.layer}, {q.net}) on one side"
                )
                found.append(
                    _NearPair(
                        p.owner,
                        close,
                        tuple(
                            (
                                lower.variable,
                                upper.variable,
                                lower.offset - upper.offset + gap,
                                why,
                                (p.owner, q.owner),
                            )
                            for upper, lower in (
                                (q.x0, p.x1),
                                (p.x0, q.x1),
                                (q.y0, p.y1),
                                (p.y0, q.y1),
                            )
                        ),
                        why,
                        p.layer,
                        q,
                        drawn_before.get(id(q)),
                    )
                )
    return found


@dataclass(frozen=True)
class _Decision:
    """The open choices of vias' cuts as the solve decides them
    (`_choose_cuts`): its ``levels`` before the wires' length, the fewest
    single cuts; its ``preference`` after the extent, the fewest rooms other
    than two cuts along their wires' axis; the binaries' ``ties``, in the
    graph's order, the cuts' and then the pads' sides'; each
    choice's options that may hold, by index, each with its binary and the
    differences that it states, which the caller states as decided; the
    solve's rows of its own and their binaries, which the caller drops
    then (`Constraints.release`)."""

    levels: tuple[tuple[str, Mapping[str, int]], ...]
    preference: Mapping[str, int]
    ties: tuple[str, ...]
    options: Mapping[str, Mapping[int, tuple[str, list[Difference]]]]
    rows: tuple[Row, ...]
    binaries: tuple[str, ...]
    # Of each pad of ``near`` that takes a side, by its index, its sides'
    # binaries, by the side's index: left, right, below and above, those
    # that the differences rule out left out.
    sides: tuple[tuple[int, tuple[tuple[int, str], ...]], ...] = ()


def _choose_cuts(
    constraints: Constraints,
    graph: Graph,
    choices: Sequence[_CutChoice],
    option_rows: _OptionRows,
    edges: Mapping[str, Sequence[str]],
    near: Sequence[_NearPair],
    big: int,
) -> _Decision:
    """The open choices of ``choices`` as rows of the solve: a binary for
    each option of a choice that the placed geometry doesn't rule out
    (``option_rows.dropped``), exactly one of them 1, an UnspecifiedGeometry
    naming what rules each out where it rules them all out; each difference
    of the options' (``option_rows``) as one row, its distance the sum of
    each option's times its binary, exact as the binaries are whole, an
    option without it relaxed by ``big``, and the joint options' rows
    (`_joint_rows`); the pads' edges (``edges``, by via)
    fixed once the via's point and binaries are; and for each pad of
    ``near`` whose taken way brings it near another shape, a side of the
    shape that it stands on, a binary each but for the sides that the differences rule
    out, its row relaxed by as little as the differences allow where it is
    0, one side exactly where the way is taken. A choice of one option
    states its differences. The fewest single cuts first, each option's
    binary times the cuts that it keeps single; then, after the extent,
    the fewest rooms other than two cuts along the axis that a group's
    wires all run along (``_CutChoice.axis``); then, in the graph's order,
    each choice's first option that the terms before allow, and each pad's
    first side, left, right, below, above."""
    grid = constraints.grid
    order = {n.name: i for i, n in enumerate(graph.nodes)}
    units_big = -(-big // grid)
    singles: dict[str, int] = {}
    lines: dict[str, int] = {}
    preference: dict[str, int] = {}
    ties: list[str] = []
    rows: list[Row] = []
    binaries: list[str] = []
    determined: list[Determined] = []
    out: dict[str, dict[int, tuple[str, list[Difference]]]] = {}
    for c in sorted(choices, key=lambda c: sorted(order[v] for v, _ in c.members)):
        dropped = option_rows.dropped.get(c.name, {})
        keep = [
            k
            for k in range(len(c.options))
            if k not in dropped and _way(c.options[k]) not in c.left_out
        ]
        if not keep:
            # An error, never an option without the bounds that rule it out
            # (decisions/authored_routing.md, "The lowering's objective is
            # lexicographic: ...").
            raise UnspecifiedGeometry(
                f"{c.name}: native metal rules out every room for its cuts: "
                + "; ".join(
                    why
                    for k, why in dropped.items()
                    if _way(c.options[k]) not in c.left_out
                )
            )
        options = {
            k: (f"$binary.cuts.{c.name}.{k}", list(option_rows.by[c.name][k]))
            for k in keep
        }
        out[c.name] = options
        if len(keep) == 1:
            (k,) = keep
            for difference in options[k][1]:
                constraints.add(*difference)
            options[k] = (options[k][0], [])
            continue
        mine = [options[k][0] for k in keep]
        binaries += mine
        names = tuple(v for v, _ in c.members)
        rows.append(
            Row(
                tuple((b, 1) for b in mine),
                1,
                1,
                f"{c.name}: one way of its cuts",
                names,
            )
        )
        by: dict[tuple[str, str], dict[int, int]] = {}
        said: dict[tuple[str, str], tuple[str, tuple[str, ...]]] = {}
        for k in keep:
            for a, b, distance, why, of in options[k][1]:
                a, b, units = constraints.unpinned(a, b, distance)
                if a == b:
                    continue
                found = by.setdefault((a, b), {})
                found[k] = max(found.get(k, units), units)
                said.setdefault((a, b), (why, tuple(of)))
        for (a, b), units_by in by.items():
            terms: list[tuple[str, int]] = [(b, 1), (a, -1)]
            for k, binary in zip(keep, mine, strict=True):
                units = units_by.get(k, -units_big)
                if units:
                    terms.append((binary, -units))
            why, of = said[(a, b)]
            rows.append(Row(tuple(terms), 0, None, why, of))
        _option_terms(c, keep, mine, singles, lines, preference)
        # The graph's order takes the first option that the terms allow,
        # each later one's binary as low as it can be, from the last.
        ties += mine[:0:-1]
        determined.append((tuple(mine[1:]), (mine[0],)))
        for v, _ in c.members:
            if edges.get(v):
                determined.append(((f"{v}.x", f"{v}.y", *mine), tuple(edges[v])))
    rows += _joint_rows(constraints, option_rows, out, units_big)
    group_of = {v: c for c in choices for v, _ in c.members}
    side_ties: list[str] = []
    side_binaries: list[tuple[int, tuple[tuple[int, str], ...]]] = []
    for i, pair in enumerate(near):
        c = group_of[pair.via]
        options = out[c.name]
        single = len(options) == 1
        taking = [b for k, (b, _) in options.items() if _way(c.options[k]) in pair.ways]
        if not taking:
            continue
        sides: list[tuple[int, str]] = []
        side_rows: list[Row] = []
        held = False
        for j, (a, b, distance, why, of) in enumerate(pair.sides):
            a, b, units = constraints.unpinned(a, b, distance)
            if a == b:
                if units > 0:
                    continue  # the differences rule this side out
                held = True
                break
            back = constraints.distance(b, a)
            if back is not None and back + units * grid > 0:
                continue  # the differences rule this side out
            low = constraints.distance(a, b)
            slack = units_big if low is None else min(units_big, units - low // grid)
            if slack <= 0:
                held = True
                break  # it stands on this side wherever the rows let it
            side = f"$binary.side.{i}.{j}"
            sides.append((j, side))
            side_rows.append(
                Row(((b, 1), (a, -1), (side, -slack)), units - slack, None, why, of)
            )
        if held:
            continue
        rows.extend(side_rows)
        # One side where the way is taken, none where it isn't: none left
        # where the differences rule every side out, so that the way can't be
        # taken.
        total = 1 if single else 0
        rows.append(
            Row(
                (
                    *((side, 1) for _, side in sides),
                    *(() if single else ((b, -1) for b in taking)),
                ),
                total,
                total,
                pair.why,
                (pair.via,),
            )
        )
        if sides:
            mine = [side for _, side in sides]
            binaries += mine
            # Left, right, below, above: the first that the terms before
            # allow, in the pairs' order (``near``'s).
            side_ties += mine[:0:-1]
            side_binaries.append((i, tuple(sides)))
    if rows:
        constraints.transient(rows, binaries, determined)
    return _Decision(
        tuple(
            (name, terms)
            for name, terms in (
                ("the fewest single cuts", singles),
                ("the pads' line ends", lines),
            )
            if terms
        ),
        preference,
        (*ties, *side_ties),
        out,
        tuple(rows),
        tuple(binaries),
        tuple(side_binaries),
    )


def _option_terms(
    c: _CutChoice,
    keep: Sequence[int],
    binaries: Sequence[str],
    singles: dict[str, int],
    lines: dict[str, int],
    preference: dict[str, int],
) -> None:
    """The objective's terms of ``c``'s options that the placed geometry
    leaves (``keep``, each with its binary): the cuts that each keeps
    single (``singles``); the cuts of each room of two that stands across
    the line that they stand on (``lines``, the pads' line ends,
    `_line_axis`), each the end of a short line that asks for an end pad;
    and each room other than two cuts along the axis that the group's wires
    all run along (``preference``)."""
    for k, binary in zip(keep, binaries, strict=True):
        way = _way(c.options[k])
        kept = sum(
            1
            for _, cuts in c.members
            for cut, axis in c.options[k]
            if cut in cuts and axis is None
        )
        if kept:
            singles[binary] = kept
        if c.line is not None and way not in (None, c.line):
            lines[binary] = sum(len(cuts) for _, cuts in c.members)
        if c.axis is not None and way != c.axis:
            preference[binary] = 1


def _chosen_footprints(
    footprints: Sequence[Footprint],
    chosen_of: Mapping[str, tuple[_CutChoice, frozenset[str]]],
    chosen: Mapping[str, int],
    option_pads: Mapping[str, Sequence[Sequence[Shape]]],
    alias: Mapping[str, str],
) -> list[Footprint]:
    """``footprints`` with each via whose cuts the solve chose drawn as its
    chosen option's shapes, about its point, each joined to what its
    footprints on that layer were joined to."""
    joined: dict[tuple[str, str], frozenset[str]] = {}
    for f in footprints:
        if f.owner in chosen_of:
            key = (f.owner, f.layer)
            joined[key] = joined.get(key, frozenset()) | f.joins
    out = [f for f in footprints if f.owner not in chosen_of]
    for v, (c, _) in chosen_of.items():
        out.extend(
            _at(v, v, s, joined.get((v, s.layer), frozenset((alias[v],))))
            for s in option_pads[v][chosen[c.name]]
        )
    return out


def _side_choice(
    constraints: Constraints, name: str, pair: _NearPair, big: int
) -> list[str]:
    """``pair``'s pad on one of its sides of the shape that it comes near,
    left, right, below or above, a choice of the solve's
    (`Constraints.one_of`), each option relaxed by as little as the
    differences allow, which settles into the side that the point stands
    on; none where a side holds wherever the rows let it. The binaries of
    the sides that may hold, in that order."""
    needs: list[int] = []
    for a, b, distance, _, _ in pair.sides:
        ua, ub, units = constraints.unpinned(a, b, distance)
        low = None if ua == ub else constraints.distance(ua, ub)
        needs.append(big if low is None else units * constraints.grid - low)
    if min(needs) <= 0:
        return []
    return constraints.one_of(
        name,
        [[side] for side in pair.sides],
        pair.why,
        (pair.via,),
        min(big, max(needs)),
    )


def _two_cuts(
    tech: Tech,
    via: Via,
    regions: Mapping[str, Rect],
    axes: Mapping[str, str],
    around: Mapping[str, Mapping[str, int]] | None,
) -> dict[str, Rect]:
    """``regions`` (``_arrays``) with a region for two cuts side by side,
    along the axis that ``axes`` gives, for each cut of ``via``'s stack that
    it names, whose region holds fewer: as wide as the two cuts, their
    space and the inset that their pads hold them by (`array_inset`), the
    PDK's figure for a matched device's first via where ``around`` gives
    it, about the via's point."""
    out = dict(regions)
    bottom = via.bottom
    for cut in tech.stack(via.bottom, via.top):
        low, high = bottom, cut.above
        bottom = cut.above
        axis = axes.get(cut.name)
        if axis is None:
            continue
        joined = [layer for layer in (low, high) if layer in tech.conductors]
        inset = primitives.array_inset(
            tech, cut.name, joined, (around or {}).get(cut.name)
        )
        size, space = cut.size_nm, cut.space_nm
        region = out.get(cut.name)
        if region is not None:
            w, h = region.width - 2 * inset, region.height - 2 * inset
            if (
                w >= size
                and h >= size
                and primitives.cut_count(tech, cut.name, w)
                * primitives.cut_count(tech, cut.name, h)
                >= 2
            ):
                continue
        along = 2 * size + space + 2 * inset
        across = size + 2 * inset
        w, h = (along, across) if axis == "x" else (across, along)
        out[cut.name] = Rect(-w // 2, -h // 2, w - w // 2, h - h // 2)
    return out


def _within_two(
    tech: Tech,
    via: Via,
    terminals: Mapping[str, Shape],
    axes: Mapping[str, str],
    within: dict[str, list[Rect]],
) -> None:
    """For a via at a matched resistor's terminal, whose metal encloses its
    cut by the PDK's figure (`_matched_vias`' ``within``), the two cuts
    that ``axes`` stands there, enclosed alike."""
    if via.at is None or via.at not in within or via.at not in terminals:
        return
    cut = tech.stack(via.bottom, via.top)[0]
    axis = axes.get(cut.name)
    if axis is None or terminals[via.at].layer != via.bottom:
        return
    least = tech.snap_up(tech.matched_enclosure(via.bottom, cut.name))
    if not least:
        return
    size, pitch = cut.size_nm, cut.size_nm + cut.space_nm
    w, h = (size + pitch, size) if axis == "x" else (size, size + pitch)
    within[via.at].append(Rect(-w // 2, -h // 2, w - w // 2, h - h // 2).grown(least))


def _matched_vias(
    snapshot: Snapshot,
    graph: Graph,
    nodes: Mapping[str, Node],
    pins: Mapping[str, Shape],
) -> tuple[dict[str, dict[str, dict[str, int]]], dict[str, list[Rect]]]:
    """The first vias above a matched device's metal: by name, how far each
    one's first cut's conductors must enclose that cut on every side, by the
    cut's name and the conductor's (`primitives.via`'s `around`); and by
    pin, where the cut of each that stands at the pin must stand within it,
    about the pin's point. They are, where the PDK gives figures for a
    matched device's cuts (`Tech.matched_enclosure`):

    - the vias whose lowest metal the routing joins to a matched device's
      strap or head on its layer (`_joined_vias`), as the matched cuts'
      check reads its first vias: the landings of the accesses from it,
      wherever the solve stands them, on the strap or past its end, the
      vias on the routing's metal that leaves it, and those on a tap's
      rail that the routing joins it to, which the rows draw tall enough
      (`rows.native._rail_width`), each pad drawn by the figure, as a
      strap is narrower than a cut and the figure each side;
    - the vias at a pin of a matched device's metal, a resistor's terminal,
      which stand on it wherever they are (`NativeRows.matched`, and
      `Layout._matched_terminals` for those that `Layout.resistors` drew,
      whose heads `passives.matched_heads` widens): the pad
      above drawn by the figure, the cut kept within the pin's metal by it,
      which the rows draw large enough, so that the metal encloses it and
      the pad below stays one cut's, as do the orders that keep two such
      vias apart."""
    native = snapshot.native_rows
    # The pins of a matched device's metal: the native rows' that they mark
    # so, and the heads of the matched resistors that `Layout.resistors`
    # drew.
    heads = snapshot.matched_terminals
    drawn = frozenset(name for name, shape in pins.items() if shape in heads)
    matched = (native.matched if native is not None else frozenset()) | drawn
    if not matched:
        return {}, {}
    tech = snapshot.tech

    def on_matched(name: str | None) -> bool:
        pin = nodes.get(name) if name is not None else None
        return isinstance(pin, Pin) and pin.source in matched

    # Every via that stands on the metal that the routing joins to a
    # matched device's on its layer: an access's landing on it, wherever
    # the solve stands it, a via on the routing's metal that leaves it, and
    # one on a rail that the routing joins it to.
    layers = frozenset(
        c.shape.layer
        for r in (native.rows if native is not None else ())
        for c in r.contacts
        if c.matched
    ) | {pins[name].layer for name in drawn}
    landings = _joined_vias(graph, nodes, matched, layers)
    found: dict[str, dict[str, dict[str, int]]] = {}
    within: dict[str, list[Rect]] = {}
    for via in graph.nodes:
        if not isinstance(via, Via):
            continue
        at_pin = on_matched(via.at)
        if via.name not in landings and not at_pin:
            continue
        cut = tech.stack(via.bottom, via.top)[0]
        figures = {
            layer: tech.matched_enclosure(layer, cut.name)
            for layer in (via.bottom, cut.above)
        }
        if not any(figures.values()):
            continue
        if at_pin and via.at is not None:
            below = tech.snap_up(figures.pop(via.bottom))
            if below:
                square = Rect.centered(0, 0, cut.size_nm, cut.size_nm)
                within.setdefault(via.at, []).append(square.grown(below))
        found[via.name] = {cut.name: figures}
    return found, within


def _joined_vias(
    graph: Graph,
    nodes: Mapping[str, Node],
    sources: frozenset[str],
    layers: frozenset[str],
) -> frozenset[str]:
    """The vias of `graph` whose bottom's metal, on one of `layers`, joins
    a pin of one of `sources`, native metal, on its layer: through the
    segments on that layer, the accesses' escapes, the vias at a pin or on
    a track, and the pins of one native metal."""
    links: dict[str, set[str]] = defaultdict(set)

    def link(a: str, b: str) -> None:
        links[a].add(b)
        links[b].add(a)

    for segment in graph.segments:
        if segment.layer in layers:
            link(segment.start, segment.end)
    for access in graph.accesses:
        landing = nodes.get(access.landing)
        if isinstance(landing, Via) and landing.bottom in layers:
            link(access.pin, access.landing)
    by_source: dict[str, list[str]] = defaultdict(list)
    for node in graph.nodes:
        if isinstance(node, Pin):
            by_source[node.source].append(node.name)
        elif isinstance(node, Via) and node.bottom in layers:
            if node.at is not None:
                link(node.name, node.at)
            for end in node.on or ():
                link(node.name, end)
    for names in by_source.values():
        for name in names[1:]:
            link(names[0], name)
    frontier = [n for source in sources for n in by_source.get(source, ())]
    reached: set[str] = set()
    while frontier:
        name = frontier.pop()
        if name in reached:
            continue
        reached.add(name)
        node = nodes.get(name)
        # A via joins its bottom's metal, not the layers above it.
        if isinstance(node, Via) and node.bottom not in layers:
            continue
        frontier += links.get(name, set()) - reached
    return frozenset(
        name
        for name in reached
        if isinstance(node := nodes.get(name), Via) and node.bottom in layers
    )


@dataclass(frozen=True)
class _Contact:
    """A contact's via, as `_contact_cuts` fills it: its one cut, of the
    cut layer `cut`, on its net, and the shapes that the cut lands on, of
    the conductor below and the conductor above; and, for the first via
    above a matched device's metal, how far each must enclose every cut on
    every side (`around`, below and above), else 0."""

    single: Footprint
    cut: pdk_pb2.Cut
    rect: Rect
    net: str
    lows: tuple[Rect, ...]
    highs: tuple[Rect, ...]
    enclosures: cut_room.Enclosures
    around: tuple[int, int] = (0, 0)
    layers: tuple[str, str] = ("", "")


def _contact_cuts(
    tech: Tech,
    graph: Graph,
    nets: Mapping[str, str],
    footprints: Sequence[Footprint],
    base_shapes: Sequence[Shape],
    at: Callable[[Footprint], Shape],
    around: Mapping[str, Mapping[str, Mapping[str, int]]] | None = None,
) -> list[Footprint]:
    """``footprints`` with each via's first cut, between its bottom layer
    and the next, as many cuts as fit (``cut_room.places``) within the
    shapes of its net that its one cut lands on, as the solve placed them,
    of each layer: below, the native metal that the rows drew, for a
    contact's via, an access's landing, which must land on it, and the
    wires and the via's pad; above, the segment that it joins and the via's
    pad. Each keeps the layer's space from every cut drawn before the
    lowering and every one cut that the lowering drew. Where fewer than two
    fit, or a landing's cut lands on no native metal, its one cut stays
    where it was. The vias whose cuts the solve chose two are drawn two
    cuts already, which this leaves.

    The first via above a matched device's metal (``around``,
    `_matched_vias`) holds every cut that it fills to the PDK's figure on
    every side, by each conductor, as its one cut's pads do: its cuts stand
    on its one cut's line across a shape narrower than a cut and the figure
    each side, and the metal that encloses them is drawn on each layer, the
    least rectangle around them and the one cut's pad, where it keeps the
    layer's space from every other net's shape there; where it doesn't, the
    cuts furthest from the one cut go, until it does or one is left, which
    stays where it was. Metal of one net that comes nearer such a
    rectangle than the layer's space, which the separation proof doesn't
    cover, is joined to it.

    Nothing reads the graph's order. Contacts' vias of one net whose cuts
    land on one shape below and one above, two gates' accesses on one head
    under one track, share it: each fills its side of the line halfway
    between their cuts, along the axis on which they stand further apart,
    less half the layer's space, so that their cuts keep it across the
    line; and two vias whose cuts would still come nearer than the space,
    as nothing here foresees, both keep their one cut. The cuts of a via
    that isn't matched add no metal, so what the separation proof keeps
    apart stays apart; their space from other cuts is held here, where
    they are drawn, as a place that the solve chose may leave no room that
    a proof would find."""
    around = around or {}
    base: dict[str, list[Shape]] = {}
    for shape in base_shapes:
        base.setdefault(shape.layer, []).append(shape)
    routed: dict[str, list[Footprint]] = {}
    for f in footprints:
        routed.setdefault(f.layer, []).append(f)
    contacts: list[_Contact] = []
    landings = {a.landing for a in graph.accesses}
    for via in graph.nodes:
        if not isinstance(via, Via):
            continue
        cut = tech.stack(via.bottom, via.top)[0]
        net = nets[via.name]
        own = [f for f in routed.get(cut.name, ()) if f.owner == via.name]
        if len(own) != 1:
            continue
        (single,) = own
        r = at(single).rect
        if via.name in landings and not any(
            s.net == net and s.rect.overlaps(r) for s in base.get(via.bottom, ())
        ):
            continue

        def landed(layer: str) -> tuple[Rect, ...]:
            routes = [at(f).rect for f in routed.get(layer, ()) if f.net == net]
            native = [s.rect for s in base.get(layer, ()) if s.net == net]
            return tuple(sorted({d for d in [*routes, *native] if d.overlaps(r)}))

        figures = around.get(via.name, {}).get(cut.name, {})
        least = (
            tech.snap_up(figures.get(via.bottom, 0)),
            tech.snap_up(figures.get(cut.above, 0)),
        )
        below = _sides_and_ends(tech, via.bottom, cut.name)
        above = _sides_and_ends(tech, cut.above, cut.name)
        lows, highs = landed(via.bottom), landed(cut.above)
        if least[0]:
            below = (max(below[0], least[0]), max(below[1], least[0]))
            lows = _on_line(lows, r, least[0])
        if least[1]:
            above = (max(above[0], least[1]), max(above[1], least[1]))
            highs = _on_line(highs, r, least[1])
        contacts.append(
            _Contact(
                single,
                cut,
                r,
                net,
                lows,
                highs,
                cut_room.Enclosures(below=below, above=above),
                least,
                (via.bottom, cut.above),
            )
        )
    filled: dict[int, list[Rect]] = {}
    for i, c in enumerate(contacts):
        size, space = c.cut.size_nm, c.cut.space_nm
        near = Rect.bounding([*c.lows, *c.highs]).grown(size + space)
        others = [
            d
            for d in [
                *(s.rect for s in base.get(c.cut.name, ())),
                *(at(f).rect for f in routed.get(c.cut.name, ()) if f is not c.single),
            ]
            if d.overlaps(near)
        ]
        sharing = [
            o.rect
            for o in contacts
            if o is not c
            and o.net == c.net
            and o.cut.name == c.cut.name
            and set(o.lows) & set(c.lows)
            and set(o.highs) & set(c.highs)
        ]
        found = cut_room.places(
            c.lows,
            c.highs,
            others,
            size,
            space,
            c.enclosures,
            tech.grid,
            c.rect,
            _halfway(tech, c.rect, sharing, size, space),
            c.cut.array_space_nm,
            c.cut.array_cuts,
        )
        if len(found) >= 2:
            filled[i] = [Rect(x, y, x + size, y + size) for x, y in found]
    # Two vias' cuts nearer than the space, which the line halfway between
    # vias that share their shapes, and metal's space between vias of two
    # nets, keep apart: both keep their one cut, as neither comes first.
    clashing = {
        n
        for i, j in combinations(sorted(filled), 2)
        if contacts[i].cut.name == contacts[j].cut.name
        and any(
            not cut_room.clear(
                (a.x0, a.y0), [b], contacts[i].cut.size_nm, contacts[i].cut.space_nm
            )
            for a in filled[i]
            for b in filled[j]
        )
        for n in (i, j)
    }
    for n in clashing:
        del filled[n]
    # The metal that encloses a matched via's cuts by the figure, on each
    # layer, where it keeps the layer's space from every other net's shape;
    # else the cuts furthest from the one cut go, those as far alike, so
    # that mirror images stay mirror images.
    metal: dict[int, list[Shape]] = {}
    for i in sorted(filled):
        c = contacts[i]
        if not any(c.around):
            continue
        cuts = list(filled[i])
        drawn: list[Shape] = []
        while len(cuts) >= 2:
            drawn = [
                Shape(layer, Rect.bounding([*cuts, c.rect]).grown(least), c.net)
                for layer, least in zip(c.layers, c.around, strict=True)
                if least
            ]
            if all(_keeps_space(tech, shape, base, routed, at) for shape in drawn):
                break
            furthest = max(_squared_distance(q, c.rect) for q in cuts)
            cuts = [q for q in cuts if _squared_distance(q, c.rect) < furthest]
        if len(cuts) < 2:
            del filled[i]
            continue
        filled[i] = cuts
        metal[i] = drawn
    # Two nets' such metal nearer each other than the space: both keep their
    # one cut, as neither comes first.
    apart = {
        n
        for i, j in combinations(sorted(metal), 2)
        if contacts[i].net != contacts[j].net
        and any(
            a.layer == b.layer and _gap(a.rect, b.rect) < tech.space(a.layer)
            for a in metal[i]
            for b in metal[j]
        )
        for n in (i, j)
    }
    for n in apart:
        del filled[n]
        del metal[n]
    placed = {
        id(contacts[i].single): [
            replace(
                contacts[i].single,
                x0=Expr("$zero", r.x0),
                y0=Expr("$zero", r.y0),
                x1=Expr("$zero", r.x1),
                y1=Expr("$zero", r.y1),
            )
            for r in cuts
        ]
        for i, cuts in filled.items()
    }
    out = [g for f in footprints for g in placed.get(id(f), [f])]
    added = [
        Footprint(
            contacts[i].single.owner,
            shape.layer,
            shape.net,
            Expr("$zero", shape.rect.x0),
            Expr("$zero", shape.rect.y0),
            Expr("$zero", shape.rect.x1),
            Expr("$zero", shape.rect.y1),
            frozenset(),
        )
        for i, shapes in sorted(metal.items())
        for shape in shapes
    ]
    out += added
    out += _joined(tech, [at(f) for f in added], base, out, at)
    return out


def _on_line(shapes: Sequence[Rect], cut: Rect, least: int) -> tuple[Rect, ...]:
    """`shapes`, each narrower across than `cut` and `least` each side made
    exactly that wide about `cut`'s middle there, so that the cuts placed
    within it by `least` stand on `cut`'s line: what a matched via's cuts
    may fill, the metal around them drawn where it isn't."""
    out: set[Rect] = set()
    need = cut.width + 2 * least
    for r in shapes:
        x0, x1, y0, y1 = r.x0, r.x1, r.y0, r.y1
        if r.width < need:
            x0, x1 = cut.x0 - least, cut.x1 + least
        if r.height < need:
            y0, y1 = cut.y0 - least, cut.y1 + least
        out.add(Rect(x0, y0, x1, y1))
    return tuple(sorted(out))


def _squared_distance(a: Rect, b: Rect) -> int:
    """The square of the distance between the centres of `a` and `b`,
    doubled."""
    return (a.x0 + a.x1 - b.x0 - b.x1) ** 2 + (a.y0 + a.y1 - b.y0 - b.y1) ** 2


def _gap(a: Rect, b: Rect) -> int:
    """How far apart `a` and `b` stand, along x or along y, whichever is
    further: 0 where they touch or overlap. At most the distance between
    them, so that a space held by it holds."""
    return max(0, b.x0 - a.x1, a.x0 - b.x1, b.y0 - a.y1, a.y0 - b.y1)


def _keeps_space(
    tech: Tech,
    shape: Shape,
    base: Mapping[str, Sequence[Shape]],
    routed: Mapping[str, Sequence[Footprint]],
    at: Callable[[Footprint], Shape],
) -> bool:
    """Whether `shape` keeps its layer's space, or the wide metal's, from
    every shape of another net on its layer, drawn before the lowering or
    by it."""
    layer = shape.layer
    others = [
        *(s.rect for s in base.get(layer, ()) if s.net != shape.net),
        *(at(f).rect for f in routed.get(layer, ()) if f.net != shape.net),
    ]
    for o in others:
        space = max(
            tech.space(layer),
            tech.wide_space(layer, min(o.width, o.height)),
            tech.wide_space(layer, min(shape.rect.width, shape.rect.height)),
        )
        if _gap(shape.rect, o) < space:
            return False
    return True


def _joined(
    tech: Tech,
    added: Sequence[Shape],
    base: Mapping[str, Sequence[Shape]],
    footprints: Sequence[Footprint],
    at: Callable[[Footprint], Shape],
) -> list[Footprint]:
    """Metal that joins each of `added` to every shape of its net on its
    layer that stands nearer it than the layer's space along x or along y,
    across what they share of the other axis: a notch that DRC would find,
    which nothing of another net can stand in, as it would be nearer than
    the space to both."""
    joins: dict[tuple[str, Rect], Footprint] = {}
    for shape in added:
        a = shape.rect
        mine = [
            *(s.rect for s in base.get(shape.layer, ()) if s.net == shape.net),
            *(
                at(f).rect
                for f in footprints
                if f.layer == shape.layer and f.net == shape.net
            ),
        ]
        space = tech.space(shape.layer)
        for b in mine:
            if b.overlaps(a) or b.touches(a):
                continue
            bridge = None
            low, high = max(a.y0, b.y0), min(a.y1, b.y1)
            if high > low and 0 < max(b.x0 - a.x1, a.x0 - b.x1) < space:
                x0, x1 = (a.x1, b.x0) if b.x0 > a.x1 else (b.x1, a.x0)
                bridge = Rect(x0, low, x1, high)
            low, high = max(a.x0, b.x0), min(a.x1, b.x1)
            if high > low and 0 < max(b.y0 - a.y1, a.y0 - b.y1) < space:
                y0, y1 = (a.y1, b.y0) if b.y0 > a.y1 else (b.y1, a.y0)
                bridge = Rect(low, y0, high, y1)
            if bridge is not None:
                joins[shape.layer, bridge] = Footprint(
                    "$matched_join",
                    shape.layer,
                    shape.net,
                    Expr("$zero", bridge.x0),
                    Expr("$zero", bridge.y0),
                    Expr("$zero", bridge.x1),
                    Expr("$zero", bridge.y1),
                    frozenset(),
                )
    return [joins[key] for key in sorted(joins)]


def _halfway(
    tech: Tech, rect: Rect, sharing: Sequence[Rect], size: int, space: int
) -> cut_room.Range | None:
    """Where the corners of the cuts of a contact's via whose one cut is
    `rect` may stand, on its side of the line halfway between it and each
    of `sharing`, the one cuts of the contacts' vias that share its shapes,
    along the axis on which they stand further apart (x where equal), less
    half the layer's `space`, so that two vias' cuts keep it across the
    line; rounded away from the line to the grid. None without `sharing`."""
    if not sharing:
        return None
    # Far beyond any layout, on the grid, as `cut_room.places` asks.
    big = tech.snap_down(1 << 60)
    x0, y0, x1, y1 = -big, -big, big, big
    for o in sharing:
        dx = abs(o.x0 + o.x1 - rect.x0 - rect.x1)
        dy = abs(o.y0 + o.y1 - rect.y0 - rect.y1)
        if dx >= dy:
            # Four times the line, from the two cuts' edges.
            line = rect.x0 + rect.x1 + o.x0 + o.x1
            if o.x0 > rect.x0:
                x1 = min(x1, tech.snap_down((line - 2 * space) // 4) - size)
            else:
                x0 = max(x0, tech.snap_up(-((-line - 2 * space) // 4)))
        else:
            line = rect.y0 + rect.y1 + o.y0 + o.y1
            if o.y0 > rect.y0:
                y1 = min(y1, tech.snap_down((line - 2 * space) // 4) - size)
            else:
                y0 = max(y0, tech.snap_up(-((-line - 2 * space) // 4)))
    return x0, y0, x1, y1


def _sides_and_ends(tech: Tech, layer: str, cut: str) -> tuple[int, int]:
    """How far ``layer`` must enclose ``cut``, on its sides and its ends."""
    enclosure = tech.enclosure(layer, cut)
    return enclosure.sides, enclosure.ends


def _static_width(f: Footprint) -> int:
    """A footprint's narrowest extent that the solve doesn't move: a wire's
    width (its length is free), a pad's size. 0 if it has none."""
    sizes = [
        high.offset - low.offset
        for low, high in ((f.x0, f.x1), (f.y0, f.y1))
        if low.variable == high.variable
    ]
    return min(sizes, default=0)


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"
