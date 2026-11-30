# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Direct HugeM boundary fixtures at the inclusive 3 um threshold."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A.fixtures import box


def direct(metal: str, gap: float, width: float = 3.0) -> gdstk.Cell:
    """Separate a square HugeM plate from a plain metal island."""
    cell = gdstk.Cell("direct")
    box(cell, metal, (-width, 0, 0, width))
    box(cell, metal, (gap, 0.75, gap + 1, 1.75))
    return cell


def island_in_hole(metal: str) -> gdstk.Cell:
    """A small empty annulus whose island triggers ordinary metal spacing."""
    cell = gdstk.Cell("island_in_hole")
    for rect in (
        (0, 0, 2, 0.76),
        (0, 1.24, 2, 2),
        (0, 0.76, 0.76, 1.24),
        (1.24, 0.76, 2, 1.24),
    ):
        box(cell, metal, rect)
    box(cell, metal, (0.84, 0.84, 1.16, 1.16))
    return cell
