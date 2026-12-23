# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Frames of rows side by side, as a diagram's frames: the pair over its
ground rail on the left, the loads and the tail between the supplies on
the right, with a gap stated in it; the frames at least 500 nm apart and
aligned at their bottoms, as Python's `Layout.place_frames` and Stick's
front end declare them."""

def layout():
    """The two frames, side by side."""
    left = frame("left", [row("pair", "M1 M2", sd = "up"), rail("ground", net("vss"))])
    tail = row("tail", "M0", sd = "up")
    bottom = rail("bottom", net("vss"))
    right = frame(
        "right",
        [
            rail("top", net("vdd")),
            row("loads", "M3 M4", sd = "down"),
            tail,
            bottom,
        ],
        gaps = [least_gap(tail, bottom, 200)],
    )
    place_rows([left, right], gaps = [least_gap(left, right, 500)], align = "bottom")
