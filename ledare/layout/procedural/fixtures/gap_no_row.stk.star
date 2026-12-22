# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A gap that names no row of the list."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    tails = row("tails", "M0", sd = "up")
    place_rows(
        [
            rail("top", net("vdd")),
            row("loads", "M3 M4", sd = "down"),
            pair,
            row("tail", "M0", sd = "up"),
            rail("ground", net("vss")),
        ],
        gaps = [exact_gap(pair, tails, 100)],
    )
