# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A gap that names no row of the list."""

def layout():
    place_rows(
        [
            rail("top", "vdd"),
            row("loads", "M3 M4", sd = "down"),
            row("pair", "M1 M2", sd = "up"),
            row("tail", "M0", sd = "up"),
            rail("ground", "vss"),
        ],
        gaps = [exact_gap("pair", "tails", 100)],
    )
