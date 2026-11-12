"""An open choice, the pads' sides: the pads that a room brings near
another shape, and the side of it that each stands on, a choice of the
solve's."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.lowering import spacings
from ic.ledare.layout.routing.lowering.constraints import Constraints, Difference
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint, at, static_width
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
    being the rail's metal while it stays within the wire (`holding`),
    takes a side of it, which the solve chooses where the way is taken
    (`choose_cuts`), by the graph's order where it is taken."""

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
            largest[id(f)] = at(f.owner, f.owner, Shape(f.layer, box, f.net), f.joins)
    found: list[NearPair] = []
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
                    gap = max(gap, tech.wide_space(q.layer, static_width(q)))
                least = spacings.least(spaced, p, q)
                if least is not None and least.distance > gap:
                    gap = least.distance
                gap = max(gap, clustered.gap(p, q, ((p.owner, p.layer),)))
                if not gap:
                    continue
                if any(
                    proven(constraints, upper, lower, gap, metric=False)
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
                    NearPair(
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
