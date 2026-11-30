# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn PFET/HVTP marker boundary fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def pfet_marker(space: float, *, own_marker: bool = False) -> gdstk.Cell:
    """Place one ordinary or high-Vt gate in a contacted N-well."""
    cell = gdstk.Cell("pfet_marker")
    f.box(cell, "well", (0, 0, 10, 10))
    f.support_tap(cell, 7, 7, True)
    f.box(cell, "diff", (2, 2, 4, 3))
    f.box(cell, "psdm", (1.875, 1.875, 4.125, 3.125))
    f.box(cell, "poly", (3, 1.5, 3.2, 3.5))
    f.box(
        cell,
        "hvtp",
        (2.5, 1.5, 3.7, 3.5) if own_marker else (2.5, 3 + space, 3.5, 3.5 + space),
    )
    return cell
