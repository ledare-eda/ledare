# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An order of what is no node, segment or bound: a collector."""

def layout():
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    track = collect("track", contacts("tail", "vss"), layer = "m2", side = "down")
    left_of(track, junction("a", layer = "m2"))
