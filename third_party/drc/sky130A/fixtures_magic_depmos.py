# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Areaid.en marked 16 V drain-extended P-FET fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def device(rule: str, value: float, *, marker: bool = True) -> gdstk.Cell:
    """Vary one drawn gate, source or isolated drain dimension."""
    cell = gdstk.Cell("depmos_device")
    gate_length = value if rule == "depmos.1" else 1.050
    channel_width = value if rule == "depmos.7" else 5.000
    source_left = 3 - value if rule == "depmos.2" else 2.000
    source_right = 3.920
    gap = value if rule in ("depmos.6", "depmos.6.magic_proxy") else 2.110
    drain_left = source_right + gap
    drain_width = value if rule == "depmos.4" else 1.000
    drain_right = drain_left + drain_width
    f.box(cell, "poly", (3, 1, 3 + gate_length, 1 + channel_width))
    f.box(cell, "diff", (source_left, 1, source_right, 1 + channel_width))
    f.box(
        cell,
        "psdm",
        (source_left - 0.125, 0.875, source_right + 0.125, 1 + channel_width + 0.125),
    )
    f.box(cell, "well", (0, 0, 4.200, 10))
    f.support_tap(cell, 1, 7, True)
    f.box(cell, "tap", (drain_left, 1, drain_right, 1 + channel_width))
    f.box(
        cell,
        "psdm",
        (drain_left - 0.125, 0.875, drain_right + 0.125, 1 + channel_width + 0.125),
    )
    f.tap_contact(cell, drain_left, 2)
    cell.add(gdstk.rectangle((-5, -5), (15, 15), layer=64, datatype=18))
    if marker:
        cell.add(gdstk.rectangle((0, -1), (12, 9), layer=81, datatype=57))
    return cell


def jogged_width(width: float) -> gdstk.Cell:
    """Make the channel edge short while its whole gate bbox exceeds 5 um."""
    cell = device("depmos.7", 5.000)
    for polygon in tuple(cell.polygons):
        if (polygon.layer, polygon.datatype) == (66, 20):
            cell.remove(polygon)
    top = 1 + width
    cell.add(
        gdstk.Polygon(
            [
                (3, 1),
                (4.5, 1),
                (4.5, top + 0.130),
                (3.2, top + 0.130),
                (3.2, top),
                (3, top),
            ],
            layer=66,
            datatype=20,
        )
    )
    return cell
