# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image whose `attach` leaves out a terminal of its things."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    [outn] = contacts(pair, "outn")
    [inp] = gate(pair, "inp")
    [inn] = gate(pair, "inn")
    reach = access("reach", outn, layer = "m2", side = "up")
    image("other", [reach], kind = "mirror_x", attach = {}, about = (inp, inn))
