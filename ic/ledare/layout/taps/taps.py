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
  the wells' outline that jut into its region (`_bends`), so it is the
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

Its arithmetic is in floats, as its paths are sums of lengths that are no
whole nm, of IEEE's operations that round correctly (+, -, *, / and the
square root), each NumPy's element by element, in the order that the code
writes, so that another language computes the same (decisions/rows.md,
"The placement computes as another language can, ..."): a length is the
square root of the sum of the squares (`_length`), never a hypot, which
libm's rounds otherwise; NumPy reduces no array of floats by a sum, whose
order it chooses, but by min and max, which are exact, and argmax, the
first of equals; and a selection orders its ties by index, a stable
sort. No operation makes a NaN, which min and max treat otherwise in
another language: no infinity meets one of the other sign in a sum, nor
a zero in a product, nor a division by zero.
"""

from __future__ import annotations

import functools
import heapq
import math
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from typing import Protocol

import numpy as np

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect, regions
from ic.ledare.layout.tech import Tech

# How far, at most, the furthest point's distance is below what `furthest`
# gives, in nm: a grid step of both PDKs. Finer costs the search more
# halvings of the squares around each of the many points about as far,
# between a tap row's contacts, along a row's far edge.
TOLERANCE_NM = 5.0

# The fraction of a segment by which it must pass through a well, not
# along its edge or past its corner, to be blocked by it: a float's
# rounding, for a segment through a corner exactly.
_GRAZING = 1e-9

# The most points that one batch of the search evaluates against the
# targets near them, which bounds its arrays and keeps the batch, ordered
# along x, near few targets.
_BATCH = 256

# How many targets of each of two fields, the nearest a cell's corners,
# `_paired` pairs: any pair bounds a cell's sum, and the nearest bound it
# best, so a few cost little and lose little.
_PAIRED = 3


def _length(dx: np.ndarray, dy: np.ndarray) -> np.ndarray:
    """The length of each vector (dx, dy): the square root of dx * dx +
    dy * dy, each operation rounded once, in that order."""
    return np.sqrt(dx * dx + dy * dy)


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
        and in no `nwell`."""
        by_layer: dict[str, list[Rect]] = {}
        for shape in shapes:
            by_layer.setdefault(shape.layer, []).append(shape.rect)
        wells = by_layer.get("nwell", [])
        n_type = by_layer.get("nplus", [])
        p_type = by_layer.get("pplus", [])

        def under(rect: Rect, layer: Sequence[Rect]) -> bool:
            return any(rect.overlaps(r) for r in layer)

        taps = [
            t
            for t in by_layer.get("tap", [])
            if (under(t, p_type) and not under(t, wells))
            or (under(t, n_type) and under(t, wells))
        ]
        contacts = [c for c in by_layer.get("contact", []) if under(c, taps)]
        ncomp = [
            r
            for r in (*by_layer.get("diff", []), *by_layer.get("tap", []))
            if under(r, n_type) and not under(r, wells)
        ]
        return Drawing(tuple(wells), tuple(contacts), tuple(ncomp))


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
        wells = list(drawing.wells)
        # The n-wells that touch are one region, by its first shape's index.
        self._groups: dict[int, list[Rect]] = {}
        self._component: dict[int, int] = {}
        for group in regions(wells):
            self._groups[group[0]] = [wells[i] for i in group]
            self._component.update({i: group[0] for i in group})
        self._fields: dict[int | None, _Field] = {}

    def region(self, rect: Rect) -> int | None:
        """The region that `rect`'s middle is in: an n-well's, the n-wells
        that touch it among them, by a number of their first shape's, or None
        for the substrate. The tap contacts' check counts the contacts and the
        channels of each region by it
        (signoff/tap_contacts/tap_contacts.py)."""
        x, y = (rect.x0 + rect.x1) / 2, (rect.y0 + rect.y1) / 2
        for i, well in enumerate(self.drawing.wells):
            if well.x0 <= x <= well.x1 and well.y0 <= y <= well.y1:
                return self._component[i]
        return None

    def _field(self, key: int | None) -> _Field:
        """The paths of region `key` to its taps' contacts, found once."""
        if key not in self._fields:
            region: _Substrate | _Well = (
                _Substrate(self.drawing.wells)
                if key is None
                else _Well(self._groups[key])
            )
            contacts = [c for c in self.drawing.contacts if self.region(c) == key]
            self._fields[key] = _Field(region, contacts)
        return self._fields[key]

    @functools.cached_property
    def _spaces(self) -> list[tuple[Rect, float]]:
        """Each piece of n-type diffusion outside n-wells, with its least
        space to an n-well."""
        wells = self.drawing.wells
        return [
            (n, min((n.distance(w) for w in wells), default=math.inf))
            for n in self.drawing.ncomp
        ]

    def in_well(self, diffusion: Rect) -> bool:
        """Whether `diffusion` is in an n-well."""
        return self.region(diffusion) is not None

    def furthest(self, diffusion: Rect) -> Furthest:
        """How far the furthest point of `diffusion` can be from the contacts
        of the taps of its region, around n-wells, and where it is, within
        TOLERANCE_NM."""
        return self._field(self.region(diffusion)).furthest(diffusion)

    def at(self, diffusion: Rect, px: np.ndarray, py: np.ndarray) -> np.ndarray:
        """How far each point (px, py) of `diffusion` is from the contacts of
        the taps of its region, around n-wells, in nm, exactly: math.inf
        where none reaches it."""
        field = self._field(self.region(diffusion))
        return _Targets.every(field).evaluate(px.astype(float), py.astype(float))

    def well_space(self, diffusion: Rect, within: int) -> float:
        """y of `diffusion`: the least space from an n-well to n-type
        diffusion outside n-wells within `within` nm of it either way, in
        nm; math.inf where there is none."""
        window = diffusion.grown(within)
        return min(
            (
                space
                for n, space in self._spaces
                if n.x0 <= window.x1
                and window.x0 <= n.x1
                and n.y0 <= window.y1
                and window.y0 <= n.y1
            ),
            default=math.inf,
        )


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
    its reach where a rule steps by it (see `Measured`)."""
    asked: dict[int, float] = {}

    def well_space(within: int) -> float:
        asked[within] = distances.well_space(diffusion, within)
        return asked[within]

    allowed = tech.tap_distance(device_class, well_space)
    if not asked:
        return allowed, None, None
    within, space = min(asked.items(), key=lambda kv: (kv[1], kv[0]))
    return allowed, space, within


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
    more than TOLERANCE_NM less; math.inf where either reaches none."""
    assert a.drawing.wells == b.drawing.wells, "two drawings of other wells"
    return _search(
        (a._field(a.region(diffusion)), b._field(b.region(diffusion))),
        diffusion,
    )


class _Region(Protocol):
    """Where a diffusion's paths to its taps may go: a region's free
    space, the points at which a shortest path in it may bend (`corners`),
    and the segments that leave it. `_Substrate` and `_Well` are the two."""

    @property
    def corners(self) -> list[tuple[int, int]]: ...

    def blocked(
        self, px: np.ndarray, py: np.ndarray, qx: np.ndarray, qy: np.ndarray
    ) -> np.ndarray:
        """Which segments, from (px, py) to (qx, qy), leave the region's free
        space, each from a point in it to a point in it."""
        ...

    def clear(self, box: tuple[float, float, float, float]) -> bool:
        """Whether every segment within `box`, (x0, y0, x1, y1), stays in
        the free space."""
        ...


def _quadrants(points: np.ndarray, rects: Sequence[Rect]) -> np.ndarray:
    """Which of the four quadrants around each point, (points, 4), the
    union of `rects` covers next to it: a point's quarter turns that lie
    inside a rectangle, as half a nanometre away diagonally, the rectangles'
    edges being on whole nanometres."""
    inside = np.zeros((len(points), 4), dtype=bool)
    for k, (sx, sy) in enumerate(((-1, -1), (1, -1), (1, 1), (-1, 1))):
        x = points[:, 0] + sx * 0.5
        y = points[:, 1] + sy * 0.5
        for r in rects:
            inside[:, k] |= (r.x0 < x) & (x < r.x1) & (r.y0 < y) & (y < r.y1)
    return inside


def _bends(rects: Sequence[Rect], covered: int) -> list[tuple[int, int]]:
    """The points of the union of `rects`' outline where a shortest path
    around it, or in it, may bend: its corners where `covered` of the four
    quadrants around them are inside it, 1 for a path around it, 3 for one
    in it, and those where two opposite quadrants are, where it pinches."""
    xs = sorted({x for r in rects for x in (r.x0, r.x1)})
    ys = sorted({y for r in rects for y in (r.y0, r.y1)})
    if not xs:
        return []
    grid = np.array([(x, y) for x in xs for y in ys], dtype=float)
    inside = _quadrants(grid, rects)
    count = inside.sum(axis=1)
    pinch = (count == 2) & (inside[:, 0] == inside[:, 2])
    kept = (count == covered) | pinch
    return [(int(x), int(y)) for x, y in grid[kept]]


class _Substrate:
    """The substrate: everywhere but in the n-wells. A path may run along a
    well's edge, but not through it, nor between two wells that touch,
    along the edge that they share. It bends only at the outline's convex
    corners."""

    def __init__(self, wells: Sequence[Rect]) -> None:
        self.wells = list(wells)
        self.corners = _bends(self.wells, 1)
        # Where two wells touch along an edge, which is inside their union:
        # (x, y0, y1) along y, and (y, x0, x1) along x.
        self.seams_along_y: list[tuple[int, int, int]] = []
        self.seams_along_x: list[tuple[int, int, int]] = []
        for i, a in enumerate(self.wells):
            for b in self.wells[i + 1 :]:
                low, high = max(a.y0, b.y0), min(a.y1, b.y1)
                for x in {a.x0, a.x1} & {b.x0, b.x1}:
                    if low < high and (a.x1 == b.x0 or b.x1 == a.x0):
                        self.seams_along_y.append((x, low, high))
                low, high = max(a.x0, b.x0), min(a.x1, b.x1)
                for y in {a.y0, a.y1} & {b.y0, b.y1}:
                    if low < high and (a.y1 == b.y0 or b.y1 == a.y0):
                        self.seams_along_x.append((y, low, high))

    def blocked(
        self, px: np.ndarray, py: np.ndarray, qx: np.ndarray, qy: np.ndarray
    ) -> np.ndarray:
        found = np.zeros(px.shape, dtype=bool)
        for well in self.wells:
            found |= _through(px, py, qx, qy, well)
        for seams, p, q, a, b in (
            (self.seams_along_y, px, qx, py, qy),
            (self.seams_along_x, py, qy, px, qx),
        ):
            for at, low, high in seams:
                start = np.maximum(np.minimum(a, b), low)
                end = np.minimum(np.maximum(a, b), high)
                found |= (p == at) & (q == at) & (end - start > 0)
        return found

    def clear(self, box: tuple[float, float, float, float]) -> bool:
        x0, y0, x1, y1 = box
        if any(w.x0 < x1 and x0 < w.x1 and w.y0 < y1 and y0 < w.y1 for w in self.wells):
            return False
        # A box as thin as a line can lie along a seam, inside the wells.
        return not any(
            x0 == x1 == at and min(y1, high) > max(y0, low)
            for at, low, high in self.seams_along_y
        ) and not any(
            y0 == y1 == at and min(x1, high) > max(x0, low)
            for at, low, high in self.seams_along_x
        )


class _Well:
    """An n-well, the union of the shapes that touch: a path stays in it,
    and bends only at its outline's concave corners."""

    def __init__(self, rects: Sequence[Rect]) -> None:
        self.rects = list(rects)
        # A rectangle holds every segment between its points.
        self.corners = _bends(self.rects, 3) if len(self.rects) > 1 else []

    def blocked(
        self, px: np.ndarray, py: np.ndarray, qx: np.ndarray, qy: np.ndarray
    ) -> np.ndarray:
        if len(self.rects) == 1:
            return np.zeros(px.shape, dtype=bool)
        return ~_covered(px, py, qx, qy, self.rects)

    def clear(self, box: tuple[float, float, float, float]) -> bool:
        x0, y0, x1, y1 = box
        return any(
            r.x0 <= x0 and r.y0 <= y0 and x1 <= r.x1 and y1 <= r.y1 for r in self.rects
        )


def _through(
    px: np.ndarray, py: np.ndarray, qx: np.ndarray, qy: np.ndarray, rect: Rect
) -> np.ndarray:
    """Which segments pass through the inside of `rect`, not only along its
    edges or past its corners."""
    low = np.zeros(px.shape)
    high = np.ones(px.shape)
    for p, q, a, b in ((px, qx, rect.x0, rect.x1), (py, qy, rect.y0, rect.y1)):
        d = q - p
        flat = d == 0
        with np.errstate(divide="ignore", invalid="ignore"):
            t0 = np.where(flat, 0.0, (a - p) / np.where(flat, 1.0, d))
            t1 = np.where(flat, 0.0, (b - p) / np.where(flat, 1.0, d))
        inside = (a < p) & (p < b)
        enter = np.where(flat, np.where(inside, -np.inf, np.inf), np.minimum(t0, t1))
        leave = np.where(flat, np.where(inside, np.inf, -np.inf), np.maximum(t0, t1))
        low = np.maximum(low, enter)
        high = np.minimum(high, leave)
    return high - low > _GRAZING


def _covered(
    px: np.ndarray,
    py: np.ndarray,
    qx: np.ndarray,
    qy: np.ndarray,
    rects: Sequence[Rect],
) -> np.ndarray:
    """Which segments, from (px, py) to (qx, qy), are in the union of
    `rects`, edges included: the stretches of each that the rectangles
    hold, in order along it, leave no gap from its start to its end."""
    n = len(px)
    lows = np.zeros((n, len(rects)))
    highs = np.ones((n, len(rects)))
    for k, rect in enumerate(rects):
        low, high = np.zeros(n), np.ones(n)
        for p, q, a, b in ((px, qx, rect.x0, rect.x1), (py, qy, rect.y0, rect.y1)):
            d = q - p
            flat = d == 0
            with np.errstate(divide="ignore", invalid="ignore"):
                t0 = (a - p) / np.where(flat, 1.0, d)
                t1 = (b - p) / np.where(flat, 1.0, d)
            held = (a <= p) & (p <= b)
            low = np.maximum(
                low, np.where(flat, np.where(held, 0.0, 2.0), np.minimum(t0, t1))
            )
            high = np.minimum(
                high, np.where(flat, np.where(held, 1.0, -1.0), np.maximum(t0, t1))
            )
        empty = low > high + _GRAZING
        lows[:, k] = np.where(empty, np.inf, low)
        highs[:, k] = np.where(empty, -np.inf, high)
    order = np.argsort(lows, axis=1, kind="stable")
    lows = np.take_along_axis(lows, order, axis=1)
    highs = np.take_along_axis(highs, order, axis=1)
    reached = np.maximum.accumulate(np.maximum(highs, 0.0), axis=1)
    before = np.concatenate([np.zeros((n, 1)), reached[:, :-1]], axis=1)
    gaps = (lows > before + _GRAZING) & (before < 1.0 - _GRAZING)
    return (reached[:, -1] >= 1.0 - _GRAZING) & ~gaps.any(axis=1)


class _Field:
    """A region's taps' contacts, and how far each point at which a path
    in it may bend is from the nearest of them, around its wells."""

    def __init__(self, region: _Region, contacts: Sequence[Rect]) -> None:
        self.region = region
        self.contacts = np.array(
            [(c.x0, c.y0, c.x1, c.y1) for c in contacts], dtype=float
        ).reshape(-1, 4)
        self.corners = np.array(region.corners, dtype=float).reshape(-1, 2)
        self.reach = self._reach()

    def straight(
        self, px: np.ndarray, py: np.ndarray, contacts: np.ndarray
    ) -> np.ndarray:
        """From each point to the nearest point of each of `contacts`, the
        distances, (points, contacts)."""
        dx = np.maximum(
            np.maximum(
                contacts[None, :, 0] - px[:, None], px[:, None] - contacts[None, :, 2]
            ),
            0,
        )
        dy = np.maximum(
            np.maximum(
                contacts[None, :, 1] - py[:, None], py[:, None] - contacts[None, :, 3]
            ),
            0,
        )
        return _length(dx, dy)

    def nearest(
        self, px: np.ndarray, py: np.ndarray, contacts: np.ndarray
    ) -> tuple[np.ndarray, np.ndarray]:
        """The nearest point of each of `contacts` to each point, its x and
        y, each (points, contacts)."""
        nx = np.minimum(
            np.maximum(px[:, None], contacts[None, :, 0]), contacts[None, :, 2]
        )
        ny = np.minimum(
            np.maximum(py[:, None], contacts[None, :, 1]), contacts[None, :, 3]
        )
        return nx, ny

    def seen(
        self, px: np.ndarray, py: np.ndarray, qx: np.ndarray, qy: np.ndarray
    ) -> np.ndarray:
        """Which segments from each point (px, py) to the targets (qx, qy),
        (points, targets), stay in the region."""
        shape = qx.shape
        sx = np.broadcast_to(px[:, None], shape).ravel()
        sy = np.broadcast_to(py[:, None], shape).ravel()
        return ~self.region.blocked(sx, sy, qx.ravel(), qy.ravel()).reshape(shape)

    def _reach(self) -> np.ndarray:
        """How far each bend point is from the nearest contact, along paths
        in the region: Dijkstra's algorithm from the contacts that each
        sees."""
        n = len(self.corners)
        if not n or not len(self.contacts):
            return np.full(n, math.inf)
        cx, cy = self.corners[:, 0], self.corners[:, 1]
        direct = self.straight(cx, cy, self.contacts)
        nx, ny = self.nearest(cx, cy, self.contacts)
        direct = np.where(self.seen(cx, cy, nx, ny), direct, math.inf)
        reach = direct.min(axis=1)
        tx = np.broadcast_to(cx[None, :], (n, n))
        ty = np.broadcast_to(cy[None, :], (n, n))
        steps = _length(cx[:, None] - tx, cy[:, None] - ty)
        steps = np.where(self.seen(cx, cy, tx, ty), steps, math.inf)
        done = np.zeros(n, dtype=bool)
        queue = [(float(r), i) for i, r in enumerate(reach) if math.isfinite(r)]
        heapq.heapify(queue)
        while queue:
            distance, i = heapq.heappop(queue)
            if done[i] or distance > reach[i]:
                continue
            done[i] = True
            further = distance + steps[i]
            better = further < reach
            reach = np.where(better, further, reach)
            for j in np.nonzero(better & ~done)[0]:
                heapq.heappush(queue, (float(reach[j]), int(j)))
        return reach

    def furthest(self, diffusion: Rect) -> Furthest:
        """The point of `diffusion`, in the region, furthest from its taps'
        contacts along paths in the region (see the module's docstring)."""
        return _search((self,), diffusion)


def _search(fields: Sequence[_Field], diffusion: Rect) -> Furthest:
    """The point of `diffusion` furthest from the contacts of `fields`, one
    or two of its region's: of one, from its contacts; of two, the sum of
    its distances from each one's (`widest_sum`). Branch and bound, as the
    module's docstring says, each cell's sum no greater than its middle's
    and its half diagonal for each field, nor than each field's bound
    added, nor, of two, than `_paired`'s."""
    d = diffusion
    cx, cy = (d.x0 + d.x1) / 2, (d.y0 + d.y1) / 2
    half = math.sqrt(d.width * d.width + d.height * d.height) / 2
    every = [_Targets.every(f) for f in fields]
    # The corners and the middle first: the furthest point is often a
    # corner.
    px = np.array([d.x0, d.x1, d.x0, d.x1, cx], dtype=float)
    py = np.array([d.y0, d.y0, d.y1, d.y1, cy], dtype=float)
    first = [e.evaluate(px, py) for e in every]
    if not all(np.isfinite(f).all() for f in first):
        return Furthest(math.inf, cx, cy)
    # A point's nearest target is no further than the furthest point,
    # which is no further than the middle's distance and the half diagonal.
    targets = [
        e.near(diffusion, float(f[4]) + half + TOLERANCE_NM)
        for e, f in zip(every, first, strict=True)
    ]
    total = sum(first[1:], first[0])
    best = int(np.argmax(total))
    found = float(total[best])
    where = (float(px[best]), float(py[best]))
    # Each cell is its middle and half its width and height, with how far
    # its furthest point can be from each field's contacts (`reach`) and how
    # great its sum can be (`bounds`); `ceiling`, how great those dropped
    # can.
    cells = np.array([[cx, cy, d.width / 2, d.height / 2]], dtype=float)
    reach = [
        np.minimum(f[4:5] + half, t.bound(cells))
        for f, t in zip(first, targets, strict=True)
    ]
    bounds = reach[0]
    if len(fields) == 2:
        bounds = np.minimum(
            np.minimum(total[4:5] + 2 * half, reach[0] + reach[1]),
            _paired(targets[0], targets[1], cells),
        )
    ceiling = found
    while len(cells):
        kept = bounds > found + TOLERANCE_NM
        if (~kept).any():
            ceiling = max(ceiling, float(bounds[~kept].max()))
        cells, bounds = cells[kept], bounds[kept]
        reach = [r[kept] for r in reach]
        if not len(cells):
            break
        # A half's points are no further than its whole's, so their
        # nearest targets are within that of them; batched along x, so
        # that each batch's targets are those near it.
        cells, bounds = _halved(cells), np.concatenate([bounds, bounds])
        reach = [np.concatenate([r, r]) for r in reach]
        order = np.argsort(cells[:, 0], kind="stable")
        cells, bounds = cells[order], bounds[order]
        reach = [r[order] for r in reach]
        values: list[list[np.ndarray]] = [[] for _ in fields]
        limits: list[list[np.ndarray]] = [[] for _ in fields]
        pairs: list[np.ndarray] = []
        for i in range(0, len(cells), _BATCH):
            batch = cells[i : i + _BATCH]
            near = [
                t.within(batch, float(r[i : i + _BATCH].max()))
                for t, r in zip(targets, reach, strict=True)
            ]
            for k, n in enumerate(near):
                values[k].append(n.evaluate(batch[:, 0], batch[:, 1]))
                limits[k].append(n.bound(batch))
            if len(near) == 2:
                pairs.append(_paired(near[0], near[1], batch))
        diagonal = _length(cells[:, 2], cells[:, 3])
        value = [np.concatenate(v) for v in values]
        reach = [
            np.minimum(r, np.minimum(v + diagonal, np.concatenate(m)))
            for r, v, m in zip(reach, value, limits, strict=True)
        ]
        total = sum(value[1:], value[0])
        if len(fields) == 2:
            bounds = np.minimum(
                bounds,
                np.minimum(
                    np.minimum(total + 2 * diagonal, reach[0] + reach[1]),
                    np.concatenate(pairs),
                ),
            )
        else:
            bounds = reach[0]
        best = int(np.argmax(total))
        if total[best] > found:
            found = float(total[best])
            where = (float(cells[best, 0]), float(cells[best, 1]))
    return Furthest(max(found, ceiling), *where)


def _paired(a: _Targets, b: _Targets, cells: np.ndarray) -> np.ndarray:
    """How great, at most, the sum of any point of each cell (middle x, y,
    half width, half height) is, of its distances to its nearest target of
    `a` and of `b`: the least, over pairs of targets that every point of
    the diffusion sees, one of each, of the greatest at the cell's corners
    of the two's distances together, as that sum is convex; of the
    `_PAIRED` of each that are nearest the corners, as any pair bounds it.
    math.inf where either sees none from everywhere. Between two tap rows,
    where a point's distances to the two trade off along the line between
    them, this is the sum's, where each one's bound added is more by the
    cell's height."""
    picked: list[np.ndarray] = []
    for targets in (a, b):
        far = targets.from_corners(cells)
        if not far.shape[2]:
            return np.full(len(cells), math.inf)
        k = min(_PAIRED, far.shape[2])
        # The k nearest, ties by index.
        nearest = np.argsort(far.max(axis=0), axis=1, kind="stable")[:, :k]
        picked.append(np.take_along_axis(far, nearest[None, :, :], axis=2))
    sums = picked[0][:, :, :, None] + picked[1][:, :, None, :]
    return sums.max(axis=0).min(axis=(1, 2))


@dataclass(frozen=True)
class _Targets:
    """The contacts and bend points of a field that a diffusion's points
    may be nearest, each with whether every point of the diffusion sees it,
    so that a segment to it needn't be tested."""

    field: _Field
    contacts: np.ndarray
    corners: np.ndarray
    reach: np.ndarray
    seen_contacts: np.ndarray
    seen_corners: np.ndarray

    @staticmethod
    def every(field: _Field) -> _Targets:
        """All of `field`'s, none taken as seen."""
        return _Targets(
            field,
            field.contacts,
            field.corners,
            field.reach,
            np.zeros(len(field.contacts), dtype=bool),
            np.zeros(len(field.corners), dtype=bool),
        )

    def near(self, diffusion: Rect, bound: float) -> _Targets:
        """Those that a point of `diffusion` no further than `bound` from
        its nearest can be nearest: each contact within `bound` of the
        diffusion, and each bend point that is, with its own distance; with
        whether every point of the diffusion sees each, which it does where
        nothing blocks the box around both."""
        d = diffusion
        region = self.field.region
        c = self.contacts
        gap_x = np.maximum(0, np.maximum(c[:, 0] - d.x1, d.x0 - c[:, 2]))
        gap_y = np.maximum(0, np.maximum(c[:, 1] - d.y1, d.y0 - c[:, 3]))
        c = c[_length(gap_x, gap_y) <= bound]
        v = self.corners
        gap_x = np.maximum(0, np.maximum(v[:, 0] - d.x1, d.x0 - v[:, 0]))
        gap_y = np.maximum(0, np.maximum(v[:, 1] - d.y1, d.y0 - v[:, 1]))
        kept = _length(gap_x, gap_y) + self.reach <= bound
        v = v[kept]

        def seen(x0: float, y0: float, x1: float, y1: float) -> bool:
            return region.clear(
                (min(d.x0, x0), min(d.y0, y0), max(d.x1, x1), max(d.y1, y1))
            )

        return _Targets(
            self.field,
            c,
            v,
            self.reach[kept],
            np.array([seen(*row) for row in c], dtype=bool).reshape(-1),
            np.array([seen(x, y, x, y) for x, y in v], dtype=bool).reshape(-1),
        )

    def within(self, cells: np.ndarray, reach: float) -> _Targets:
        """Those within `reach` of the box around `cells` (middle x, y, half
        width, half height), of which each of their points' nearest is one
        where none of them is further than `reach` from its nearest."""
        x0 = float((cells[:, 0] - cells[:, 2]).min()) - reach
        x1 = float((cells[:, 0] + cells[:, 2]).max()) + reach
        y0 = float((cells[:, 1] - cells[:, 3]).min()) - reach
        y1 = float((cells[:, 1] + cells[:, 3]).max()) + reach
        c, v = self.contacts, self.corners
        contacts = (c[:, 2] >= x0) & (c[:, 0] <= x1) & (c[:, 3] >= y0) & (c[:, 1] <= y1)
        corners = (v[:, 0] >= x0) & (v[:, 0] <= x1) & (v[:, 1] >= y0) & (v[:, 1] <= y1)
        return _Targets(
            self.field,
            c[contacts],
            v[corners],
            self.reach[corners],
            self.seen_contacts[contacts],
            self.seen_corners[corners],
        )

    def evaluate(self, px: np.ndarray, py: np.ndarray) -> np.ndarray:
        """Each point's distance to the nearest contact along paths in the
        region: straight to a contact that it sees, or to a bend point that
        it sees and on from there; math.inf where it reaches none."""
        field = self.field
        best = np.full(px.shape, math.inf)
        if len(self.contacts):
            direct = field.straight(px, py, self.contacts)
            test = ~self.seen_contacts
            if test.any():
                nx, ny = field.nearest(px, py, self.contacts[test])
                seen = field.seen(px, py, nx, ny)
                direct[:, test] = np.where(seen, direct[:, test], math.inf)
            best = np.minimum(best, direct.min(axis=1))
        if len(self.corners):
            shape = (len(px), len(self.corners))
            vx = np.broadcast_to(self.corners[None, :, 0], shape)
            vy = np.broadcast_to(self.corners[None, :, 1], shape)
            via = _length(px[:, None] - vx, py[:, None] - vy) + self.reach[None, :]
            test = ~self.seen_corners
            if test.any():
                seen = field.seen(px, py, vx[:, test], vy[:, test])
                via[:, test] = np.where(seen, via[:, test], math.inf)
            best = np.minimum(best, via.min(axis=1))
        return best

    def from_corners(self, cells: np.ndarray) -> np.ndarray:
        """How far each target that every point of the diffusion sees is
        from each corner of each cell (middle x, y, half width, half
        height): straight to a contact, or to a bend point and on from
        there; (4, cells, targets)."""
        contacts = self.contacts[self.seen_contacts]
        v = self.corners[self.seen_corners]
        reach = self.reach[self.seen_corners]
        far: list[np.ndarray] = []
        for sx, sy in ((-1, -1), (-1, 1), (1, -1), (1, 1)):
            x = cells[:, 0] + sx * cells[:, 2]
            y = cells[:, 1] + sy * cells[:, 3]
            far.append(
                np.concatenate(
                    [
                        self.field.straight(x, y, contacts),
                        _length(x[:, None] - v[None, :, 0], y[:, None] - v[None, :, 1])
                        + reach[None, :],
                    ],
                    axis=1,
                )
            )
        return np.stack(far)

    def bound(self, cells: np.ndarray) -> np.ndarray:
        """How far, at most, any point of each cell (middle x, y, half width,
        half height) is from its nearest target: the least, over the targets
        that every point of the diffusion sees, of the greatest distance of
        the cell's corners from it, as a point's distance from a rectangle,
        or from a bend point and on, is convex, so greatest at a corner;
        math.inf where no target is seen from everywhere. Near a furthest
        point between two contacts, this is far nearer the truth than the
        middle's distance and the half diagonal."""
        far = self.from_corners(cells)
        if not far.shape[2]:
            return np.full(len(cells), math.inf)
        return far.max(axis=0).min(axis=1)


def _halved(cells: np.ndarray) -> np.ndarray:
    """Each cell (middle x, y, half width, half height) cut in two across
    its longer side."""
    wide = cells[:, 2] >= cells[:, 3]
    halves = cells.copy()
    halves[:, 2] = np.where(wide, cells[:, 2] / 2, cells[:, 2])
    halves[:, 3] = np.where(wide, cells[:, 3], cells[:, 3] / 2)
    dx = np.where(wide, halves[:, 2], 0.0)
    dy = np.where(wide, 0.0, halves[:, 3])
    low = halves.copy()
    low[:, 0] -= dx
    low[:, 1] -= dy
    high = halves.copy()
    high[:, 0] += dx
    high[:, 1] += dy
    return np.concatenate([low, high])
