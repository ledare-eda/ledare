# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Named VPP-cell LI width and spacing at the published 140 nm figure."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as base


def width(width: float, *, core: bool = False) -> gdstk.Cell:
    """A named VPP child with one isolated LI rectangle."""
    cell = gdstk.Cell("s8rf2_xcmvpp_hd5_probe")
    base.box(cell, "li", (0, 0, width, 1))
    if core:
        cell.add(gdstk.rectangle((-0.5, -0.5), (2, 2), layer=81, datatype=2))
    return cell


def spacing(gap: float, *, core: bool = False) -> gdstk.Cell:
    """Two wide LI rectangles in the same named VPP child."""
    cell = gdstk.Cell("s8rf2_xcmvpp_hd5_probe")
    base.box(cell, "li", (0, 0, 0.3, 1))
    base.box(cell, "li", (0.3 + gap, 0, 0.6 + gap, 1))
    if core:
        cell.add(gdstk.rectangle((-0.5, -0.5), (2, 2), layer=81, datatype=2))
    return cell
