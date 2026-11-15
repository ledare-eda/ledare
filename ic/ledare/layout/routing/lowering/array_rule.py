"""The arrays' rule in the one solve (decisions/authored_routing.md, "Where
the lowering's cuts make a cluster ..."): the pairs of vias that it holds
apart, selected in the discovery problem, and the check of the drawn cuts
that the PDK's decks would read as an array.

It compares the distance between two cuts with a space by their squares,
whole numbers (`Rect.squared_distance`, against the space's): exactly, and
as the float distance, a root, did for every distance and space below
2^25 nm; past that, where no layout reaches, the float's comparison can
differ (proposals/lowering_in_rust.md, "Exactness")."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import replace
from functools import reduce
from itertools import combinations, product
from math import gcd
from typing import NamedTuple

import numpy as np
from scipy import ndimage

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph
from ic.ledare.layout.routing.lowering.constraints import Constraints, in_64_bits
from ic.ledare.layout.routing.lowering.graph_rows import OrderSpaces, order_differences
from ic.ledare.layout.routing.lowering.metric import Fault
from ic.ledare.layout.routing.lowering.placing import (
    Expr,
    Footprint,
    rounded_root,
    um,
)
from ic.ledare.layout.routing.lowering.proofs import separated
from ic.ledare.layout.routing.lowering.results import Before, Clusters, CutChoice
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk_pb2


def _cut_gaps(a: Rect, b: Rect) -> tuple[int, int]:
    """How far apart two cuts are along x and along y: negative along an
    axis where they overlap, so that they face each other across the
    other."""
    return (max(b.x0 - a.x1, a.x0 - b.x1), max(b.y0 - a.y1, a.y0 - b.y1))


class _Closing(NamedTuple):
    """Cuts closed as the decks close them (`_closing`): the clusters,
    numbered from 1 on the grid's squares, 0 where none is; each cut's
    cluster, numbered from 0; the grid's origin and its step."""

    labels: np.ndarray
    of: list[int]
    x0: int
    y0: int
    step: int

    def squares(self, r: Rect) -> tuple[slice, slice]:
        """The grid's squares that ``r`` covers."""
        return (
            slice((r.x0 - self.x0) // self.step, (r.x1 - self.x0) // self.step),
            slice((r.y0 - self.y0) // self.step, (r.y1 - self.y0) // self.step),
        )


# The most squares that a closing's raster takes (`_closing`), as its size
# follows the arrays' reach against the grid that the cuts share, not the
# cuts' count (decisions/authored_routing.md, "The lowering's requests and
# its results ... are messages ..."): about 233 times the most that the
# full recording's requests ask for, 2,072 by 2,072 squares of 5 nm, where
# the soundness test's reading (`unspaced_arrays`) reads a drawing's cuts;
# the lowering's own reading (`_read`) asks for 1,226 by 684 at the most.
_MOST_SQUARES = 10**9


def _closing(layer: str, rects: Sequence[Rect], half: int, *lengths: int) -> _Closing:
    """``rects``, cuts of ``layer``, grown by ``half`` each way, merged and
    shrunk back by as much: a morphological closing, computed on the grid
    that their coordinates, ``half`` and ``lengths`` share, where a cut is
    joined to another across a gap of at most twice ``half`` that they face,
    or through what other cuts' grown squares fill between them, but not
    where their grown squares meet only at a corner. Refused where the
    raster would have more than `_MOST_SQUARES` squares, before it is
    built, and then where ``half`` is below 0, as an array's reach below 0
    halves to, where NumPy raised (a raster of fewer than no squares, a
    filter of no size)."""
    x0 = min(r.x0 for r in rects) - 2 * half
    y0 = min(r.y0 for r in rects) - 2 * half
    step = reduce(
        gcd,
        (v for r in rects for v in (r.x0 - x0, r.y0 - y0, r.x1 - x0, r.y1 - y0)),
        reduce(gcd, lengths, half),
    )
    width = (max(r.x1 for r in rects) + 2 * half - x0) // step
    height = (max(r.y1 for r in rects) + 2 * half - y0) // step
    _squares_held(layer, len(rects), half, step, width, height)
    if half < 0:
        # Where NumPy would raise: its raster of fewer than no squares along
        # x or y (ValueError), else its filter of no size (RuntimeError),
        # each only of a half below 0, a request's descriptor that the
        # decoding takes.
        raise LayoutError(
            f"{layer}: {len(rects)} cuts closed by half the arrays' reach, {half} "
            "nm, below 0, by which the arrays' rule's raster can't grow them"
        )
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
    of = [int(labels[(r.x0 - x0) // step, (r.y0 - y0) // step]) - 1 for r in rects]
    return _Closing(labels, of, x0, y0, step)


def _squares_held(
    layer: str, cuts: int, half: int, step: int, width: int, height: int
) -> None:
    """Refuse a closing of ``cuts`` cuts of ``layer`` by ``half`` whose
    raster, ``width`` by ``height`` squares of ``step``, has more than
    `_MOST_SQUARES` squares, before it is built."""
    if width * height > _MOST_SQUARES:
        raise LayoutError(
            f"{layer}: {cuts} cuts closed by half the arrays' reach, {half} nm, "
            f"on a grid of {step} nm: {width} by {height} squares, past the "
            f"{_MOST_SQUARES} that the arrays' rule's raster takes"
        )


def _closed(layer: str, rects: Sequence[Rect], half: int) -> list[int]:
    """Which of the clusters that growing ``rects``, cuts of ``layer``, by
    ``half`` each way, merging them and shrinking them back by as much makes
    each of them stands in, numbered from 0 (`_closing`), refused as it
    refuses."""
    return _closing(layer, rects, half).of


def _arrayed(tech: Tech, layer: str) -> bool:
    """Whether ``layer`` is a cut layer whose array the descriptor
    describes (`Cut.array_reach_nm`), but contacts: the rows keep their own
    arrays, and a guard ring's column its contacts from them
    (rows/rings.rs)."""
    return (
        tech.is_cut(layer)
        and layer != "contact"
        and bool(tech.cut(layer).array_reach_nm)
    )


def _within(rects: Sequence[Rect], cut: pdk_pb2.Cut) -> list[tuple[int, int]]:
    """The pairs of ``rects``, cuts of ``cut``'s layer, by their places, that
    stand at most its array's reach apart either way, each pair once, the
    lower place first. Refused where a reach below 0 cancels the cuts'
    size, as the cells would be 0 nm across, before it divides by them,
    where it divided by zero, a request's descriptor that the decoding
    takes."""
    reach = cut.array_reach_nm
    # Cuts at most the reach apart stand in neighbouring cells.
    cell = reach + cut.size_nm
    if rects and cell == 0:
        raise LayoutError(
            f"{cut.name}: cuts {cut.size_nm} nm wide with the arrays' reach {reach} "
            "nm, which leave the cells in which the arrays' rule finds cuts within "
            "the reach 0 nm across"
        )
    cells: dict[tuple[int, int], list[int]] = defaultdict(list)
    for i, r in enumerate(rects):
        cells[(r.x0 // cell, r.y0 // cell)].append(i)
    pairs: list[tuple[int, int]] = []
    for (cx, cy), members in cells.items():
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                for j in cells.get((cx + dx, cy + dy), ()):
                    for i in members:
                        if i < j and max(_cut_gaps(rects[i], rects[j])) <= reach:
                            pairs.append((i, j))
    return pairs


def _groups(rects: Sequence[Rect], cut: pdk_pb2.Cut) -> list[list[int]]:
    """``rects``, cuts of ``cut``'s layer drawn before the lowering, by
    their places, in the groups that stand at most its array's reach apart
    either way, transitively, as the decks join cuts before they read an
    array: each group in the order of its places, the groups in the order
    of their first's rectangle."""
    parent = list(range(len(rects)))

    def root(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, j in _within(rects, cut):
        parent[root(i)] = root(j)
    groups: dict[int, list[int]] = defaultdict(list)
    for i in range(len(rects)):
        groups[root(i)].append(i)
    return sorted(groups.values(), key=lambda g: min(rects[i] for i in g))


def _crowded(rects: Sequence[Rect], cut: pdk_pb2.Cut) -> bool:
    """Whether two of ``rects``, cuts of ``cut``'s layer, stand nearer than
    its array's space corner to corner."""
    return any(
        rects[i].squared_distance(rects[j]) < cut.array_space_nm**2
        for i, j in _within(rects, cut)
    )


def _named_before(tech: Tech, before: Sequence[Shape]) -> list[tuple[str, Shape]]:
    """Each of ``before``, cuts drawn before the lowering on a layer whose
    array the descriptor describes, named for its group there (`_groups`):
    for where the group's first cut stands, which no other group's does."""
    by: dict[str, list[Shape]] = defaultdict(list)
    for shape in before:
        if _arrayed(tech, shape.layer):
            by[shape.layer].append(shape)
    named: list[tuple[str, Shape]] = []
    for layer, shapes in sorted(by.items()):
        rects = [s.rect for s in shapes]
        for group in _groups(rects, tech.cut(layer)):
            first = min(rects[i] for i in group)
            name = f"the cuts drawn before at ({um(first.x0)}, {um(first.y0)}) um"
            named += [(name, shapes[i]) for i in group]
    return named


class _Read(NamedTuple):
    """One layer's cuts as the PDK's decks read them (`_read`): the pairs at
    most the reach apart either way, by their places; each cut's cluster,
    of those that such pairs join, transitively; and the clusters that hold
    an array, in which a pair nearer than the array's space breaks it."""

    pairs: list[tuple[int, int]]
    cluster: list[int]
    arrays: set[int]


def _read(rects: Sequence[Rect], cut: pdk_pb2.Cut) -> _Read:
    """``rects``, cuts of ``cut``'s layer, as the PDK's decks read them, from
    the descriptor (`Cut.array_reach_nm`): the clusters that growing them by
    half the reach, merging them and shrinking them back makes (`_closed`),
    as the decks make them; a cluster of as many cuts as an array of
    `array_cuts` both ways, at least `array_extent_nm` across both ways, an
    array; and every cut at most the reach from one of an array's, either
    way, transitively, held to the array's space, corner to corner."""
    n, reach, extent = cut.array_cuts, cut.array_reach_nm, cut.array_extent_nm
    near = list(range(len(rects)))

    def root(i: int) -> int:
        while near[i] != i:
            near[i] = near[near[i]]
            i = near[i]
        return i

    # The pairs at most the reach apart either way, which hold a cluster's
    # every closing cluster too.
    pairs = _within(rects, cut)
    for i, j in pairs:
        near[root(i)] = root(j)
    components: dict[int, list[int]] = defaultdict(list)
    for i in range(len(rects)):
        components[root(i)].append(i)
    arrays = set()
    for key, members in components.items():
        box = Rect.bounding(rects[i] for i in members)
        if len(members) < n * n or box.width < extent or box.height < extent:
            continue
        closed: dict[int, list[int]] = defaultdict(list)
        of = _closed(cut.name, [rects[i] for i in members], reach // 2)
        for i, c in zip(members, of):
            closed[c].append(i)
        for group in closed.values():
            inner = Rect.bounding(rects[i] for i in group)
            if len(group) >= n * n and min(inner.width, inner.height) >= extent:
                arrays.add(key)
    return _Read(pairs, [root(i) for i in range(len(rects))], arrays)


def _cluster_gaps(
    tech: Tech,
    cuts: Sequence[tuple[str, Shape]],
    before: Collection[str] = frozenset(),
) -> dict[tuple[str, frozenset[str]], int]:
    """The gaps that ``cuts``, each with its via's name, or for one drawn
    before the lowering its group's (``before``, `_named_before`), ask
    between vias where the descriptor says how the PDK's decks read cuts as
    one array (`Cut.array_reach_nm`): in each layer's array, as the decks
    read them (`_read`), where two cuts stand nearer than the array's
    space, each two of its vias whose cuts stand at most the reach apart
    either way ask a gap: the array's space where both keep it among their
    own cuts, so that they are one array at its space; else a grid step
    past the reach, which parts them. A group of cuts drawn before the
    lowering asks it of each via of the lowering's, as the lowering's vias
    do of each other, never of another group, which the lowering doesn't
    place. Contacts ask nothing (`_arrayed`)."""
    by: dict[str, list[tuple[str, Rect]]] = defaultdict(list)
    for owner, shape in cuts:
        if _arrayed(tech, shape.layer):
            by[shape.layer].append((owner, shape.rect))
    found: dict[tuple[str, frozenset[str]], int] = {}
    for layer, placed in by.items():
        cut = tech.cut(layer)
        space, reach = cut.array_space_nm, cut.array_reach_nm
        pairs, cluster, arrays = _read([r for _, r in placed], cut)
        under = {
            cluster[i]
            for i, j in pairs
            if cluster[i] in arrays
            and placed[i][1].squared_distance(placed[j][1]) < space * space
        }
        if not under:
            continue
        # The vias whose own cuts stand nearer than the array's space.
        tight = {
            placed[i][0]
            for i, j in pairs
            if placed[i][0] == placed[j][0]
            and placed[i][1].squared_distance(placed[j][1]) < space * space
        }
        for i, j in pairs:
            a, b = placed[i][0], placed[j][0]
            if cluster[i] not in under or a == b or (a in before and b in before):
                continue
            need = reach + tech.grid if a in tight or b in tight else space
            pair = (layer, frozenset((a, b)))
            found[pair] = max(found.get(pair, 0), need)
    return found


def _narrow(cluster: np.ndarray, width: int) -> bool:
    """Whether ``cluster``, a closed cluster's squares on its grid, has a
    part narrower than ``width`` squares as a width check with projection
    limits reads one: two of its edges, on either side of its inside,
    nearer than ``width`` and facing each other along ``width`` or more."""
    for mask in (cluster, cluster.T):
        filled = np.pad(mask.astype(bool), ((0, 0), (1, 1)))
        # Along each line of squares, where the inside starts and ends.
        starts: list[tuple[int, int, int]] = []
        ends: list[tuple[int, int, int]] = []
        for edges, sign in ((starts, 1), (ends, -1)):
            rising = (
                filled[:, 1:] & ~filled[:, :-1]
                if sign == 1
                else (filled[:, :-1] & ~filled[:, 1:])
            )
            for at in range(rising.shape[1]):
                line = np.flatnonzero(np.diff(np.pad(rising[:, at], 1).astype(np.int8)))
                edges += [(at, a, b) for a, b in zip(line[::2], line[1::2])]
        for low, a0, a1 in starts:
            for high, b0, b1 in ends:
                if 0 < high - low < width and min(a1, b1) - max(a0, b0) >= width:
                    return True
    return False


def _decks(tech: Tech, rects: Sequence[Rect], cut: pdk_pb2.Cut) -> set[tuple[int, int]]:
    """The pairs of ``rects``, cuts of ``cut``'s layer, by their places,
    that the PDK's decks read in an array under its space, the two decks
    that Ledare runs together, not the lowering's stricter reading
    (`_read`): of the clusters that the closing makes (`_closing`), those
    of `array_cuts` squared cuts or more, at least `array_extent_nm` across
    both ways; of those, a cluster without a part narrower than
    `array_narrow_nm` along as much of it (`_narrow`) whole, whose cuts and
    every cut within the reach of them, transitively, are held, and one
    with such a part held only in its cores, what a square a grid step
    under `array_extent_nm` across keeps of it; and each two held cuts
    nearer than the array's space, one of them of a whole cluster or a
    core (decisions/authored_routing.md, "Where the lowering's cuts make a
    cluster ...")."""
    n, space, reach = cut.array_cuts, cut.array_space_nm, cut.array_reach_nm
    extent, narrow = cut.array_extent_nm, cut.array_narrow_nm or cut.array_extent_nm
    core = extent // 2 - tech.grid
    near = list(range(len(rects)))

    def root(i: int) -> int:
        while near[i] != i:
            near[i] = near[near[i]]
            i = near[i]
        return i

    pairs = _within(rects, cut)
    for i, j in pairs:
        near[root(i)] = root(j)
    components: dict[int, list[int]] = defaultdict(list)
    for i in range(len(rects)):
        components[root(i)].append(i)
    held: set[int] = set()
    arrayed: set[int] = set()
    for members in components.values():
        box = Rect.bounding(rects[i] for i in members)
        if len(members) < n * n or min(box.width, box.height) < extent:
            continue
        closing = _closing(
            cut.name, [rects[i] for i in members], reach // 2, core, narrow
        )
        clusters: dict[int, list[int]] = defaultdict(list)
        for k, c in enumerate(closing.of):
            clusters[c].append(members[k])
        whole = False
        for c, cuts in clusters.items():
            box = Rect.bounding(rects[i] for i in cuts)
            if len(cuts) < n * n or min(box.width, box.height) < extent:
                continue
            mask = closing.labels == c + 1
            if not _narrow(mask, narrow // closing.step):
                whole = True
                arrayed |= set(cuts)
                continue
            k = core // closing.step
            kept = mask.astype(np.uint8)
            for function in (ndimage.minimum_filter1d, ndimage.maximum_filter1d):
                for axis in (0, 1):
                    kept = function(kept, 2 * k + 1, axis=axis, mode="constant")
            arrayed |= {i for i in members if kept[closing.squares(rects[i])].any()}
        held |= set(members) if whole else arrayed & set(members)
    return {
        (i, j)
        for i, j in pairs
        if i in held
        and j in held
        and (i in arrayed or j in arrayed)
        and rects[i].squared_distance(rects[j]) < space * space
    }


def unspaced_arrays(
    tech: Tech, cuts: Sequence[Shape], before: Sequence[Shape]
) -> list[str]:
    """Where the PDK's decks would read ``cuts``, with those drawn
    ``before`` them, as an array under its space, as they read it
    (`_decks`): each layer's two cuts that they hold nearer than its space
    that ``before`` alone don't make so, of which ``cuts`` hold one or
    more, or whose array ``cuts`` complete, with how far apart they stand.
    A routing lowering's cuts make none, as its arrays' rule holds, which
    reads them more strictly (decisions/authored_routing.md, "Where the
    lowering's cuts make a cluster ..."), and the soundness test reads in
    each lowering, as `finish` doesn't."""
    problems: list[str] = []
    for layer in sorted({s.layer for s in cuts if _arrayed(tech, s.layer)}):
        cut = tech.cut(layer)
        old = [s.rect for s in before if s.layer == layer]
        rects = [*old, *(s.rect for s in cuts if s.layer == layer)]

        def under(rects: Sequence[Rect]) -> set[tuple[Rect, Rect]]:
            return {(rects[i], rects[j]) for i, j in _decks(tech, rects, cut)}

        for a, b in sorted(under(rects) - under(old)):
            problems.append(
                f"{layer}: {a} and {b} stand {um(rounded_root(a.squared_distance(b)))} um "
                f"apart in an array that {tech.name}'s decks read, under its "
                f"space of {um(cut.array_space_nm)} um"
            )
    return problems


def _array_rule(
    tech: Tech,
    constraints: Constraints,
    footprints: Sequence[Footprint],
    before: Sequence[tuple[Footprint, Shape]] = (),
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
    statement changes the pairs. The cuts drawn before the routing
    (``before``, each where it moves with its row and its frame, with its
    shape) take part as vias of their own, each group that stands at most
    the reach apart (`_groups`) one, at its place: the rule holds a via of
    the routing's apart from those that it would hold apart from such a
    via, by the placed objects that hold them (`Clusters.before`), and
    holds no two of them apart, as the lowering places neither."""
    by: dict[str, dict[str, list[Footprint]]] = defaultdict(lambda: defaultdict(list))
    for f in footprints:
        if _arrayed(tech, f.layer):
            by[f.layer][f.owner].append(f)
    earlier: dict[str, list[tuple[Footprint, Shape]]] = defaultdict(list)
    for f, shape in before:
        if _arrayed(tech, shape.layer):
            earlier[shape.layer].append((f, shape))
    pairs: set[tuple[str, frozenset[str]]] = set()
    gaps: dict[str, tuple[int, int]] = {}
    tight: set[tuple[str, str]] = set()
    held: dict[tuple[str, str], Before] = {}
    for layer, routed in by.items():
        cut = tech.cut(layer)
        gaps[layer] = (cut.array_space_nm, cut.array_reach_nm + tech.grid)
        tight |= {
            (v, layer) for v, fs in routed.items() if _tight(fs, cut.array_space_nm)
        }
        vias: dict[str, Sequence[Footprint]] = dict(routed)
        groups: dict[str, list[tuple[Footprint, Shape]]] = {}
        # Each group of one row's and one frame's, as they move.
        moving: dict[tuple[str, str], list[tuple[Footprint, Shape]]] = defaultdict(list)
        for f, shape in earlier.get(layer, ()):
            moving[(f.x0.variable, f.y0.variable)].append((f, shape))
        for members in moving.values():
            for group in _groups([shape.rect for _, shape in members], cut):
                name = f"$before:{len(groups)}"
                groups[name] = [members[i] for i in group]
                vias[name] = [f for f, _ in groups[name]]
        # A group is an array where its own cuts make one as the decks
        # count them, not by its rows and columns, as a via's grid is.
        arrays = {
            name
            for name, members in groups.items()
            if _read([shape.rect for _, shape in members], cut).arrays
        }
        # The pairs in a stated order, by their vias sorted: `held`, the
        # rule's `before`, keeps the order in which it first holds each via.
        near = _arrays_near(tech, constraints, vias, cut, groups, arrays)
        for pair in sorted(near, key=sorted):
            ours = sorted(v for v in pair if v not in groups)
            if len(ours) == 2:
                pairs.add((layer, pair))
            elif len(ours) == 1:
                (group,) = pair - {ours[0]}
                key = (ours[0], layer)
                had = held.get(key, Before(frozenset(), False))
                held[key] = Before(
                    had.holders | {f.owner for f, _ in groups[group]},
                    had.crowded
                    or _crowded([shape.rect for _, shape in groups[group]], cut),
                )
    return Clusters(frozenset(pairs), gaps, frozenset(tight), held)


def selected(
    constraints: Constraints,
    graph: Graph,
    spaces: OrderSpaces,
    held: Collection[SpatialOrder],
    footprints: Sequence[Footprint],
    choices: Sequence[CutChoice],
    before: Sequence[tuple[Footprint, Shape]] = (),
) -> tuple[OrderSpaces, Clusters]:
    """``spaces`` with the vias that the arrays' rule holds apart
    (`_array_rule`), of each other and of the cuts drawn ``before`` the
    routing, selected in the discovery problem, which ``constraints`` hold
    now (decisions/authored_routing.md, "The lowering's input, the IR and
    the statements, ..."), held by the rooms of ``choices``
    (`Clusters.held`): the gaps that the rule holds, its result, aren't
    among them, so the graph's orders but ``held``'s that keep one of its
    vias' cuts apart from another's, or from a placed object, are stated
    again with them; and the rule's selection, before the rooms hold it,
    which the discovery reports (`results.Found`)."""
    clustered = _array_rule(spaces.tech, constraints, footprints, before)
    spaces = spaces._replace(clustered=clustered.held(choices))
    vias = {v for _, pair in clustered.pairs for v in pair}
    vias |= {v for v, _ in clustered.before}
    for i, order in enumerate(graph.orders):
        if order not in held and any(
            f.owner in vias for item in order.items for f in spaces.extents[item]
        ):
            for difference in order_differences(spaces, order, order.labelled(i)):
                constraints.add(*difference)
    return spaces, clustered


def gaps_held(clustered: Clusters) -> None:
    """Refuse a gap a grid step past a layer's arrays' reach that
    ``clustered``, a pass's selection, holds (`Clusters.gaps`) past the 64
    bits in which its message holds it (lowering.proto's `LayerGap`), a
    value derived from the request that the lowering doesn't take
    (decisions/authored_routing.md, "The lowering's requests and its results
    ... are messages ..."): where the pass's discovery holds it, which a
    decision and a drawing carry (`assembly._orders_opened`), after the
    orders that the rule holds are stated and those that the graph leaves
    open completed, whose differences the Constraints refuse past 64 bits
    first."""
    for layer, (_, past) in clustered.gaps.items():
        if not in_64_bits(past):
            raise LayoutError(
                f"the gap a grid step past the arrays' reach on {layer}: {past} nm, "
                "past the 64 bits in which its message holds it"
            )


def _tight(cuts: Sequence[Footprint], space: int) -> bool:
    """Whether a via's ``cuts`` on a layer, at its point, stand nearer than
    an array's ``space`` among themselves."""
    return any(
        _offsets(a).squared_distance(_offsets(b)) < space * space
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
    drawn: Collection[str] = frozenset(),
    drawn_arrays: Collection[str] = frozenset(),
) -> set[frozenset[str]]:
    """The pairs of ``vias``, each a via's cuts on one cut layer, that the
    arrays' rule holds there (`_array_rule`), those of ``drawn`` groups of
    cuts drawn before the routing, which stand where they are, an array
    those of ``drawn_arrays`` alone."""
    n, reach = cut.array_cuts, cut.array_reach_nm

    def extent(fs: Sequence[Footprint]) -> int:
        """How many cuts it has, across or up, the fewer."""
        across = {(f.x0.variable, f.x0.offset) for f in fs}
        up = {(f.y0.variable, f.y0.offset) for f in fs}
        return min(len(across), len(up))

    def box(v: str, fs: Sequence[Footprint]) -> Footprint:
        """Its cuts' box, a single cut's grown to two along either axis,
        as every room's, but of cuts drawn before the routing."""
        f = fs[0]
        grow = (cut.size_nm + cut.space_nm + 1) // 2 if len(fs) == 1 else 0
        if v in drawn:
            grow = 0
        return replace(
            f,
            x0=Expr(f.x0.variable, min(g.x0.offset for g in fs) - grow),
            y0=Expr(f.y0.variable, min(g.y0.offset for g in fs) - grow),
            x1=Expr(f.x1.variable, max(g.x1.offset for g in fs) + grow),
            y1=Expr(f.y1.variable, max(g.y1.offset for g in fs) + grow),
        )

    blocks = {v for v, fs in vias.items() if extent(fs) >= 2}
    arrays = {v for v in blocks if v not in drawn and extent(vias[v]) >= n}
    arrays |= set(drawn_arrays)
    boxes = {v: box(v, fs) for v, fs in vias.items()}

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
    """Raise a Fault, the lowering's own, of the drawn ``cuts``, each with
    its via's name, where the PDK's decks would read some of them, with
    those drawn ``before`` the lowering, as an array under its space
    (`_cluster_gaps`) and two of its vias, or one of its vias and a group of
    those drawn before (`_named_before`), stand nearer than the gap that the
    arrays' rule asks (decisions/authored_routing.md, "Where the lowering's
    cuts make a cluster ..."): the rule's selection before the solve didn't
    hold them, and the lowering never solves again for it."""
    named = _named_before(tech, before)
    asked = _cluster_gaps(tech, [*cuts, *named], {name for name, _ in named})
    by: dict[tuple[str, str], list[Rect]] = defaultdict(list)
    for owner, shape in [*cuts, *named]:
        by[(owner, shape.layer)].append(shape.rect)
    reach = {layer: tech.cut(layer).array_reach_nm for layer, _ in asked}
    unheld = sorted(
        (layer, sorted(pair), gap)
        for (layer, pair), gap in asked.items()
        if not all(
            r.squared_distance(q) >= gap * gap
            if gap <= reach[layer]
            else max(_cut_gaps(r, q)) >= gap
            for r, q in product(*(by[(v, layer)] for v in sorted(pair)))
        )
    )
    if unheld:
        raise Fault(
            f"{tech.name}'s decks would read the lowering's cuts as an array under "
            "its space, where the arrays' rule held no gap between the vias, a "
            f"fault of the lowering: {unheld}"
        )
