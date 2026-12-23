# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A collector's spine without its layer."""

def layout():
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        tail,
        rail("ground", net("vss")),
    ])

    vss = contacts(tail, net("vss"))
    collect("track", vss, layer = "m2", side = "down", spine = vss[0])
