# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's centroids_frames_derived.stk, as a script states it.

MA and MB in a row of one frame and MB alone in a row of another, each
row between two rails at pinned gaps, the frames aligned at their tops,
the gap between them derived: MA and MB, a matched group that asks for a
common centroid, stand on its two sides in unequal shares, so the
lowering could move their centroids apart, which the host refuses as
Stick's expansion does, in the same words. Each frame is named as the diagram's front end names a
frame without a label, by its top labelled band.
"""

def layout():
    """The two frames, side by side, the gap between them derived."""
    power = rail("power", net("vss"))
    a = row("a", "MA MB", sd = "up")
    ground = rail("ground", net("vss"))
    first = frame(
        "power",
        [power, a, ground],
        gaps = [exact_gap(power, a, 600), exact_gap(a, ground, 600)],
    )
    power2 = rail("power2", net("vss"))
    b = row("b", "MB", sd = "up")
    ground2 = rail("ground2", net("vss"))
    second = frame(
        "power2",
        [power2, b, ground2],
        gaps = [exact_gap(power2, b, 600), exact_gap(b, ground2, 600)],
    )
    place_rows([first, second], align = "top")
