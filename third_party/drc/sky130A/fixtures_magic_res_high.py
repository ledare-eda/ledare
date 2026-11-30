# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn precision-resistor terminal fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as base


def resistor_head(*, missing: bool = False, square: bool = False) -> gdstk.Cell:
    """Keep a legal 0.35 um strip and change only its upper slot."""
    cell = base.precision_resistor()
    cell.name = "resistor_head"
    if missing or square:
        cell.remove(
            *(
                polygon
                for polygon in cell.polygons
                if polygon.layer == 66
                and polygon.datatype == 44
                and polygon.bounding_box()[0][1] > 6
            )
        )
    if square:
        base.box(cell, "licon", (0.09, 7.0, 0.26, 7.17))
    return cell


def xhigh_head(*, missing: bool = False, all_missing: bool = False) -> gdstk.Cell:
    """An URPM precision resistor with optional missing slot contacts."""
    cell = base.precision_resistor()
    cell.name = "xhigh_head"
    for polygon in tuple(cell.polygons):
        if (polygon.layer, polygon.datatype) in ((86, 20), (94, 20)):
            cell.remove(polygon)
        if (missing or all_missing) and (polygon.layer, polygon.datatype) == (66, 44):
            if all_missing or polygon.bounding_box()[0][1] > 6:
                cell.remove(polygon)
    cell.add(gdstk.rectangle((-1, -0.2), (0.55, 9.6), layer=79, datatype=20))
    return cell
