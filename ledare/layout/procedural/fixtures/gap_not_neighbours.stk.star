# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A gap between rows that aren't neighbours, at its word."""

def layout():
    loads = row("loads", "M3 M4", sd = "down")
    tail = row("tail", "M0", sd = "up")
    place_rows(
        [
            rail("top", net("vdd")),
            loads,
            row("pair", "M1 M2", sd = "up"),
            tail,
            rail("ground", net("vss")),
        ],
        gaps = [least_gap(loads, tail, 100)],
    )
