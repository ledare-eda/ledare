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
grouping of many rectangles by touch (`regions`) is the crate's too, which
this module calls through ledare.layout._core (proposals/done/rows_in_rust.md,
step 6), giving it the `Rect`s as they are.
"""

from __future__ import annotations

from collections.abc import Hashable, Sequence
from typing import Literal

from ledare.layout import _core
from ledare.layout._core import Rect as Rect
from ledare.layout._core import Transform as Transform

# How a rectangle lies against a region, the union of some rectangles, as a
# channel against the n-wells (the crate `geometry`'s `within`): wholly in
# it, wholly out of it, or across its edge.
Within = Literal["in", "out", "across"]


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
