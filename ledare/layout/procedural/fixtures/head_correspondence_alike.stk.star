# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A correspondence that pairs the pair's two heads, both of which the
parameters' `single_cuts` name: accepted, and the correspondence records
the two heads as paired, by their pins, for the drawing step to compare
(graph.proto's `Correspondence.heads`)."""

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
    correspondence("inputs", [(inp, inn)], kind = "mirror_x", about = (inp, inn))
