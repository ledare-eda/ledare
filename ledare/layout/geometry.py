# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rectangles and transformations in integer nanometers.

`Rect`, an axis-aligned rectangle, x0 < x1 and y0 < y1, and `Transform`, a
GDS reference's mirror, turn and move, are the extension's types,
ledare.layout._core's, whose logic is the crate `geometry` (geometry.rs):
frozen values, made, compared, hashed, ordered (`Rect`), written by `repr`
and matched by their fields, as the dataclasses that they replace were
(proposals/layout_in_rust.md, step 2). Their edges and offsets are ints of
64 bits, where a dataclass's held any int: one past them is refused where a
value would hold it, made or computed (OverflowError), as no layout reaches,
and a float is refused; a length, an area or a point is Python's exact int at
any size (decisions/layout_library.md, "A value type's data may be in both
languages, ..."). The
algorithms over many rectangles (`encloses`, `union_area`, `covered`,
`regions`, `Region` and `joined`) are the crate's too, which this module
calls through ledare.layout._core (proposals/done/rows_in_rust.md, step 6),
giving it the `Rect`s as they are.
"""

from __future__ import annotations

from collections.abc import Hashable, Iterable, Sequence
from typing import Literal

from ledare.layout import _core
from ledare.layout._core import Rect as Rect
from ledare.layout._core import Transform as Transform

# How a rectangle lies against a region, the union of some rectangles, as a
# channel or a resistor's strip against the n-wells (`Region.lying`):
# wholly in it, wholly out of it, or across its edge.
Within = Literal["in", "out", "across"]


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
