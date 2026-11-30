# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The gap between two rows stated twice, the second at its word."""

def layout():
    place_rows(
        [
            rail("top", "vdd"),
            row("loads", "M3 M4", sd = "down"),
            row("pair", "M1 M2", sd = "up"),
            row("tail", "M0", sd = "up"),
            rail("ground", "vss"),
        ],
        gaps = [
            least_gap("pair", "tail", 100),
            exact_gap("tail", "pair", 200),
        ],
    )
