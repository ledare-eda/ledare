"""The tap rows that reach a transistor row (`reaching`), and the check,
once the rows are placed, that each transistor row is within the PDK's
latch-up distance of its taps (`check_distances`), by the module that the
sign-off check holds a finished cell to (ic/ledare/layout/taps/taps.py),
so that the rows draw their taps by the rule that the check holds them to.

The rows are bottom up, planned (`planning`) and drawn: a drawn row's kind
(`mos.Row.kind`) says whether it is in an n-well (`planning.in_well`), a
run of neighbouring rows in one shares it, as `stacking` draws it, and the
rows outside wells are all on the substrate. A tap row reaches a
transistor row if it is on the row's bulk net and no row between them is
in a well if the row isn't, or outside one if it is (SKY130's LU.2
measures the distance around wells).

Before the rows are placed, their bulk nets are checked: that they share
them as the substrate and the wells join them, and that a tap row reaches
every transistor row (`checking.native_problems`). Once the rows are
placed, native placement checks each transistor row by the sign-off
check's measure (`drawing`, `check_distances`): the furthest point of its
diffusion from the contacts of the nearest tap row that reaches it on
either side, alone or both together, around the wells that `stacking`
draws, within what the PDK's rules allow its devices at its space to an
n-well (`Tech.tap_distance`, which a PDK must give). And it says how far
apart the rows may move before a row isn't (`holds`), for a lowering that
widens the gaps between them, at each step of the limit that a wider space
to an n-well reaches, measured with every gap at its least (`limits`).
Errors start
with the row's source: the line of code that declared it, or, in the
tests, a picture's "line 4".
"""

from __future__ import annotations

import math
from collections.abc import Callable, Collection, Sequence
from dataclasses import dataclass
from functools import partial

from ic.ledare.layout.devices import mos
from ic.ledare.layout.rows import stacking
from ic.ledare.layout.rows.declarations import RowsError, located, tap_item
from ic.ledare.layout.rows.planning import MosRow, Row, TapRow, in_well
from ic.ledare.layout.taps import taps as distance
from ic.ledare.layout.tech import Tech


def reaching(
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    i: int,
    bulk: str,
    breaks: Collection[int] = (),
) -> list[int]:
    """The tap rows of `bulk` that reach transistor row `i`, by index, bottom
    up, in the rows as `placed`: in the same well, or outside wells as the
    row is, with no row of the other kind between them. `breaks` are the
    rows (by index, bottom up) below which a passive row stands, of
    resistors or of a capacitor, between them and the row before, outside
    wells, which ends a well."""
    well = in_well(placed[i].kind)
    found: list[int] = []
    for j, other in enumerate(rows):
        if not isinstance(other, TapRow) or other.net != bulk:
            continue
        between = placed[min(i, j) + 1 : max(i, j)]
        if any(in_well(p.kind) != well for p in between):
            continue
        if well and any(m in breaks for m in range(min(i, j) + 1, max(i, j) + 1)):
            continue
        found.append(j)
    return found


def drawing(tech: Tech, placed: Sequence[stacking.Stacked]) -> distance.Drawing:
    """What the tap distance reads of the rows as `placed`, bottom up, as
    native placement draws them: the n-wells that `stacking` draws over
    them, a passive row ending a well's run; the contacts of their tap
    rows; and their NMOS rows' diffusion, n-type outside the wells."""
    rows = [r for r in placed if isinstance(r, mos.Row)]
    return distance.Drawing(
        tuple(s.rect for s, _ in stacking.wells(tech, placed)),
        tuple(
            s.rect
            for r in rows
            if r.rail is not None
            for s in r.shapes
            if s.layer == "contact"
        ),
        tuple(r.active for r in rows if r.kind == "nmos"),
    )


@dataclass(frozen=True)
class Held:
    """How transistor row `row` (an index, bottom up) is held within its
    latch-up distance, `limit` (nm): `sides`, the nearest tap row that
    reaches it below it and above it, where there is one, each with how far
    its diffusion's furthest point is from that tap row's contacts alone
    (`alone`); and where there are two and neither holds it alone, how far
    its furthest point is from both together (`both`), and, where both hold
    it, the greatest sum of a point's distances to each (`summed`); else
    None. `actual` measures the nearest of all `sides` together regardless
    of the limit, for the row's description; it does not choose its hold."""

    row: int
    limit: int
    sides: tuple[int, ...]
    alone: tuple[distance.Furthest, ...]
    both: distance.Furthest | None
    summed: distance.Furthest | None
    actual: distance.Furthest

    @property
    def furthest(self) -> distance.Furthest:
        """How far its furthest point is from the tap rows that hold it."""
        nearest = min(self.alone, key=lambda f: f.distance)
        if self.both is not None and self.both.distance < nearest.distance:
            return self.both
        return nearest

    @property
    def holding(self) -> tuple[int, ...]:
        """The tap rows whose contacts `furthest` measures from: the
        nearer alone, or both together where neither holds it alone."""
        j = min(range(len(self.alone)), key=lambda k: self.alone[k].distance)
        if self.both is not None and self.both.distance < self.alone[j].distance:
            return self.sides
        return (self.sides[j],)


def check_distances(
    tech: Tech,
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    drawn: distance.Drawing,
    breaks: Collection[int] = (),
) -> list[Held]:
    """Checks that each transistor row of the `placed` rows is within the
    PDK's latch-up distance for its devices, as the sign-off check measures
    it (ic/ledare/layout/taps/taps.py) in `drawn`, the rows' `drawing`:
    the furthest point of its diffusion from the contacts of the nearest tap
    row that reaches it below it or above it (`reaching`, a well ending at
    each of `breaks`), alone, or of both together, around the wells,
    within what the rules allow at its space to an n-well, which the rows'
    whole `drawn` gives. As the tap rows
    span the rows, a further one on one side holds no point nearer, so this
    is the check's measure with every tap row of the rows that reaches it,
    or more. Returns how each transistor row is held, bottom up. The rows
    must have passed the checks of their taps and bulks
    (`checking.native_problems`)."""
    spaces = distance.Distances(drawn)
    alone: dict[tuple[int, ...], distance.Distances] = {}

    def of(taps: tuple[int, ...]) -> distance.Distances:
        if taps not in alone:
            only = distance.Drawing(
                drawn.wells,
                tuple(
                    s.rect
                    for j in taps
                    for s in placed[j].shapes
                    if s.layer == "contact"
                ),
                drawn.ncomp,
            )
            alone[taps] = distance.Distances(only)
        return alone[taps]

    def furthest(i: int, taps: tuple[int, ...]) -> distance.Furthest:
        return of(taps).furthest(placed[i].active)

    found: list[Held] = []
    for i, row in enumerate(rows):
        if not isinstance(row, MosRow):
            continue
        limit, space, within = distance.limit(
            tech, spaces, placed[i].active, row.groups[0].mosfet.device_class
        )
        reach = reaching(rows, placed, i, row.bulk, breaks)
        below = [j for j in reach if j < i]
        above = [j for j in reach if j > i]
        sides = (*([max(below)] if below else []), *([min(above)] if above else []))
        if not sides:
            continue
        each = tuple(furthest(i, (j,)) for j in sides)
        both: distance.Furthest | None = None
        summed: distance.Furthest | None = None
        if len(sides) == 2 and min(f.distance for f in each) > limit:
            both = furthest(i, sides)
            if both.distance <= limit:
                lower, upper = sides
                summed = distance.widest_sum(
                    of((lower,)), of((upper,)), placed[i].active
                )
        # Feasibility and widening keep their existing one-sided choice.
        # The description needs the actual nearest-tap distance even when
        # either tap holds alone. Reuse the joint solve where needed above.
        actual = each[0]
        if len(sides) == 2:
            actual = both if both is not None else furthest(i, sides)
        held = Held(i, limit, sides, each, both, summed, actual)
        found.append(held)
        far = held.furthest
        if far.distance > limit:
            measured = distance.Measured(far, limit, space, within)
            why = f" ({measured.describe_space()})" if space is not None else ""
            raise RowsError(
                located(
                    row.source,
                    f"the furthest point of its diffusion, ({far.x / 1000:g}, "
                    f"{far.y / 1000:g}) um, is {far.distance / 1000:.3f} um from "
                    "the contacts of the nearest tap rows that reach it, around "
                    f"n-wells; {tech.name} allows {limit / 1000:g} um{why}. Add a "
                    f"`{tap_item(row.groups[0].mosfet.b)}` row nearer.",
                )
            )
    return found


@dataclass(frozen=True)
class Hold:
    """What holds transistor row `row` within its latch-up distance as the
    rows move apart: tap rows `lower` and `upper` (indices, bottom up), one
    of which is the row itself where one tap row holds it alone, may move
    at most `slack` nm further apart than they are placed. `taps` are the
    tap rows that hold it, and `limit` its latch-up distance (nm)."""

    row: int
    lower: int
    upper: int
    slack: int
    taps: tuple[int, ...]
    limit: int


def holds(held: Sequence[Held]) -> list[Hold]:
    """What holds each transistor row within its latch-up distance, L, as
    the gaps between the rows widen, from how it is held as placed
    (`check_distances`), each reach keeping the row's distance, measured
    again, within L - t, t the module's tolerance, by which its measure
    may exceed the furthest point's distance. Derived from the premise that
    a point's distance to a tap row grows by no more than the gaps between
    them widen, which the rows' wells keep (decisions/rows.md, "As a
    lowering spreads the rows, ..."):
    - The tap row that holds it nearer alone, where that is within its
      distance: the two rows may move apart by L - t - d, d its furthest
      point's distance from the tap row (the lower of two as near).
    - Else the tap rows either side, which hold it together: they may move
      apart by the more of L - t - F, F its furthest point's distance from
      both together, and 2(L - t) - S, S the greatest sum of a point's
      distances to each. Widened by s1 below the row and s2 above it, a
      point's distance from both is at most min(dA + s1, dB + s2), which is
      at most min(dA, dB) + s1 + s2 and at most (dA + dB + s1 + s2) / 2,
      so within L - t where s1 + s2 <= L - t - F, or where
      (S + s1 + s2) / 2 <= L - t.
    - Else the row and the nearer may move no further apart."""
    t = distance.TOLERANCE_NM
    found: list[Hold] = []
    for h in held:
        far, j = min(zip((f.distance for f in h.alone), h.sides, strict=True))
        lower, upper = min(h.row, j), max(h.row, j)
        if far <= h.limit:
            found.append(
                Hold(h.row, lower, upper, _left(h.limit - t - far), (j,), h.limit)
            )
        elif h.both is not None:
            below, above = h.sides
            slack = _left(h.limit - t - h.both.distance)
            if h.summed is not None and math.isfinite(h.summed.distance):
                slack = max(slack, _left(2 * (h.limit - t) - h.summed.distance))
            found.append(Hold(h.row, below, above, slack, h.sides, h.limit))
        else:
            found.append(Hold(h.row, lower, upper, 0, (j,), h.limit))
    return found


@dataclass(frozen=True)
class Step:
    """A step of a transistor row's latch-up limit (`limits`): what the rules
    allow at it (`limit`, nm), the spaces from an n-well that it needs
    beyond the rows' as measured (`needs`, (reach, space) pairs, none for
    the first, `Tech.tap_limits`), and what holds the row there as the rows
    move apart (`hold`)."""

    limit: int
    needs: tuple[tuple[int, int], ...]
    hold: Hold


@dataclass(frozen=True)
class Limits:
    """Transistor row `row`'s steps of its latch-up limit as the rows move
    apart (`Step`), from the least limit up."""

    row: int
    steps: tuple[Step, ...]


def limits(
    tech: Tech,
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    drawn: distance.Drawing,
    breaks: Collection[int] = (),
    held: Sequence[Held] = (),
) -> list[Limits]:
    """Each transistor row's steps of its latch-up limit as the rows move
    apart from `placed` (`Tech.tap_limits`), measured in `drawn`, the rows'
    `drawing`, as `check_distances` measures them: at each step, the tap
    rows that `holds` gives at its limit, a step at which none holds the row
    left out (decisions/rows.md, "As a lowering spreads the rows, ...").
    `held`, `check_distances`'s of the same rows as placed, lends its
    measures where given. It refuses no row, as `check_distances` refuses
    the rows as placed."""
    spaces = distance.Distances(drawn)
    alone: dict[tuple[int, ...], distance.Distances] = {}

    def of(taps: tuple[int, ...]) -> distance.Distances:
        if taps not in alone:
            only = distance.Drawing(
                drawn.wells,
                tuple(
                    s.rect
                    for j in taps
                    for s in placed[j].shapes
                    if s.layer == "contact"
                ),
                drawn.ncomp,
            )
            alone[taps] = distance.Distances(only)
        return alone[taps]

    lent = {h.row: h for h in held}
    found: list[Limits] = []
    for i, row in enumerate(rows):
        if not isinstance(row, MosRow):
            continue
        active = placed[i].active
        steps = tech.tap_limits(
            row.groups[0].mosfet.device_class, partial(spaces.well_space, active)
        )
        measured = lent.get(i) or _measured(rows, placed, i, row.bulk, breaks, of)
        if measured is None:
            continue
        sides, each = measured.sides, measured.alone
        both, summed = measured.both, measured.summed
        if (
            both is None
            and len(sides) == 2
            and min(f.distance for f in each) > steps[0][0]
        ):
            both = of(sides).furthest(active)
        if summed is None and both is not None and both.distance <= steps[-1][0]:
            summed = distance.widest_sum(of(sides[:1]), of(sides[1:]), active)
        found.append(Limits(i, tuple(_steps(i, steps, sides, each, both, summed))))
    return found


def _measured(
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    i: int,
    bulk: str,
    breaks: Collection[int],
    of: Callable[[tuple[int, ...]], distance.Distances],
) -> Held | None:
    """Transistor row `i`'s nearest tap rows that reach it below and above
    it, and its furthest point's distance from each alone (`Held`), but
    from both together, for `limits`; None where none reaches it."""
    reach = reaching(rows, placed, i, bulk, breaks)
    below = [j for j in reach if j < i]
    above = [j for j in reach if j > i]
    sides = (*([max(below)] if below else []), *([min(above)] if above else []))
    if not sides:
        return None
    each = tuple(of((j,)).furthest(placed[i].active) for j in sides)
    return Held(i, 0, sides, each, None, None, each[0])


def _steps(
    i: int,
    steps: Sequence[tuple[int, tuple[tuple[int, int], ...]]],
    sides: tuple[int, ...],
    each: tuple[distance.Furthest, ...],
    both: distance.Furthest | None,
    summed: distance.Furthest | None,
) -> list[Step]:
    """Row `i`'s `steps` (`Tech.tap_limits`), each with the tap rows that
    hold it at its limit (`holds`), from the measures of `limits`: the
    nearer of `sides` alone, else both together; a step at which neither
    holds it left out."""
    found: list[Step] = []
    for limit, needs in steps:
        together = both if both is not None and both.distance <= limit else None
        if min(f.distance for f in each) > limit and together is None:
            continue
        joint = summed if together is not None else None
        (hold,) = holds([Held(i, limit, sides, each, together, joint, each[0])])
        found.append(Step(limit, needs, hold))
    return found


def _left(room: float) -> int:
    """`room`, in whole nm, none where it is less than none: the floor of
    the float that `holds` computes, from the limit, the tolerance and the
    tap distances, in the order that it writes them."""
    return max(0, math.floor(room))
