# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn diffusion, well and contacted-tap latch-up specimens."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def case(
    rule: str, gap: float, *, contact: bool = True, length: float = 1
) -> gdstk.Cell:
    """Place the nearest licon edge at the requested diffusion distance."""
    cell = gdstk.Cell("latchup")
    x = 1 + gap
    f.box(cell, "diff", (1 - length, 0, 1, 1))
    f.box(cell, "tap", (x - 0.4, 0, x + 0.6, 1))
    if contact:
        f.box(cell, "licon", (x, 0.4, x + 0.17, 0.57))
        f.box(cell, "li", (x - 0.08, 0.32, x + 0.25, 0.65))
    if rule == "LU.3":
        f.box(cell, "well", (-length, -1, x + 2, 2))
        f.box(cell, "psdm", (0.8 - length, -0.2, 1.2, 1.2))
        f.box(cell, "nsdm", (x - 0.55, -0.15, x + 0.75, 1.15))
    else:
        f.box(cell, "nsdm", (0.8 - length, -0.2, 1.2, 1.2))
        f.box(cell, "psdm", (x - 0.55, -0.15, x + 0.75, 1.15))
        if rule == "LU.2.1":
            cell.add(
                gdstk.rectangle((-length - 1, -2), (x + 2, 3), layer=64, datatype=18)
            )
    return cell


def tap_area(side: float, *, n_type: bool) -> gdstk.Cell:
    """A tap square with an ample corresponding implant and well."""
    cell = gdstk.Cell("tap_area")
    f.box(cell, "tap", (0, 0, side, side))
    f.box(cell, "nsdm" if n_type else "psdm", (-0.2, -0.2, side + 0.2, side + 0.2))
    if n_type:
        f.box(cell, "well", (-1, -1, side + 1, side + 1))
    return cell


def opposite_dopant(rule: str) -> gdstk.Cell:
    """Draw diffusion in the rule's well with the opposite implant."""
    cell = gdstk.Cell("opposite_dopant")
    f.box(cell, "diff", (0, 0, 1, 1))
    f.box(cell, "nsdm" if rule == "LU.3" else "psdm", (-0.2, -0.2, 1.2, 1.2))
    if rule == "LU.3":
        f.box(cell, "well", (-1, -1, 2, 2))
    elif rule == "LU.2.1":
        cell.add(gdstk.rectangle((-1, -1), (2, 2), layer=64, datatype=18))
    return cell


def tap_area_butted(side: float, *, n_type: bool) -> gdstk.Cell:
    """Put a small tap against opposite-doped diffusion at its edge."""
    cell = gdstk.Cell("tap_area_butted")
    f.box(cell, "tap", (0, 0, side, side))
    f.box(cell, "diff", (side, 0, side + 1, side))
    f.box(
        cell,
        "nsdm" if n_type else "psdm",
        (-0.2, -0.2, side, side + 0.2),
    )
    f.box(
        cell,
        "psdm" if n_type else "nsdm",
        (side, -0.2, side + 1.2, side + 0.2),
    )
    if n_type:
        f.box(cell, "well", (-1, -1, side + 2, side + 1))
    return cell
