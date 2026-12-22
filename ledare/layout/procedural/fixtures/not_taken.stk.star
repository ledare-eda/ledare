# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row and a gap that no `place_rows` takes, each at its word, in the
order of the text."""

def layout():
    spare = row("spare", "M0", sd = "up")
    pair = row("pair", "M1 M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    gap = least_gap(pair, tail, 100)
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        tail,
        rail("ground", net("vss")),
    ])
