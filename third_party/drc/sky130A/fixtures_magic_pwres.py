# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Closed P-well resistor guard ring and controlled breaks."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def _ring(
    cell: gdstk.Cell,
    layer: str,
    outer: float,
    inner: float,
    *,
    break_bottom: bool = False,
) -> None:
    """Draw four connected strips, optionally omitting the bottom one."""
    for rect in (
        (-outer, -outer, -inner, 10 + outer),
        (10 + inner, -outer, 10 + outer, 10 + outer),
        (-inner, 10 + inner, 10 + inner, 10 + outer),
    ):
        f.box(cell, layer, rect)
    if not break_bottom:
        f.box(cell, layer, (-inner, -outer, 10 + inner, -inner))


def case(
    *,
    break_nwell: bool = False,
    break_tap: bool = False,
    break_m1: bool = False,
    no_mcon: bool = False,
    no_marker: bool = False,
) -> gdstk.Cell:
    """Draw the resistor and its well, TAP, metal and contact path."""
    cell = gdstk.Cell("pwres_case")
    cell.add(gdstk.rectangle((-5, -5), (15, 15), layer=64, datatype=18))
    if not no_marker:
        cell.add(gdstk.rectangle((0, 0), (10, 10), layer=64, datatype=13))
    _ring(cell, "well", 2, 1, break_bottom=break_nwell)
    _ring(cell, "tap", 1.75, 1.25, break_bottom=break_tap)
    _ring(cell, "nsdm", 1.875, 1.125, break_bottom=break_tap)
    _ring(cell, "m1", 1.80, 1.20, break_bottom=break_m1)
    f.box(cell, "licon", (4.6, 11.43, 4.77, 11.60))
    f.box(cell, "li", (4.5, 11.30, 5.5, 11.70))
    if not no_mcon:
        f.box(cell, "mcon", (5.2, 11.43, 5.37, 11.60))
    return cell
