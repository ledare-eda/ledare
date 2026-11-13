"""The latch-up tap distance (ic/ledare/docs/proposals/done/signoff.md,
"Latch-up: the tap distance by its context"): how far the furthest point of
a transistor's diffusion is from the contacts of the nearest tap of its
region, around n-wells, and the space to an n-well that a PDK's rules step
by (`Tech.tap_distance` gives what they allow there). The rows call it as
they place their taps (ic/ledare/layout/rows/taps.py), and the sign-off
check holds a finished cell to it (signoff/tap_distance/tap_distance.py),
so that both hold one
rule.

It reads a cell's shapes as a `Drawing`: its n-wells, the contacts on its
taps, a substrate tap's p-type outside n-wells and a well tap's n-type in
one, and its n-type diffusion outside n-wells. A diffusion's region is the
n-well that it is in, the union of the n-well shapes that touch, or the
substrate, outside every n-well; its taps are the contacts in its region:
an n-well's own well taps, or the substrate taps, whatever their nets, as a
region is one conductor. `Distances.furthest` measures:

- **from each point of the diffusion**, the furthest, which GF180MCU's LU.3
  and LU.4 bound ("every point of the boundary") and its deck's DF.13 and
  DF.14 don't, as they keep a diffusion that touches its taps grown by the
  distance; every point of the diffusion, its inside too, which taps
  around it leave further than its boundary;
- **to the nearest contact of a tap of its region**, Euclidean, where
  Magic grows a tap by squares and DF.13 and LU name the tap's space, not
  its contacts';
- **around n-wells**: the shortest path that enters no n-well, nor runs
  between two that touch, for a diffusion on the substrate, or that leaves
  none of its own, for one in an n-well, as Magic grows its taps (`and-not
  nwell`) and the rows take only taps that no well separates, where DF.14
  grows a tap through a well. A shortest path bends only at the corners of
  the wells' outline that jut into its region, so it is the
  least of a straight path to a contact that it sees, and of one to a
  corner that it sees plus that corner's own distance, which Dijkstra's
  algorithm gives each corner once (`_Field`).

So the reading is Ledare's conservative one, the same on every PDK. The
furthest point is found by branch and bound over the diffusion: a square
of it is no further than its middle's distance and its half diagonal, as
the distance changes by no more than a point moves, nor than the least,
over the targets that the whole diffusion sees, of a target's distance
from the square's furthest corner, as that distance is convex; squares
that can't hold a point further than the furthest found, by more than
`TOLERANCE_NM`, are dropped, the others halved, until none is left. What
it gives is the most that any square dropped could hold: no point is
further, and the furthest is within `TOLERANCE_NM` of it.

`widest_sum` searches so for the greatest sum of a point's distances to
two tap rows' contacts, each in a drawing of its own, which the rows ask of
a row that the two hold together (rows/taps.py, `holds`): a square's sums
are no more than its middle's and twice its half diagonal, nor than, over
a pair of targets that the whole diffusion sees, one of each, the greatest
of the two's distances together at the square's corners, as that sum is
convex too.

`Distances.well_space` gives LU.3 and LU.4's y, "Minimum NWELL to (NCOMP
outside Nwell) space", within a rule's reach of the diffusion
(`TapRule.well_space_within_nm`, GF180MCU's "within 50um"): the least space
from any n-well to n-type diffusion outside n-wells that is within the
reach of it, in either direction (a square around it, as a DRC deck grows
a shape), each piece of diffusion whole: a reading that may find a nearer
pair than the deck's, never a further one. math.inf where there is none,
which the rules' last step holds. `measure` asks it of each rule that
steps by it, through `Tech.tap_distance`.

It is computed in Rust, by the crate `taps` (taps.rs, beside this), which
this module calls through ic.ledare.layout._core (proposals/rows_in_rust.md,
step 8), giving it the `Rect`s as they are: the drawing's reading, the
regions, the paths and the search, the spaces to n-wells and the limit.
This module keeps the values, `Drawing`, `Furthest` and `Measured`, and
`Distances` holds the Rust value, which keeps each region's paths and
each piece's space to an n-well as it finds them. Its arithmetic is in
floats, as its paths are sums of lengths that are no whole nm, of IEEE's
operations that round correctly (+, -, *, / and the square root), in an
order that taps.rs states, as this module computed it in NumPy before it
moved (decisions/rows.md, "The placement computes as another language
can, ..."): a length is the square root of the sum of the squares, never
a hypot, which libm's rounds otherwise; no sum of many floats, but
reductions by min and max, which are exact, and the first of equals; and
a selection orders its ties by index, a stable sort. No operation makes a
NaN: no infinity meets one of the other sign in a sum, nor a zero in a
product, nor a division by zero.
"""

from __future__ import annotations

import math
from collections.abc import Iterable
from dataclasses import dataclass

import numpy as np

from ic.ledare.layout import _core
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech

# How far, at most, the furthest point's distance is below what `furthest`
# gives, in nm: a grid step of both PDKs (taps.rs). Finer costs the search
# more halvings of the squares around each of the many points about as
# far, between a tap row's contacts, along a row's far edge.
TOLERANCE_NM: float = _core.tap_tolerance_nm()


@dataclass(frozen=True)
class Drawing:
    """What the tap distance reads of a cell, in nm: its n-wells, the
    contacts on its taps and its n-type diffusion outside n-wells (GF180MCU's
    "NCOMP outside Nwell", which y is the space of)."""

    wells: tuple[Rect, ...]
    contacts: tuple[Rect, ...]
    ncomp: tuple[Rect, ...]

    @staticmethod
    def of(shapes: Iterable[Shape]) -> Drawing:
        """From a cell's shapes, flat: `nwell`; `contact` on a tap, `tap`
        under `pplus` and in no `nwell`, a substrate tap, or under `nplus`
        and in an `nwell`, a well tap; and `diff` and `tap` under `nplus`
        and in no `nwell`. Each is its shape's own `Rect`."""
        wells, contacts, ncomp = _core.tap_drawing(shapes)
        return Drawing(wells, contacts, ncomp)


@dataclass(frozen=True)
class Furthest:
    """How far the furthest point of a diffusion can be from the contacts of
    the taps of its region, around n-wells, in nm, no point being further,
    and the furthest found, (x, y), no more than TOLERANCE_NM nearer:
    math.inf where no tap of its region reaches it."""

    distance: float
    x: float
    y: float


class Distances:
    """The tap distance of each diffusion of a `Drawing`: its furthest
    point's (`furthest`) and its space to an n-well (`well_space`). A
    region's paths are found when a diffusion in it is first measured, so
    that the space to an n-well alone costs no search."""

    def __init__(self, drawing: Drawing) -> None:
        self.drawing = drawing
        self._core = _core.TapDistances(drawing.wells, drawing.contacts, drawing.ncomp)

    def region(self, rect: Rect) -> int | None:
        """The region that `rect`'s middle is in: an n-well's, the n-wells
        that touch it among them, by a number of their first shape's, or None
        for the substrate. The tap contacts' check counts the contacts and the
        channels of each region by it
        (signoff/tap_contacts/tap_contacts.py)."""
        return self._core.region(rect)

    def in_well(self, diffusion: Rect) -> bool:
        """Whether `diffusion` is in an n-well."""
        return self._core.region(diffusion) is not None

    def furthest(self, diffusion: Rect) -> Furthest:
        """How far the furthest point of `diffusion` can be from the contacts
        of the taps of its region, around n-wells, and where it is, within
        TOLERANCE_NM."""
        return Furthest(*self._core.furthest(diffusion))

    def at(self, diffusion: Rect, px: np.ndarray, py: np.ndarray) -> np.ndarray:
        """How far each point (px, py) of `diffusion` is from the contacts of
        the taps of its region, around n-wells, in nm, exactly: math.inf
        where none reaches it."""
        found = self._core.at(
            diffusion,
            np.asarray(px, dtype=float).tolist(),
            np.asarray(py, dtype=float).tolist(),
        )
        return np.array(found, dtype=float)

    def well_space(self, diffusion: Rect, within: int) -> float:
        """y of `diffusion`: the least space from an n-well to n-type
        diffusion outside n-wells within `within` nm of it either way, in
        nm; math.inf where there is none. Raises ValueError where `within`
        grows `diffusion` empty, as `Rect.grown` does."""
        return self._core.well_space(diffusion, within)


@dataclass(frozen=True)
class Measured:
    """A diffusion's tap distance against what the PDK's rules allow for
    its device class: its furthest point, and the distance that the rules
    allow, in nm; and, where a rule of the class steps by it, its space to
    an n-well, y, and the reach within which it was looked for (the least
    y where rules of several reaches do), else None."""

    furthest: Furthest
    limit: int
    well_space: float | None = None
    within: int | None = None

    @property
    def ratio(self) -> float:
        return self.furthest.distance / self.limit

    def describe_space(self) -> str:
        """y, as what chose the limit: "n-well 0.76 um from n-diffusion";
        "" where no rule steps by it."""
        if self.well_space is None or self.within is None:
            return ""
        if math.isinf(self.well_space):
            return f"no n-well near n-diffusion within {self.within / 1000:g} um"
        return f"n-well {self.well_space / 1000:.2f} um from n-diffusion"


def limit(
    tech: Tech, distances: Distances, diffusion: Rect, device_class: str
) -> tuple[int, float | None, int | None]:
    """What the PDK's rules allow `diffusion`, of a transistor of
    `device_class`, at its space to an n-well, in nm, with that space and
    its reach where a rule steps by it (see `Measured`): the least space
    that a rule asked, and of equals the least reach. Raises TechError as
    `Tech.tap_distance` does."""
    return _core.tap_limit(tech._core, distances._core, diffusion, device_class)


def measure(
    tech: Tech, distances: Distances, diffusion: Rect, device_class: str
) -> Measured:
    """`diffusion`'s tap distance, of a transistor of `device_class`,
    against what the PDK's rules allow at its space to an n-well."""
    allowed, space, within = limit(tech, distances, diffusion, device_class)
    return Measured(distances.furthest(diffusion), allowed, space, within)


def widest_sum(a: Distances, b: Distances, diffusion: Rect) -> Furthest:
    """The greatest sum, over the points of `diffusion`, of a point's
    distances to the contacts of its region's taps in `a` and in `b`,
    around n-wells, in nm: two drawings of the same wells, each with
    another tap row's contacts, of which rows/taps.py asks how far apart
    the two may move and still hold a row between them together. No
    point's sum is greater, and that of the point found, (x, y), is no
    more than TOLERANCE_NM less; math.inf where either reaches none.
    Raises AssertionError where the two's wells differ."""
    return Furthest(*_core.tap_widest_sum(a._core, b._core, diffusion))
