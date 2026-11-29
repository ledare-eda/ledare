# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The index and the disjoint sets with which a layout's checks find and
join shapes: rectangles by the squares of a grid that they overlap
(`Index`), and disjoint sets over indices (`Sets`), which the
electromigration check (ledare/signoff/electromigration) reads.
`Layout.finish`'s connectivity, once connectivity.py's, is the crate
`connectivity`, which has its own (finish/connectivity.rs)."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterator

from ledare.layout.geometry import Rect

# The size of the squares that the index sorts shapes into, in nm.
_BUCKET = 2000


class Index:
    """Shapes, by an index of the caller's, by the squares of a grid that
    they overlap."""

    def __init__(self) -> None:
        self._buckets: dict[tuple[int, int], list[int]] = defaultdict(list)

    @staticmethod
    def _squares(rect: Rect) -> Iterator[tuple[int, int]]:
        for i in range(rect.x0 // _BUCKET, rect.x1 // _BUCKET + 1):
            for j in range(rect.y0 // _BUCKET, rect.y1 // _BUCKET + 1):
                yield i, j

    def add(self, index: int, rect: Rect) -> None:
        """Adds shape `index` over `rect`."""
        for square in self._squares(rect):
            self._buckets[square].append(index)

    def near(self, rect: Rect) -> set[int]:
        """The shapes that share a square of the grid with `rect`,
        overlapping it or not: a set, in no stated order, which a caller
        whose answer depends on the order sorts."""
        found: set[int] = set()
        for square in self._squares(rect):
            found.update(self._buckets.get(square, ()))
        return found


class Sets:
    """Disjoint sets of the integers from 0, `count` of them to begin with,
    and one more at each `new`. Each set's representative is its least
    member, whatever the order of the unions."""

    def __init__(self, count: int = 0) -> None:
        self._parent = list(range(count))

    def new(self) -> int:
        """A set of one more integer, which it returns."""
        self._parent.append(len(self._parent))
        return len(self._parent) - 1

    def find(self, i: int) -> int:
        """The representative of `i`'s set: its least member."""
        root = i
        while self._parent[root] != root:
            root = self._parent[root]
        while self._parent[i] != root:
            self._parent[i], i = root, self._parent[i]
        return root

    def union(self, a: int, b: int) -> None:
        """Joins the sets of `a` and `b`."""
        a, b = self.find(a), self.find(b)
        if a != b:
            self._parent[max(a, b)] = min(a, b)
