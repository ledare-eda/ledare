# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image of a landing without its collector."""

def layout():
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    [inp] = gate("pair", "inp")
    [inn] = gate("pair", "inn")
    track = collect("track", contacts("tail", "vss"), layer = "m2", side = "down")
    column = land("column", track, top = "m3")
    image("other", [column], kind = "mirror_x", attach = {}, about = (inp, inn))
