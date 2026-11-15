"""A technique, the spacings: what a spacing asks between two nets' shapes
on a layer, the layout's drawn space between them, and the spacings as
statements for `finish` to check."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing.graph import Graph, Spacing, Via
from ic.ledare.layout.routing.lowering.constraints import in_64_bits
from ic.ledare.layout.routing.lowering.placing import Footprint
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.statements import (
    LeastSpaces,
    Spaced,
    least_spacing,
    routed_spacing_problem,
    spaced,
    spacing_problem,
)
from ic.ledare.layout.tech import Tech


@dataclass(frozen=True)
class _Least:
    """The distance that a spacing asks between two nets' shapes on a
    layer, and the spacing, as a reason names it."""

    distance: int
    by: str


# By the two nets and the layer.
SpacesAsked = Mapping[tuple[frozenset[str], str], _Least]


class Asked(dict[tuple[frozenset[str], str], _Least]):
    """What spacings ask between two nets on a metal (`spaces_asked`), and the
    space at which the layout draws any two nets' metal apart, its drawn
    space by metal (`drawn`, `Tech.relaxed_space`), where no `least_spaces`
    statement (`least`) lets them stand at the least."""

    def __init__(self) -> None:
        super().__init__()
        self.drawn: dict[str, int] = {}
        self.least: tuple[LeastSpaces, ...] = ()
        # What `least` finds between two nets on a layer: the proof asks it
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


def spaces_asked(
    tech: Tech, spacings: Sequence[Spacing], statements: Sequence[LeastSpaces] = ()
) -> Asked:
    """What ``spacings`` ask, by the two nets and the metal (m2 and up): the
    largest distance that any of them asks there; and the layout's drawn
    space between any two nets on each metal, Ledare's relaxed space
    (`Tech.relaxed_space`) on a PDK that gives the figure, but where a
    `least_spaces` statement (`statements`) lets them stand at the least.
    A LayoutError where a spacing's ``times`` its layer's least spacing,
    rounded up to the grid, passes the 64 bits of a layout's lengths, the
    first spacing and metal that does: the distance that the rules snap, and
    that a message holds, is of 64 bits; and before, where the rules would
    compute a metal's drawn space past them (`_relaxed_held`)."""
    found = Asked()
    found.least = tuple(statements)
    for layer in tech.metals:
        _relaxed_held(tech, layer)
        relaxed = tech.relaxed_space(layer)
        if relaxed is not None:
            found.drawn[layer] = relaxed
    for spacing in spacings:
        by = spacing.label or f"spacing {spacing.name}"
        for layer in tech.metals[1:]:
            space = tech.space(layer)
            if spacing.times * space > (2**63 - 1) // tech.grid * tech.grid:
                raise LayoutError(
                    f"spacing {spacing.name}: times={spacing.times!r} times "
                    f"{layer}'s least spacing, {space / 1000:g} um, is past the "
                    "64 bits of a layout's lengths"
                )
            least = _Least(least_spacing(tech, layer, spacing.times), by)
            for a in spacing.a:
                for b in spacing.b:
                    key = (frozenset((a, b)), layer)
                    if key not in found or found[key].distance < least.distance:
                        found[key] = least
    return found


def _relaxed_held(tech: Tech, layer: str) -> None:
    """Refuse a metal ``layer`` whose drawn space, its least spacing
    increased by the descriptor's `relaxed_space_percent` of it, the
    increase rounded up to the grid (`Tech.relaxed_space`), the rules would
    compute past the 64 bits of a layout's lengths, where they raised
    OverflowError, before they compute it, under exactly their condition:
    the percent's hundredths of the space, with the 99 that rounds them
    up, the increase on the grid or the sum past 64 bits, a request's
    descriptor that the decoding takes (decisions/authored_routing.md,
    "The lowering's requests and its results ... are messages ..."). The
    rules' own error where they give the metal no space, as they raise it
    first."""
    if not tech.rules.HasField("relaxed_space_percent"):
        return
    space, percent = tech.space(layer), tech.rules.relaxed_space_percent
    hundredths = space * percent
    increase = -(-((hundredths + 99) // 100) // tech.grid) * tech.grid
    if not all(
        in_64_bits(v) for v in (hundredths, hundredths + 99, increase, space + increase)
    ):
        raise LayoutError(
            f"{layer}'s least spacing, {space / 1000:g} um, relaxed by {percent}% "
            "to Ledare's drawn space, is past the 64 bits of a layout's lengths"
        )


def least(spaced: SpacesAsked, a: Footprint, b: Footprint) -> _Least | None:
    """What a spacing asks between two shapes: on one layer, of the nets it
    keeps apart; or, where that is less, the layout's drawn space between
    two nets (`Asked.drawn`)."""
    if a.layer != b.layer:
        return None
    return _between(spaced, a.layer, a.net, b.net)


def asked(spaced: SpacesAsked | None, layer: str, a: str, b: str) -> int:
    """How far apart `least` keeps nets ``a``'s and ``b``'s shapes on
    ``layer``, 0 where it asks nothing: for shapes that the lowering draws
    after its proof, as the matched vias' metal (`cuts.contact_cuts`)."""
    found = _between(spaced or {}, layer, a, b)
    return 0 if found is None else found.distance


def _between(spaced: SpacesAsked, layer: str, a: str, b: str) -> _Least | None:
    """What `least` finds between nets ``a`` and ``b`` on ``layer``."""
    if not isinstance(spaced, Asked):
        return spaced.get((frozenset((a, b)), layer)) if spaced else None
    key = (layer, a, b)
    if key in spaced.found:
        least = spaced.found[key]
    else:
        least = spaced.found[key] = _asked(spaced, layer, a, b)
    return least


def _asked(spaced: Asked, layer: str, a: str, b: str) -> _Least | None:
    """What `least` finds between nets `a` and `b` on `layer`: what a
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


def check_spacings(
    request: Request,
    graph: Graph,
    nets: Mapping[str, str],
    pins: Mapping[str, Shape],
    drawn: Sequence[Shape],
    *,
    tech: Tech,
) -> list[Spaced]:
    """The spacings as statements for ``finish`` to check (``Spaced``),
    once refused where one can't mean anything: without a unique name, as
    written wrongly (``spacing_problem``), naming a net that neither the
    graph nor the pins nor what is drawn before it has, whose two sets of
    nets have no shapes on one metal from m2 up, in the graph or drawn
    before it, which it would keep apart, or of a net from the shield that
    the layout states for it."""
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
        wrong = routed_spacing_problem(
            request.circuit.name, request.placed.frozen, request.stated, statement
        )
        if wrong:
            raise LayoutError(f"spacing {spacing.name}: {wrong}")
        statements.append(statement)
    return statements
