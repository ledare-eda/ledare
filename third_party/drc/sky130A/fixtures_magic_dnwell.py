# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn-mask deep N-well crossing fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def pdiff_boundary(overhang: float) -> gdstk.Cell:
    """Place P+ DIFF inside a contacted N-well, crossing DNWELL by overhang."""
    cell = gdstk.Cell("pdiff_boundary")
    f.box(cell, "well", (-10, -10, 20, 20))
    cell.add(gdstk.rectangle((-5, -5), (15, 15), layer=64, datatype=18))
    f.support_tap(cell, -8, -8, True)
    f.box(cell, "diff", (14.5, 0, 15 + overhang, 1))
    f.box(cell, "psdm", (14.375, -0.125, 15.125 + overhang, 1.125))
    return cell


def deep_well_pair(space: float, *, vhvi: bool, uhvi: bool = False) -> gdstk.Cell:
    """Place two minimum-width DNWELLs at a controlled edge distance."""
    cell = gdstk.Cell("deep_well_pair")
    cell.add(gdstk.rectangle((0, 0), (3, 3), layer=64, datatype=18))
    cell.add(gdstk.rectangle((3 + space, 0), (6 + space, 3), layer=64, datatype=18))
    if vhvi:
        cell.add(gdstk.rectangle((-1, -1), (7 + space, 4), layer=74, datatype=21))
    if uhvi:
        f.box(cell, "uhvi", (-1, -1, 7 + space, 4))
    return cell
