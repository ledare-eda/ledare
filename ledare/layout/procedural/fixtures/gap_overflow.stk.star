# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A gap whose sum with the rows' heights would pass 64 bits: refused at
`place_rows`, as the placement moves no row so far."""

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
        gaps = [least_gap(pair, tail, 9223372036854775807)],
    )
