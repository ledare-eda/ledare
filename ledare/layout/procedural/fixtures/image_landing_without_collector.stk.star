# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image of a landing without its collector."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        tail,
        rail("ground", net("vss")),
    ])

    [inp] = gate(pair, net("inp"))
    [inn] = gate(pair, net("inn"))
    track = collect("track", contacts(tail, net("vss")), layer = "m2", side = "down")
    column = land("column", track, top = "m3")
    image("other", [column], kind = "mirror_x", attach = {}, about = (inp, inn))
