# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Mask slopes that preserve legal widths and avoid acute corners."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def slope(
    layer: int,
    purpose: int,
    *,
    diagonal: bool = False,
    rectangular: bool = False,
    exemption: str = "",
) -> gdstk.Cell:
    cell = gdstk.Cell("angle_slope")
    offset = 1 if diagonal else 0.3
    points = (
        [(0, 0), (3, 0), (3, 3), (0, 3)]
        if rectangular
        else [(0, 0), (3, 0), (3, 2), (3 - offset, 3), (0, 3)]
    )
    cell.add(
        gdstk.Polygon(
            points,
            layer=layer,
            datatype=purpose,
        )
    )
    if (layer, purpose) == (65, 20):
        f.box(cell, "nsdm", (-0.125, -0.125, 3.125, 3.125))
        f.support_tap(cell, -2, -2, False)
    elif (layer, purpose) == (65, 44):
        f.box(cell, "psdm", (-0.125, -0.125, 3.125, 3.125))
        f.tap_contact(cell, 1, 1)
    if exemption:
        layer_number, datatype = {
            "uhvi": (74, 22),
            "en": (81, 57),
            "sc": (81, 4),
            "esd": (81, 19),
        }[exemption]
        cell.add(
            gdstk.rectangle(
                (-0.5, -0.5), (3.5, 3.5), layer=layer_number, datatype=datatype
            )
        )
    return cell


def via_in_module() -> gdstk.Cell:
    cell = slope(68, 44)
    f.box(cell, "m1", (-0.2, -0.2, 3.2, 3.2))
    f.box(cell, "m2", (-0.2, -0.2, 3.2, 3.2))
    cell.add(gdstk.rectangle((-1, -1), (4, 4), layer=81, datatype=10))
    return cell
