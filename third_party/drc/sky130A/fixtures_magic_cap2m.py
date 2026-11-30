# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn second MiM plate and via3 specimens."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def case(*, bend: bool = False, gap: float | None = None) -> gdstk.Cell:
    """An L plate or a via3 at a controlled distance from its edge."""
    cell = gdstk.Cell("cap2m")
    if bend:
        cell.add(
            gdstk.Polygon(
                [(0, 0), (2, 0), (2, 1), (1, 1), (1, 2), (0, 2)],
                layer=97,
                datatype=44,
            )
        )
    else:
        cell.add(gdstk.rectangle((0, 0), (2, 2), layer=97, datatype=44))
    f.box(cell, "m4", (-0.3, -0.3, 2.3, 2.3))
    if gap is not None:
        x = 2 + gap
        cell.add(gdstk.rectangle((x, 0.9), (x + 0.2, 1.1), layer=70, datatype=44))
        f.box(cell, "m3", (x - 0.1, 0.7, x + 0.3, 1.3))
    return cell
