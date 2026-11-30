# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""N-well and deep-well boundaries with contacted taps."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def enclosure(margin: float, exemption: str = "") -> gdstk.Cell:
    cell = gdstk.Cell("nwell_enclosure")
    f.box(cell, "well", (-margin, -margin, 10 + margin, 10 + margin))
    f.box(cell, "tap", (1, 1, 2, 2))
    f.box(cell, "nsdm", (0.875, 0.875, 2.125, 2.125))
    f.tap_contact(cell, 1.15, 1.15)
    cell.add(gdstk.rectangle((0, 0), (10, 10), layer=64, datatype=18))
    if exemption:
        purpose = {"uhvi": 22, "lw": 13, "photo": 81}[exemption]
        layer = 74 if exemption == "uhvi" else 81
        cell.add(gdstk.rectangle((-2, -2), (12, 12), layer=layer, datatype=purpose))
    return cell


def hole(
    deep_well: bool, margin: float = 2, *, excluded_pdk_cell: bool = False
) -> gdstk.Cell:
    name = "sky130_fd_io__gpiov2_amux" if excluded_pdk_cell else "nwell_hole"
    cell = gdstk.Cell(name)
    outer = gdstk.rectangle((-5, -5), (15, 15))
    inner = gdstk.rectangle((0, 0), (4, 4))
    cell.add(*gdstk.boolean(outer, inner, "not", layer=64, datatype=20))
    f.support_tap(cell, 8, 8, True)
    if deep_well:
        cell.add(
            gdstk.rectangle(
                (-margin, -margin),
                (4 + margin, 4 + margin),
                layer=64,
                datatype=18,
            )
        )
    return cell


def separate_nets(gap: float, join: bool = False) -> gdstk.Cell:
    cell = enclosure(1)
    f.box(cell, "well", (10 + gap, -1, 15 + gap, 11))
    f.support_tap(cell, 11 + gap, 1, True)
    if join:
        for x in (1.15, 11.15 + gap):
            f.box(cell, "mcon", (x, 1.15, x + 0.17, 1.32))
        f.box(cell, "m1", (1, 1, 12 + gap, 1.5))
    return cell


def hv_spacing(gap: float) -> gdstk.Cell:
    cell = gdstk.Cell("nwell_hv_spacing")
    f.box(cell, "well", (0, 0, 5, 5))
    f.box(cell, "well", (5 + gap, 0, 10 + gap, 5))
    f.box(cell, "hvi", (-0.2, -0.2, 5.2, 5.2))
    f.support_tap(cell, 1, 1, True)
    f.support_tap(cell, 6 + gap, 1, True)
    return cell
