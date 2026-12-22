# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image whose `attach` gives two terminals one image."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    [outn] = contacts(pair, net("outn"))
    [outp] = contacts(pair, net("outp"))
    [inp] = gate(pair, net("inp"))
    [inn] = gate(pair, net("inn"))
    s = segment("s", outn, inp, layer = "m1", direction = "right")
    image("other", [s], kind = "mirror_x", attach = {outn: outp, inp: outp}, about = (inp, inn))
