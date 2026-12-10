# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's centroids_frames_pinned.stk, as a script states it.

centroids_frames_derived.stk's frames, labelled first and second, the gap
between them pinned at 2000 nm: no gap that the lowering derives moves MA
against MB, so both take it.
"""

def layout():
    """The two frames, side by side, the gap between them pinned."""
    first = frame(
        "first",
        [rail("power", "vss"), row("a", "MA MB", sd = "up"), rail("ground", "vss")],
        gaps = [exact_gap("power", "a", 600), exact_gap("a", "ground", 600)],
    )
    second = frame(
        "second",
        [rail("power2", "vss"), row("b", "MB", sd = "up"), rail("ground2", "vss")],
        gaps = [exact_gap("power2", "b", 600), exact_gap("b", "ground2", 600)],
    )
    place_rows(
        [first, second],
        gaps = [exact_gap("first", "second", 2000)],
        align = "top",
    )
