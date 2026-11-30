# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Specimens for Magic declarations omitted from the old ledger."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def core_cuts(gap: float) -> gdstk.Cell:
    cell = gdstk.Cell("core_cuts")
    cell.add(gdstk.rectangle((-1, -1), (2, 1), layer=81, datatype=2))
    for x in (0, 0.17 + gap):
        f.box(cell, "licon", (x, 0, x + 0.17, 0.17))
        f.box(cell, "poly", (x - 0.1, -0.1, x + 0.27, 0.27))
        f.box(cell, "li", (x - 0.08, -0.08, x + 0.25, 0.25))
    return cell


def lv_mv(gap: float, *, p_type: bool) -> gdstk.Cell:
    cell = gdstk.Cell("lv_mv")
    for x in (0, 1 + gap):
        f.box(cell, "diff", (x, 0, x + 1, 1))
        f.box(cell, "psdm" if p_type else "nsdm", (x - 0.15, -0.15, x + 1.15, 1.15))
    cell.add(gdstk.rectangle((-0.3, -0.3), (1.3, 1.3), layer=75, datatype=20))
    if p_type:
        f.box(cell, "well", (-0.5, -0.5, 2 + gap + 0.5, 1.5))
    return cell


def hv_diode(gap: float) -> gdstk.Cell:
    cell = gdstk.Cell("hv_diode")
    for x in (0, 1 + gap):
        f.box(cell, "diff", (x, 0, x + 1, 1))
        f.box(cell, "nsdm", (x - 0.15, -0.15, x + 1.15, 1.15))
        cell.add(
            gdstk.rectangle((x - 0.2, -0.2), (x + 1.2, 1.2), layer=81, datatype=23)
        )
    cell.add(gdstk.rectangle((-0.3, -0.3), (2 + gap + 0.3, 1.3), layer=75, datatype=20))
    return cell


def lv_in_hv_well(*, lv_inside: bool) -> gdstk.Cell:
    cell = gdstk.Cell("lv_in_hv_well")
    if lv_inside:
        f.box(cell, "well", (-1, -1, 6, 3))
    else:
        f.box(cell, "well", (-1, -1, 2, 3))
        f.box(cell, "well", (5, -1, 8, 3))
    f.box(cell, "diff", (0, 0, 1, 1))
    f.box(cell, "psdm", (-0.15, -0.15, 1.15, 1.15))
    x = 3 if lv_inside else 6
    f.box(cell, "diff", (x, 0, x + 1, 1))
    f.box(cell, "psdm", (x - 0.15, -0.15, x + 1.15, 1.15))
    cell.add(gdstk.rectangle((x - 0.3, -0.3), (x + 1.3, 1.3), layer=75, datatype=20))
    return cell
