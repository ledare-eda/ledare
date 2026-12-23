# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An order of what is no node, segment or bound: a collector."""

def layout():
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        tail,
        rail("ground", net("vss")),
    ])

    track = collect("track", contacts(tail, net("vss")), layer = "m2", side = "down")
    left_to_right(track, junction("a", layer = "m2"))
