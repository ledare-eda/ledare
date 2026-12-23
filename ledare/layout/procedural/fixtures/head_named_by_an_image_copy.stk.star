# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image named `pair.inn` of a via named `gate.0`, without `cuts`, whose
copy is named `pair.inn.gate.0`, the pin of the pair's inn head, which the
script makes no terminal at: refused at the image, which made the copy, by
the check after the run."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    [left] = contacts(pair, net("outn"))
    [right] = contacts(pair, net("outp"))
    via("left_up", bottom = "m1", top = "m2", at = left)
    via("right_up", bottom = "m1", top = "m2", at = right)
    joint = junction("joint", layer = "m2")
    lift = via("gate.0", bottom = "m2", top = "m3", at = joint)
    image("pair.inn", [lift], kind = "mirror_x", attach = {}, about = (left, right))
