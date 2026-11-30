# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""MiM geometries for the Magic retirement cases."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A.fixtures import box


def plate(bottom_right: float = 2.2) -> gdstk.Cell:
    """A 2 um square plate and a bottom metal with a movable right edge."""
    cell = gdstk.Cell("plate")
    box(cell, "cap", (0, 0, 2, 2))
    box(cell, "m3", (-0.2, -0.2, bottom_right, 2.2))
    return cell


def top_cut(right: float) -> gdstk.Cell:
    """Move a via3 through the plate's right boundary, preserving metals."""
    cell = plate()
    cell.name = "top_cut"
    cell.add(gdstk.rectangle((right - 0.2, 0.8), (right, 1.0), layer=70, datatype=44))
    cell.add(
        gdstk.rectangle((right - 0.4, 0.6), (right + 0.2, 1.2), layer=71, datatype=20)
    )
    return cell


def lower_cut(space: float) -> gdstk.Cell:
    """Put a fully metallized via2 beside, or across, the top plate."""
    cell = plate(2.6)
    cell.name = "lower_cut"
    x = 2 + space
    cell.add(gdstk.rectangle((x, 0.8), (x + 0.2, 1.0), layer=69, datatype=44))
    box(cell, "m2", (-0.2, -0.2, 2.6, 2.2))
    return cell
