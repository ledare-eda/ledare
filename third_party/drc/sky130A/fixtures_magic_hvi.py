# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn HVI to N-well boundary fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def hvi_well(space: float, *, coincident: bool = False) -> gdstk.Cell:
    """Place a valid contacted well near an HVI marking rectangle."""
    cell = gdstk.Cell("hvi_well")
    f.box(cell, "well", (0, 0, 4, 4))
    f.support_tap(cell, 1, 1, True)
    f.box(cell, "hvi", (0, 0, 4, 4) if coincident else (4 + space, 0, 8 + space, 4))
    return cell
