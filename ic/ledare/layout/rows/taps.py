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
every transistor row (`checking::native_problems` in rows/checking.rs).
Once the rows are placed, native placement checks each transistor row by the
sign-off check's measure (`drawing`, `check_distances`): the furthest point of its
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

The rows' taps are the rows' crate's (rows/taps.rs), which this calls
through ic.ledare.layout.rows._placement with the placement's copy of the
PDK's rules (`building.rules`), proposals/done/rows_in_rust.md, step 11: the
crate measures with the tap distance's own crate, `taps`, which taps.py
calls through ic.ledare.layout._core, so that the rows and the sign-off
check measure by one implementation. This reads the planned rows, the
drawn rows, the drawing and how rows are held by their attributes, and
makes its values of the fields that the Rust gives back.
"""

from __future__ import annotations

from collections.abc import Collection, Sequence
from dataclasses import dataclass

from ic.ledare.layout.devices import mos
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import _placement
from ic.ledare.layout.rows.building import rules
from ic.ledare.layout.rows.planning import Row
from ic.ledare.layout.rows.stacking import Stacked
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
    return _placement.reaching(rows, placed, i, bulk, breaks)


def drawing(tech: Tech, placed: Sequence[Stacked]) -> distance.Drawing:
    """What the tap distance reads of the rows as `placed`, bottom up, as
    native placement draws them: the n-wells that `stacking` draws over
    them, a passive row ending a well's run; the contacts of their tap
    rows; and their NMOS rows' diffusion, n-type outside the wells."""
    wells, contacts, ncomp = rules(tech).drawing(placed)
    return distance.Drawing(
        tuple(Rect(*r) for r in wells),
        tuple(Rect(*r) for r in contacts),
        tuple(Rect(*r) for r in ncomp),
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
        return distance.Furthest(*_placement.held_furthest(self))

    @property
    def holding(self) -> tuple[int, ...]:
        """The tap rows whose contacts `furthest` measures from: the
        nearer alone, or both together where neither holds it alone."""
        return tuple(_placement.held_holding(self))


def _furthest(
    found: tuple[float, float, float] | None,
) -> distance.Furthest | None:
    return None if found is None else distance.Furthest(*found)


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
    (`checking::native_problems` in rows/checking.rs)."""
    return [
        Held(
            row,
            limit,
            tuple(sides),
            tuple(distance.Furthest(*f) for f in alone),
            _furthest(both),
            _furthest(summed),
            distance.Furthest(*actual),
        )
        for row, limit, sides, alone, both, summed, actual in rules(
            tech
        ).check_distances(rows, placed, drawn, breaks)
    ]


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


def _hold(found: tuple[int, int, int, int, list[int], int]) -> Hold:
    row, lower, upper, slack, taps, limit = found
    return Hold(row, lower, upper, slack, tuple(taps), limit)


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
    - Else the row and the nearer may move no further apart.
    Each slack is the floor, in whole nm, of the float computed from the
    limit, the tolerance and the tap distances in that order, and none
    where that is less than none."""
    return [_hold(found) for found in _placement.holds(held)]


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
    rows that `holds` gives at its limit, from the nearer of the nearest
    tap rows either side alone, else both together, a step at which none
    holds the row left out (decisions/rows.md, "As a lowering spreads the
    rows, ..."). `held`, `check_distances`'s of the same rows as placed,
    lends its measures where given. It refuses no row, as
    `check_distances` refuses the rows as placed."""
    return [
        Limits(
            row,
            tuple(
                Step(limit, tuple(needs), _hold(hold)) for limit, needs, hold in steps
            ),
        )
        for row, steps in rules(tech).limits(rows, placed, drawn, breaks, held)
    ]
