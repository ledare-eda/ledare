# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A rectangle of a finished cell as sign-off's crates take it, as plain
data (proposals/done/layout_in_rust.md, step 15). The checks' tree of cells,
which the circuit's and the taps' checks' Python gave the crates, is read
of the cells' message by the sign-off program (signoff/cells), as step 15j
deleted their Python."""

from __future__ import annotations

from ledare.layout.geometry import Rect


def rect(r: Rect) -> tuple[int, int, int, int]:
    """A `Rect` as the crates take it, (x0, y0, x1, y1)."""
    return r.x0, r.y0, r.x1, r.y1
