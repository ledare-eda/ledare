# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn photo-diode masks and neighboring deep wells."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def width(value: float) -> gdstk.Cell:
    cell = gdstk.Cell("photo_width")
    cell.add(gdstk.rectangle((0, 0), (value, 8), layer=81, datatype=81))
    return cell


def photo_pair(gap: float) -> gdstk.Cell:
    cell = gdstk.Cell("photo_pair")
    for x in (0, 3 + gap):
        cell.add(gdstk.rectangle((x, 0), (x + 3, 8), layer=81, datatype=81))
    return cell


def photo_deep_well(gap: float, overlap_own_well: bool = False) -> gdstk.Cell:
    cell = width(3)
    if overlap_own_well:
        cell.add(gdstk.rectangle((0, 0), (3, 8), layer=64, datatype=18))
        f.box(cell, "well", (-0.4, -0.4, 3.4, 8.4))
        f.support_tap(cell, 0.5, 0.5, True)
    x = 3 + gap
    cell.add(gdstk.rectangle((x, 0), (x + 6, 8), layer=64, datatype=18))
    f.box(cell, "well", (x - 0.4, -0.4, x + 6.4, 8.4))
    f.support_tap(cell, x + 1, 1, True)
    return cell


def photo_well_pair(gap: float) -> gdstk.Cell:
    """Inset PHOTO marks pass while the two DNWELLs approach."""
    cell = gdstk.Cell("photo_well_pair")
    for x in (0, 4 + gap):
        cell.add(gdstk.rectangle((x, 0), (x + 4, 8), layer=64, datatype=18))
        cell.add(gdstk.rectangle((x + 0.5, 0.5), (x + 3.5, 7.5), layer=81, datatype=81))
    return cell


def photo_well_other(gap: float) -> gdstk.Cell:
    """An inset PHOTO mark sits in the first of two deep wells."""
    cell = gdstk.Cell("photo_well_other")
    for x in (0, 4 + gap):
        cell.add(gdstk.rectangle((x, 0), (x + 4, 8), layer=64, datatype=18))
    cell.add(gdstk.rectangle((0.5, 0.5), (3.5, 7.5), layer=81, datatype=81))
    return cell


def photo_nwell_width(value: float) -> gdstk.Cell:
    """An N-well stripe in a marked photo deep well."""
    cell = gdstk.Cell("photo_nwell_width")
    cell.add(gdstk.rectangle((-2, -2), (4, 10), layer=64, datatype=18))
    cell.add(gdstk.rectangle((0, 0), (3, 8), layer=81, datatype=81))
    f.box(cell, "well", (0.5, 0.5, 0.5 + value, 7.5))
    return cell
