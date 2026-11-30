# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Simple drawn-layer varactor and identification fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def varactor(rule: str, value: float = 0, *, hvt: bool = False) -> gdstk.Cell:
    """Vary one varactor dimension or neighbor in an otherwise legal cell."""
    cell = gdstk.Cell("varactor")
    f.box(cell, "well", (0, 0, 5, 5))
    channel_width = value if rule == "varac.2" else 2.0
    f.box(cell, "tap", (1, 1, 3, 1 + channel_width))
    f.box(cell, "nsdm", (0.875, 0.875, 3.125, 1.125 + channel_width))
    length = value if rule == "varac.1" else 0.2
    poly_bottom = value if rule == "varac.5" else 0.5
    f.box(cell, "poly", (1.8, poly_bottom, 1.8 + length, 3.5))
    if rule == "varac.4":
        contact_right = 1.8 - value
        f.tap_contact(cell, contact_right - 0.17, 1.4)
    else:
        f.tap_contact(cell, 1.2, 1.4)
    if rule == "varac.3":
        f.box(cell, "hvtp", (2 + value, 1.2, 2.5 + value, 1.7))
    if rule == "varac.7":
        f.box(cell, "diff", (4, 1, 4.5, 2))
        f.box(cell, "psdm", (3.875, 0.875, 4.625, 2.125))
    if rule == "varac.6":
        f.box(cell, "tap", (3 + value, 1, 4 + value, 2))
        f.box(cell, "nsdm", (0.875, 0.875, 4.125 + value, 3.125))
        f.tap_contact(cell, 3.4 + value, 1.4)
    if hvt:
        f.box(cell, "hvtp", (1.5, 0.7, 2.3, 3.3))
    return cell
