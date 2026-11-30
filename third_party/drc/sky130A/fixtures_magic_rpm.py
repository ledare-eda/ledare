# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn RPM, poly and HVNTM fixtures for Magic retirement."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A.fixtures import box, precision_resistor


def near_poly(space: float, *, straddle: bool = False) -> gdstk.Cell:
    """An unrelated poly strip beside a legal-width RPM shape."""
    cell = gdstk.Cell("near_poly")
    box(cell, "rpm", (0, 0, 1.27, 2))
    x = 1.20 if straddle else 1.27 + space
    box(cell, "poly", (x, 0.5, x + 0.15, 1.5))
    return cell


def near_resistor_poly(space: float, *, straddle: bool = False) -> gdstk.Cell:
    """Put unrelated poly at a real resistor's wide RPM edge."""
    cell = precision_resistor(rpm_margin=1.0)
    cell.name = "near_resistor_poly"
    x = 1.28 if straddle else 1.35 + space
    box(cell, "poly", (x, 3.2, x + 0.15, 4.2))
    return cell


def near_hvntm(space: float) -> gdstk.Cell:
    """A complete precision resistor with drawn HVNTM beside its body."""
    cell = precision_resistor()
    cell.name = "near_hvntm"
    x = 0.35 + space
    cell.add(gdstk.rectangle((x, 3.3), (x + 0.7, 4.3), layer=125, datatype=20))
    return cell
