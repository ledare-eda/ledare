# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""P+ and N+ diffusion punch-through spacing fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def pplus_margin(value: float, *, hvi: bool = False, uhvi: bool = False) -> gdstk.Cell:
    """Place P+ diffusion close to the edge of a contacted N-well."""
    cell = gdstk.Cell("pplus_margin")
    f.box(cell, "well", (0, 0, 10, 10))
    f.support_tap(cell, 7, 7, True)
    f.box(cell, "diff", (value, 2, value + 1, 3))
    f.box(cell, "psdm", (value - 0.125, 1.875, value + 1.125, 3.125))
    if hvi:
        f.box(cell, "hvi", (-1, -1, 11, 11))
    if uhvi:
        f.box(cell, "uhvi", (-1, -1, 11, 11))
    return cell


def nplus_gap(value: float) -> gdstk.Cell:
    """Place N+ diffusion outside a contacted N-well."""
    cell = gdstk.Cell("nplus_gap")
    f.box(cell, "well", (0, 0, 10, 10))
    f.support_tap(cell, 7, 7, True)
    f.box(cell, "diff", (-1 - value, 2, -value, 3))
    f.box(cell, "nsdm", (-1 - value - 0.125, 1.875, -value + 0.125, 3.125))
    return cell
