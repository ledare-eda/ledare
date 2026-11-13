"""Rectangles and transformations in integer nanometers."""

from __future__ import annotations

import itertools
import math
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from typing import Literal

from ic.ledare.layout import cell_pb2

# How a rectangle lies against a region, the union of some rectangles, as a
# channel or a resistor's strip against the n-wells (`within`): wholly in
# it, wholly out of it, or across its edge.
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


def _grid(rects: Sequence[Rect], *more: Rect) -> tuple[list[int], list[int]]:
    """The x and y edges of `rects` and `more`, sorted, with a margin."""
    every = [*rects, *more]
    xs = sorted({e for r in every for e in (r.x0, r.x1)})
    ys = sorted({e for r in every for e in (r.y0, r.y1)})
    return [xs[0] - 1, *xs, xs[-1] + 1], [ys[0] - 1, *ys, ys[-1] + 1]


def encloses(ring: Sequence[Rect], inner: Rect) -> bool:
    """Whether the union of `ring` encloses `inner`: no path from beyond
    them all reaches it without crossing them, a gap as narrow as a
    corner's point being a path (the cells beside one another, corners
    too, joined)."""
    if not ring:
        return False
    xs, ys = _grid(ring, inner)
    nx, ny = len(xs) - 1, len(ys) - 1

    def covered(i: int, j: int) -> bool:
        cx, cy = (xs[i] + xs[i + 1]) / 2, (ys[j] + ys[j + 1]) / 2
        return any(r.x0 < cx < r.x1 and r.y0 < cy < r.y1 for r in ring)

    seen = {(0, 0)}
    stack = [(0, 0)]
    while stack:
        i, j = stack.pop()
        for di in (-1, 0, 1):
            for dj in (-1, 0, 1):
                k, m = i + di, j + dj
                if 0 <= k < nx and 0 <= m < ny and (k, m) not in seen:
                    if not covered(k, m):
                        seen.add((k, m))
                        stack.append((k, m))
    for i in range(nx):
        for j in range(ny):
            cx, cy = (xs[i] + xs[i + 1]) / 2, (ys[j] + ys[j + 1]) / 2
            if inner.x0 < cx < inner.x1 and inner.y0 < cy < inner.y1:
                if (i, j) in seen:
                    return False
    return True


def union_area(rects: Iterable[Rect]) -> int:
    """The area that `rects` cover together, each point once."""
    rects = list(rects)
    xs = sorted({r.x0 for r in rects} | {r.x1 for r in rects})
    area = 0
    for x0, x1 in itertools.pairwise(xs):
        spans = sorted((r.y0, r.y1) for r in rects if r.x0 <= x0 and r.x1 >= x1)
        covered, top = 0, None
        for y0, y1 in spans:
            if top is None or y0 >= top:
                covered += y1 - y0
                top = y1
            elif y1 > top:
                covered += y1 - top
                top = y1
        area += covered * (x1 - x0)
    return area


def covered(rect: Rect, actual: Sequence[Rect]) -> bool:
    """Whether the union of `actual` covers `rect` exactly, however its
    conductors are fractured or coalesced."""
    missing = [rect]
    for shape in actual:
        remains = []
        for r in missing:
            if not r.overlaps(shape):
                remains.append(r)
                continue
            x0, x1 = max(r.x0, shape.x0), min(r.x1, shape.x1)
            y0, y1 = max(r.y0, shape.y0), min(r.y1, shape.y1)
            if r.x0 < x0:
                remains.append(Rect(r.x0, r.y0, x0, r.y1))
            if x1 < r.x1:
                remains.append(Rect(x1, r.y0, r.x1, r.y1))
            if r.y0 < y0:
                remains.append(Rect(x0, r.y0, x1, y0))
            if y1 < r.y1:
                remains.append(Rect(x0, y1, x1, r.y1))
        missing = remains
        if not missing:
            return True
    return not missing


def within(rect: Rect, region: Sequence[Rect]) -> Within:
    """How `rect` lies against the union of `region`: wholly in it, wholly
    out of it, or across its edge. A side on the region's edge isn't
    across it."""
    near = [r for r in region if r.overlaps(rect)]
    if not near:
        return "out"
    return "in" if covered(rect, near) else "across"


def regions(rects: Sequence[Rect]) -> list[list[int]]:
    """`rects`' indices grouped by touch, transitively, as shapes of one
    layer join (`Rect.touches`): each group in the order of its first
    index, the groups in the order of theirs."""
    parent = list(range(len(rects)))

    def find(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, a in enumerate(rects):
        for j in range(i):
            if a.touches(rects[j]):
                parent[find(i)] = find(j)
    groups: dict[int, list[int]] = {}
    for i in range(len(rects)):
        groups.setdefault(find(i), []).append(i)
    return sorted(groups.values())


class Region:
    """The union of some rectangles, a layer's shapes as the n-wells, and
    the connected parts that they make, those that touch, transitively
    (`regions`): where a rectangle lies against it, and which part holds
    it."""

    def __init__(self, rects: Iterable[Rect]) -> None:
        self.rects = list(rects)
        self._first = {i: group[0] for group in regions(self.rects) for i in group}

    def lying(self, rect: Rect) -> tuple[Within, int | None]:
        """How `rect` lies against the union (`within`) and, where it lies
        in it, the connected part that holds it, by the index of that
        part's first rectangle; None where it doesn't."""
        where = within(rect, self.rects)
        if where != "in":
            return where, None
        first = next(i for i, r in enumerate(self.rects) if r.overlaps(rect))
        return where, self._first[first]


def joined(a: Rect, b: Rect, actual: Sequence[Rect]) -> bool:
    """Whether `a` and `b` are parts of one conductor of `actual`: they
    touch, or `actual` fills the gap between their facing sides.

    Only the gap between them is checked, not their bounding rectangle,
    which would refuse T- and L-shaped unions, such as a wire's end beside
    a strap while both stand on one continuous rail; a notch that nothing
    fills still fails.
    """
    if a.touches(b):
        return True
    x0, x1 = max(a.x0, b.x0), min(a.x1, b.x1)
    y0, y1 = max(a.y0, b.y0), min(a.y1, b.y1)
    if x0 < x1:
        return covered(Rect(x0, min(a.y1, b.y1), x1, max(a.y0, b.y0)), actual)
    if y0 < y1:
        return covered(Rect(min(a.x1, b.x1), y0, max(a.x0, b.x0), y1), actual)
    return covered(a.union(b), actual)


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

    def _linear(self, x: int, y: int) -> tuple[int, int]:
        px, py = self.point(x, y)
        return px - self.x, py - self.y
