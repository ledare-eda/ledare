"""An open choice, the pads' sides: the pads that a room brings near
another shape, and the side of it that each stands on, a choice of the
solve's."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import NamedTuple

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.lowering import spacings
from ic.ledare.layout.routing.lowering.constraints import Constraints, Difference
from ic.ledare.layout.routing.lowering.placing import (
    Expr,
    Footprint,
    at,
    static_width,
    wide_space,
)
from ic.ledare.layout.routing.lowering.proofs import proven
from ic.ledare.layout.routing.lowering.results import Clusters
from ic.ledare.layout.routing.lowering.spacings import SpacesAsked
from ic.ledare.layout.spacing import layer_space
from ic.ledare.layout.tech import Tech


@dataclass(frozen=True)
class NearPair:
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


def _nearest(constraints: Constraints, low: Expr, high: Expr) -> float:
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


class _Pad(NamedTuple):
    """A pad of a via whose cuts the solve chooses, as `near_sides` reads
    it: the ways of its cuts that make it larger than its one cut, each
    with its box about the via's point; the pad at its largest; the layers
    that the rules keep a space from it on; each way's pad about the via's
    point; and what the proof takes the rails to hold where that way is
    taken."""

    larger: dict[str, Rect]
    big: Footprint
    layers: list[str]
    way_pads: dict[str, Footprint]
    way_held: dict[str, dict[str, tuple[str, str]]]


def _pad_ways(
    tech: Tech,
    p: Footprint,
    ways: Mapping[str, Mapping[str | None, Sequence[Shape]]],
    largest: Mapping[int, Footprint],
    by_layer: Mapping[str, Sequence[Footprint]],
    holding: tuple[Mapping[str, tuple[str, str]], Mapping[str, tuple[str, str, int]]],
) -> _Pad | None:
    """``p``, a pad of a via whose cuts the solve chooses, as `near_sides`
    reads it (`_Pad`); None where no way makes it larger than its one
    cut."""
    one = Rect.bounding(s.rect for s in ways[p.owner][None] if s.layer == p.layer)
    larger = {
        way: Rect.bounding(s.rect for s in pads if s.layer == p.layer)
        for way, pads in ways[p.owner].items()
        if way is not None
    }
    larger = {way: box for way, box in larger.items() if box != one}
    if not larger:
        return None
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
        way: at(p.owner, p.owner, Shape(p.layer, box, p.net), p.joins)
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
    return _Pad(larger, big, layers, way_pads, way_held)


def near_sides(
    tech: Tech,
    constraints: Constraints,
    footprints: Sequence[Footprint],
    base: Sequence[tuple[Footprint, Shape]],
    ways: Mapping[str, Mapping[str | None, Sequence[Shape]]],
    spaced: SpacesAsked,
    clustered: Clusters,
    one_conductor: Callable[..., bool],
    holding: tuple[Mapping[str, tuple[str, str]], Mapping[str, tuple[str, str, int]]],
) -> list[NearPair]:
    """The pads of the vias whose cuts the solve chooses, each with the
    ways of its cuts (``ways``, by via, its pads one cut and two along
    either axis) that make it larger than its one cut's, and the shapes
    that they come near: of every footprint and every shape drawn before
    the routing (``base``, moving with its row, each with its joints,
    `native_joints`), those of another net, or
    of the via's own that the proof doesn't take as one conductor with it,
    on a layer that the rules keep a space from the pad's, which no
    relation proves apart from the pad at its largest, and which the pad
    would come within the space of where the single-cut pass placed
    them, each at its largest, by the differences, which bound how near
    they may stand wherever the solve places them: the separation proof
    would otherwise lack them apart, which the solve doesn't see. Each
    way that makes the pad larger and that the proof doesn't take as one
    conductor with the shape, a pad that a wire continuing a rail covers
    being the rail's metal while it stays within the wire (`holding`),
    takes a side of it, which the solve chooses where the way is taken
    (`choose_cuts`), by the graph's order where it is taken."""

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
            largest[id(f)] = at(f.owner, f.owner, Shape(f.layer, box, f.net), f.joins)
    found: list[NearPair] = []
    for p in footprints:
        if p.owner not in ways:
            continue
        pad = _pad_ways(tech, p, ways, largest, by_layer, holding)
        if pad is None:
            continue
        for layer in pad.layers:
            for q in by_layer.get(layer, ()):
                near = _near_pair(
                    tech,
                    constraints,
                    p,
                    q,
                    pad,
                    drawn_before,
                    largest,
                    spaced,
                    clustered,
                    one_conductor,
                )
                if near is not None:
                    found.append(near)
    return found


def _near_pair(
    tech: Tech,
    constraints: Constraints,
    p: Footprint,
    q: Footprint,
    pad: _Pad,
    drawn_before: Mapping[int, Shape],
    largest: Mapping[int, Footprint],
    spaced: SpacesAsked,
    clustered: Clusters,
    one_conductor: Callable[..., bool],
) -> NearPair | None:
    """``p``'s pad near ``q`` (`near_sides`), with the ways that bring it
    within the rules' space of ``q`` wherever the differences let the two
    stand and the sides of ``q`` that it may stand on; None where the proof
    takes them as one conductor, the rules keep no space between them, a
    relation proves them apart, or no way brings the pad near. ``q``'s
    width for its wide metal's space is refused past the 64 bits in which
    the rules take it."""
    larger, big, way_pads, way_held = pad.larger, pad.big, pad.way_pads, pad.way_held
    apart = set(larger)
    # A shape drawn before the routing of another net is kept from every
    # way; one of the pad's net, as a routed shape, from the ways that the
    # proof doesn't take as one conductor with it (`native_joints`).
    if id(q) not in drawn_before or q.net == p.net:
        apart = {
            way
            for way in larger
            if not one_conductor(way_pads[way], q, held=way_held[way])
        }
        if not apart:
            return None
    gap = layer_space(tech, p.layer, q.layer)
    if p.layer == q.layer and tech.is_conductor(p.layer):
        # The rules take a width in 64 bits: refused past them, before they
        # take it.
        what = f"{p.owner}'s pads near {q.owner} ({q.layer}, {q.net})"
        gap = max(gap, wide_space(tech, q.layer, static_width(q), what))
    least = spacings.least(spaced, p, q)
    if least is not None and least.distance > gap:
        gap = least.distance
    if id(q) in drawn_before:
        gap = max(gap, clustered.before_gap(p, q, ((p.owner, p.layer),)))
    else:
        gap = max(gap, clustered.gap(p, q, ((p.owner, p.layer),)))
    if not gap:
        return None
    if any(
        proven(constraints, upper, lower, gap, metric=False)
        for upper, lower in (
            (q.x0, big.x1),
            (big.x0, q.x1),
            (q.y0, big.y1),
            (big.y0, q.y1),
        )
    ):
        return None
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
            _nearest(constraints, pad_low, other_high) < gap
            and _nearest(constraints, other_low, pad_high) < gap
            for pad_low, pad_high, other_low, other_high in (
                (way_pads[way].x0, way_pads[way].x1, other.x0, other.x1),
                (way_pads[way].y0, way_pads[way].y1, other.y0, other.y1),
            )
        )
    )
    if not close:
        return None
    why = (
        f"{p.owner}: its pads two cuts apart from {q.owner} "
        f"({q.layer}, {q.net}) on one side"
    )
    return NearPair(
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


def side_choice(
    constraints: Constraints, name: str, pair: NearPair, big: int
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
