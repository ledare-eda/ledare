# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image of a via at the pair's inp head, attached to inn's, of which
the parameters' `single_cuts` name the head on inp alone: refused at the
image, as mirror images keep their cuts alike, as a correspondence of the
two heads is."""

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
    lift = via("lift", bottom = "m1", top = "m2", at = inp)
    image(
        "other",
        [lift],
        kind = "mirror_x",
        attach = {inp: inn},
        about = (inp, inn),
    )
