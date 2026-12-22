# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image of one junction on m2, which attaches no terminal, about the
pair's two gate terminals, of which the parameters' `single_cuts` name the
head on inp alone: accepted, as `about` is the image's centre and pairs
nothing, and the image pairs the junction with its copy alone, no head, so
its correspondence records none."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    [inp] = gate(pair, net("inp"))
    [inn] = gate(pair, net("inn"))
    via("inp_up", bottom = "m1", top = "m2", at = inp)
    via("inn_up", bottom = "m1", top = "m2", at = inn)
    image(
        "copy",
        [junction("joint", layer = "m2")],
        kind = "mirror_x",
        attach = {},
        about = (inp, inn),
    )
