"""Rectangles and transformations in integer nanometers.

`Rect` and `Transform` are Python's values. The algorithms over many
rectangles (`encloses`, `union_area`, `covered`, `regions`, `Region` and
`joined`) are computed in Rust, by the crate `geometry`
(geometry.rs), which this module calls through ledare.layout._core
(proposals/done/rows_in_rust.md, step 6), giving it the `Rect`s as they are.
"""

from __future__ import annotations

import math
from collections.abc import Hashable, Iterable, Sequence
from dataclasses import dataclass
from typing import Literal

from ledare.layout import _core, cell_pb2

# How a rectangle lies against a region, the union of some rectangles, as a
# channel or a resistor's strip against the n-wells (`Region.lying`):
# wholly in it, wholly out of it, or across its edge.
Within = Literal["in", "out", "across"]


@dataclass(frozen=True, order=True)
class Rect:
    """An axis-aligned rectangle, in nm: x0 < x1 and y0 < y1."""

    x0: int
    y0: int
    x1: int
    y1: int

    def __post_init__(self) -> None:
        if not (self.x0 < self.x1 and self.y0 < self.y1):
            raise ValueError(f"empty rectangle {self}")

    @staticmethod
    def centered(x: int, y: int, width: int, height: int) -> Rect:
        """A rectangle of the given size, centred on (x, y). Odd sizes put the
        extra nanometer on the high side."""
        return Rect(
            x - width // 2,
            y - height // 2,
            x - width // 2 + width,
            y - height // 2 + height,
        )

    @staticmethod
    def bounding(rects: Iterable[Rect]) -> Rect:
        """The smallest rectangle containing all of `rects`."""
        rects = list(rects)
        if not rects:
            raise ValueError("no rectangles to bound")
        return Rect(
            min(r.x0 for r in rects),
            min(r.y0 for r in rects),
            max(r.x1 for r in rects),
            max(r.y1 for r in rects),
        )

    @property
    def width(self) -> int:
        return self.x1 - self.x0

    @property
    def height(self) -> int:
        return self.y1 - self.y0

    @property
    def area(self) -> int:
        return self.width * self.height

    @property
    def cx(self) -> int:
        """The centre's x, rounded down."""
        return (self.x0 + self.x1) // 2

    @property
    def cy(self) -> int:
        """The centre's y, rounded down."""
        return (self.y0 + self.y1) // 2

    def moved(self, dx: int, dy: int) -> Rect:
        return Rect(self.x0 + dx, self.y0 + dy, self.x1 + dx, self.y1 + dy)

    def grown(self, by: int, y: int | None = None) -> Rect:
        """The rectangle grown by `by` on every side, or by `by` left and
        right and `y` at the top and bottom."""
        dy = by if y is None else y
        return Rect(self.x0 - by, self.y0 - dy, self.x1 + by, self.y1 + dy)

    def union(self, other: Rect) -> Rect:
        """The bounding rectangle of both."""
        return Rect(
            min(self.x0, other.x0),
            min(self.y0, other.y0),
            max(self.x1, other.x1),
            max(self.y1, other.y1),
        )

    def overlaps(self, other: Rect) -> bool:
        """Whether the rectangles share area."""
        return (
            self.x0 < other.x1
            and other.x0 < self.x1
            and self.y0 < other.y1
            and other.y0 < self.y1
        )

    def touches(self, other: Rect) -> bool:
        """Whether the rectangles share area or a stretch of edge, which
        joins shapes on one layer. Corners alone don't."""
        x = min(self.x1, other.x1) - max(self.x0, other.x0)
        y = min(self.y1, other.y1) - max(self.y0, other.y0)
        return x >= 0 and y >= 0 and (x > 0 or y > 0)

    def contains(self, other: Rect) -> bool:
        return (
            self.x0 <= other.x0
            and self.y0 <= other.y0
            and other.x1 <= self.x1
            and other.y1 <= self.y1
        )

    def distance(self, other: Rect) -> float:
        """The Euclidean distance between the rectangles; 0 if they touch or
        overlap: the square root of `squared_distance`, correctly rounded,
        as another language computes it too (math.sqrt, where `** 0.5` is
        libm's pow, which needn't be)."""
        return math.sqrt(self.squared_distance(other))

    def squared_distance(self, other: Rect) -> int:
        """The square of `distance`, exact: what a comparison of the
        distance with a length in whole nm reads, `d * d` for `d`."""
        dx = max(0, other.x0 - self.x1, self.x0 - other.x1)
        dy = max(0, other.y0 - self.y1, self.y0 - other.y1)
        return dx * dx + dy * dy

    def proto(self) -> cell_pb2.Rect:
        return cell_pb2.Rect(x0=self.x0, y0=self.y0, x1=self.x1, y1=self.y1)

    @staticmethod
    def of(rect: cell_pb2.Rect) -> Rect:
        return Rect(rect.x0, rect.y0, rect.x1, rect.y1)

    def __str__(self) -> str:
        return (
            f"({self.x0 / 1000:g}, {self.y0 / 1000:g})-"
            f"({self.x1 / 1000:g}, {self.y1 / 1000:g}) um"
        )


def encloses(ring: Sequence[Rect], inner: Rect) -> bool:
    """Whether the union of `ring` encloses `inner`: no path from beyond
    them all reaches it without crossing them, a gap as narrow as a
    corner's point being a path (the cells beside one another, corners
    too, joined). The Rust compares each cell's doubled midpoint, an int,
    where Python compared the midpoint as a float: the same answer for
    every edge within 2^52 nm of the origin, beyond which the float
    rounded."""
    return _core.encloses(ring, inner)


def union_area(rects: Iterable[Rect]) -> int:
    """The area that `rects` cover together, each point once."""
    return _core.union_area(rects)


def covered(rect: Rect, actual: Iterable[Rect]) -> bool:
    """Whether the union of `actual` covers `rect` exactly, however its
    conductors are fractured or coalesced. `actual` is read no further
    than to where it does."""
    return _core.covered(rect, actual)


# The answers of `Region.lying` by the index that the Rust gives them.
_WITHIN: tuple[Within, Within, Within] = ("in", "out", "across")


def regions(rects: Sequence[Rect]) -> list[list[int]]:
    """`rects`' indices grouped by touch, transitively, as shapes of one
    layer join (`Rect.touches`): each group in the order of its first
    index, the groups in the order of theirs."""
    return _core.regions(rects)


def regions_by(rects: Sequence[Rect], keys: Sequence[Hashable | None]) -> list[int]:
    """Each of `rects`' region among those of its key, `keys`' each, as
    `regions` groups them, by the index in `rects` of the region's first
    rectangle: as a layer's shapes of one net join. A rectangle whose key
    is None, as a shape without a net, is a region of its own."""
    by: dict[Hashable, list[int]] = {}
    for i, key in enumerate(keys):
        if key is not None:
            by.setdefault(key, []).append(i)
    first = list(range(len(rects)))
    for members in by.values():
        for group in regions([rects[i] for i in members]):
            for k in group:
                first[members[k]] = members[group[0]]
    return first


class Region:
    """The union of some rectangles, a layer's shapes as the n-wells, and
    the connected parts that they make, those that touch, transitively
    (`regions`): where a rectangle lies against it, and which part holds
    it."""

    def __init__(self, rects: Iterable[Rect]) -> None:
        self.rects = list(rects)
        self._region = _core.Region(self.rects)

    def lying(self, rect: Rect) -> tuple[Within, int | None]:
        """How `rect` lies against the union (geometry.rs's `within`: a side
        on its edge isn't across it) and, where it lies in it, the
        connected part that holds it, by the index of that part's first
        rectangle; None where it doesn't."""
        where, part = self._region.lying(rect)
        return _WITHIN[where], part


def joined(a: Rect, b: Rect, actual: Sequence[Rect]) -> bool:
    """Whether `a` and `b` are parts of one conductor of `actual`: they
    touch, or `actual` fills the gap between their facing sides.

    Only the gap between them is checked, not their bounding rectangle,
    which would refuse T- and L-shaped unions, such as a wire's end beside
    a strap while both stand on one continuous rail; a notch that nothing
    fills still fails.
    """
    return _core.joined(a, b, actual)


@dataclass(frozen=True)
class Transform:
    """Mirroring about the x axis (if `mirror`), then rotating
    counterclockwise by `rotation` degrees (0, 90, 180 or 270), then moving by
    (x, y): the transformation of a GDS reference."""

    x: int = 0
    y: int = 0
    rotation: int = 0
    mirror: bool = False

    def __post_init__(self) -> None:
        if self.rotation not in (0, 90, 180, 270):
            raise ValueError(f"rotation must be a multiple of 90, not {self.rotation}")

    def point(self, x: int, y: int) -> tuple[int, int]:
        if self.mirror:
            y = -y
        for _ in range(self.rotation // 90):
            x, y = -y, x
        return x + self.x, y + self.y

    def rect(self, rect: Rect) -> Rect:
        ax, ay = self.point(rect.x0, rect.y0)
        bx, by = self.point(rect.x1, rect.y1)
        return Rect(min(ax, bx), min(ay, by), max(ax, bx), max(ay, by))

    def then(self, outer: Transform) -> Transform:
        """This transformation followed by `outer`."""
        # Compose the linear parts by their effect on the unit vectors.
        ex = outer._linear(*self._linear(1, 0))
        ey = outer._linear(*self._linear(0, 1))
        mirror = ex[0] * ey[1] - ex[1] * ey[0] < 0
        # The rotation that takes (1, 0) to ex, after the mirror (which keeps
        # (1, 0)).
        rotation = {(1, 0): 0, (0, 1): 90, (-1, 0): 180, (0, -1): 270}[ex]
        x, y = outer.point(self.x, self.y)
        return Transform(x, y, rotation, mirror)

    def inverse(self) -> Transform:
        """The transformation that undoes this one: it takes where this one
        puts a point back to the point."""
        # Mirroring then rotating by r is undone by rotating by -r, then
        # mirroring, which is mirroring, then rotating by r.
        linear = Transform(
            0, 0, self.rotation if self.mirror else -self.rotation % 360, self.mirror
        )
        x, y = linear.point(-self.x, -self.y)
        return Transform(x, y, linear.rotation, linear.mirror)

    def _linear(self, x: int, y: int) -> tuple[int, int]:
        px, py = self.point(x, y)
        return px - self.x, py - self.y
