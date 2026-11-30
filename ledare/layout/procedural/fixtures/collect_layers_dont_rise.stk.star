# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A collector whose spine's layer isn't above its track's."""

def layout():
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    vss = contacts("tail", "vss")
    collect("track", vss, layer = "m3", side = "down", spine = vss[0], spine_layer = "m2")
