# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn HV diffusion, tap, well and marker fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def case(rule: str, value: float, **kwargs: bool) -> gdstk.Cell:
    """Build a single HV active relationship for the selected rule."""
    cell = gdstk.Cell("hvdt_case")
    if rule in {
        "hvdifftap.14a",
        "hvdifftap.17",
        "hvdifftap.18",
        "hvdifftap.19",
        "hvdifftap.20",
    }:
        f.box(cell, "well", (0, 0, 10, 10))
        f.support_tap(cell, 7, 7, True)
        f.box(
            cell,
            "hvi",
            (-0.1, -0.1, 10.1, 10.1) if rule == "hvdifftap.18" else (-2, -2, 12, 12),
        )
    elif rule == "hvdifftap.21":
        f.box(cell, "hvi", (1, 1, 3 + value, 4))
    elif rule == "hvdifftap.22":
        f.box(cell, "hvi", (2 - value, 1, 4, 4))
    elif rule == "hvdifftap.23":
        f.box(cell, "hvi", (0, 0, 2, 4))
    elif rule == "hvdifftap.24":
        f.box(cell, "hvi", (0, 0, 3.18, 5))
        f.box(cell, "well", (3 + value, 1, 7, 5))
        f.support_tap(cell, 5, 2, True)
    else:
        f.box(cell, "hvi", (0, 0, 8, 5))

    if rule == "hvdifftap.14a":
        f.box(cell, "diff", (2, 2, 2 + value, 3))
        f.box(cell, "psdm", (1.875, 1.875, 2 + value + 0.125, 3.125))
        cell.add(gdstk.rectangle((2, 2), (2 + value, 3), layer=65, datatype=13))
    elif rule == "hvdifftap.14":
        f.box(cell, "diff", (2, 2, 2 + value, 3))
        f.box(cell, "nsdm", (1.875, 1.875, 2 + value + 0.125, 3.125))
    elif rule == "hvdifftap.15a":
        f.box(cell, "diff", (2, 2, 3, 3))
        f.box(cell, "diff", (3 + value, 2, 4 + value, 3))
        f.box(cell, "nsdm", (1.875, 1.875, 4 + value + 0.125, 3.125))
    elif rule == "hvdifftap.15b":
        f.box(cell, "diff", (2, 2, 3, 3))
        f.box(cell, "nsdm", (1.875, 1.875, 3.125, 3.125))
        f.box(cell, "tap", (3 + value, 2, 4 + value, 3))
        f.box(cell, "psdm", (3 + value - 0.125, 1.875, 4 + value + 0.125, 3.125))
        f.tap_contact(cell, 3 + value + 0.15, 2.15)
    elif rule == "hvdifftap.16":
        f.box(cell, "tap", (2, 2, 2 + value, 3))
        f.box(cell, "diff", (2 + value, 2, 3 + value, 3))
        f.box(cell, "psdm", (1.875, 1.875, 2 + value, 3.125))
        f.box(cell, "nsdm", (2 + value, 1.875, 3 + value + 0.125, 3.125))
        f.tap_contact(cell, 2.15, 2.15)
        f.tap_contact(cell, 2 + value + 0.15, 2.15)
    elif rule == "hvdifftap.17":
        f.box(cell, "diff", (value, 2, value + 1, 3))
        f.box(cell, "psdm", (value - 0.125, 1.875, value + 1.125, 3.125))
    elif rule == "hvdifftap.18":
        f.box(cell, "diff", (-1 - value, 2, -value, 3))
        f.box(cell, "nsdm", (-1 - value - 0.125, 1.875, -value + 0.125, 3.125))
    elif rule == "hvdifftap.19":
        f.box(cell, "tap", (value, 2, value + 1, 3))
        f.box(cell, "nsdm", (value - 0.125, 1.875, value + 1.125, 3.125))
        f.tap_contact(cell, value + 0.15, 2.15)
    elif rule == "hvdifftap.20":
        f.support_tap(cell, -1 - value, 2, False)
    elif rule == "hvdifftap.21":
        f.box(cell, "diff", (2, 2, 3, 3))
        f.box(cell, "nsdm", (1.875, 1.875, 3.125, 3.125))
    elif rule == "hvdifftap.22":
        f.box(cell, "diff", (2, 2, 3, 3))
        f.box(cell, "nsdm", (1.875, 1.875, 3.125, 3.125))
    elif rule == "hvdifftap.23":
        f.box(cell, "diff", (2 + value, 2, 3 + value, 3))
        f.box(cell, "nsdm", (2 + value - 0.125, 1.875, 3 + value + 0.125, 3.125))
    elif rule == "hvdifftap.24":
        f.box(cell, "diff", (2, 2, 3, 3))
        f.box(cell, "nsdm", (1.875, 1.875, 3.125, 3.125))
    else:
        raise ValueError(rule)
    if kwargs.get("uhvi"):
        f.box(cell, "uhvi", (-3, -3, 13, 13))
    if kwargs.get("pwell_res"):
        cell.add(gdstk.rectangle((-1 - value, 2), (-value, 3), layer=64, datatype=13))
    if kwargs.get("hl"):
        for polygon in tuple(cell.polygons):
            if (polygon.layer, polygon.datatype) == (75, 20):
                cell.remove(polygon)
        cell.add(gdstk.rectangle((-2, -2), (12, 12), layer=81, datatype=63))
    return cell
