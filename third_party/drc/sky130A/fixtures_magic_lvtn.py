# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""LVTN, gate, well and HVTP boundary fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def lvtn_case(
    rule: str,
    value: float,
    *,
    overlap: bool = False,
    uhvi: bool = False,
    varactor: bool = False,
    hvi: bool = False,
) -> gdstk.Cell:
    """Vary one LVTN relationship while retaining a legal PFET and N-well."""
    cell = gdstk.Cell("lvtn_case")
    f.box(cell, "well", (0, 0, 10, 10))
    f.support_tap(cell, 7, 7, True)
    f.box(cell, "diff", (2, 2, 4, 3))
    f.box(cell, "psdm", (1.875, 1.875, 4.125, 3.125))
    gate_end = 3.5 if hvi else 3.35
    f.box(cell, "poly", (3, 1.5, gate_end, 3.5))
    marker = {
        "lvtn.3a": (2.5, 3 + value, 3.5, 3.5 + value),
        "lvtn.3b": (3.35 + value, 2.1, 3.85 + value, 2.9),
        "lvtn.4b": (3 - value, 1.5, gate_end + value, 3.5),
        "lvtn.9": (5, 1, 6, 2),
        "lvtn.10": (value, 1, value + 1, 2),
    }[rule]
    f.box(cell, "lvtn", marker)
    if rule == "lvtn.9":
        gap = -0.1 if overlap else value
        f.box(cell, "hvtp", (6 + gap, 1, 7 + gap, 2))
    if uhvi:
        f.box(cell, "uhvi", (0, 0, 10, 10))
    if hvi:
        f.box(cell, "hvi", (0, 0, 10, 10))
    if varactor:
        f.box(cell, "tap", (0.5, 1, 1.6, 2.5))
        f.box(cell, "nsdm", (0.375, 0.875, 1.725, 2.625))
        f.box(cell, "poly", (0.7, 0.8, 0.9, 2.7))
        f.tap_contact(cell, 1.2, 1.5)
    return cell
