# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The gap between two rows stated twice, the second at its word."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    place_rows(
        [
            rail("top", net("vdd")),
            row("loads", "M3 M4", sd = "down"),
            pair,
            tail,
            rail("ground", net("vss")),
        ],
        gaps = [
            least_gap(pair, tail, 100),
            exact_gap(tail, pair, 200),
        ],
    )
