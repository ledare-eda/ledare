"""Rectangles and transformations in integer nanometers."""

from __future__ import annotations

import itertools
from collections.abc import Iterable
from dataclasses import dataclass

from ic.ledare.layout import cell_pb2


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
        overlap."""
        dx = max(0, other.x0 - self.x1, self.x0 - other.x1)
        dy = max(0, other.y0 - self.y1, self.y0 - other.y1)
        return float((dx * dx + dy * dy) ** 0.5)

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
