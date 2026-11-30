# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""HV gate length and HVI-boundary fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def gate(
    length: float, *, irregular: bool = False, straddle: bool = False
) -> gdstk.Cell:
    """Draw one HV NFET with an optionally irregular gate."""
    cell = gdstk.Cell("hv_gate")
    f.box(cell, "diff", (2, 2, 5, 3))
    f.box(cell, "nsdm", (1.875, 1.875, 5.125, 3.125))
    f.box(cell, "hvi", (1, 1, 3.25, 4) if straddle else (1, 1, 6, 4))
    f.box(cell, "poly", (3, 1.5, 3 + length, 3.5))
    if irregular:
        f.box(cell, "poly", (3 + length, 2.7, 4.5, 3.2))
    return cell
