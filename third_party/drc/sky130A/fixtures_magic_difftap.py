# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn channel, butt and well margins for difftap takeover tests."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def channel(width: float, *, core: bool = False) -> gdstk.Cell:
    """A horizontal gate with a width set by the DIFF height."""
    return f.fet_model_bin(0.5, width=width, kind="nfet", core=core)


def butt(
    width: float = 1.0,
    *,
    second: bool = False,
    offset: float = 0,
    well: bool = False,
) -> gdstk.Cell:
    """Two opposite implants meet at each drawn DIFF/TAP butt."""
    cell = gdstk.Cell("ordinary_butt")
    f.box(cell, "diff", (0, 0, 1, 1))
    f.box(cell, "tap", (1, 0, 1 + width, 1 + offset))
    if second:
        f.box(cell, "diff", (1 + width, 0, 2 + width, 1))
    diff_implant = "psdm" if well else "nsdm"
    tap_implant = "nsdm" if well else "psdm"
    f.box(cell, diff_implant, (-0.125, -0.125, 1, 1.125))
    f.box(cell, tap_implant, (1, -0.125, 1 + width + 0.125, 1.125 + offset))
    if second:
        f.box(
            cell,
            diff_implant,
            (1 + width, -0.125, 2 + width + 0.125, 1.125),
        )
    f.tap_contact(cell, 0.4, 0.4)
    f.tap_contact(cell, 1 + max(0.04, (width - 0.17) / 2), 0.4)
    if second:
        f.tap_contact(cell, 1 + width + 0.4, 0.4)
    if well:
        f.box(cell, "well", (-0.6, -0.6, 2 + width, 1.6))
    return cell


def p_diff_margin(margin: float, *, uhvi: bool = False) -> gdstk.Cell:
    """P+ DIFF intersects an N-well at a controlled drawn margin."""
    cell = gdstk.Cell("p_diff_margin")
    f.box(cell, "diff", (0, 0, 1, 1))
    f.box(cell, "psdm", (-0.125, -0.125, 1.125, 1.125))
    f.box(cell, "well", (-margin, -margin, 5, 5))
    f.support_tap(cell, 2, 2, True)
    f.tap_contact(cell, 0.4, 0.4)
    if uhvi:
        f.box(cell, "uhvi", (-1, -1, 2, 2))
    return cell


def in_core(cell: gdstk.Cell) -> gdstk.Cell:
    """Mark an existing fixture with the published COREID purpose."""
    cell.add(gdstk.rectangle((-5, -5), (7, 7), layer=81, datatype=2))
    return cell


def narrow_core_hdiff(width: float) -> gdstk.Cell:
    """A raw HVI diffusion inside COREID at the requested width."""
    cell = gdstk.Cell("narrow_core_hdiff")
    f.box(cell, "diff", (0, 0, width, 1))
    f.box(cell, "nsdm", (-0.125, -0.125, width + 0.125, 1.125))
    f.box(cell, "hvi", (-0.3, -0.3, width + 0.3, 1.3))
    f.support_tap(cell, -2, -2, False)
    return in_core(cell)
