# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A tail's via and its image listed on different metals."""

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
    tails = contacts(pair, net("tail"))
    reach = access("tail_reach", tails[0], layer = "m2", side = "down")
    side = image(
        "tail_side",
        [reach],
        kind = "mirror_x",
        attach = {tails[0]: tails[2]},
        about = (inp, inn),
    )
    access("tail_middle", tails[1], layer = "m2", side = "down")
    no_end_pads(at = [reach.landing], layers = ["m1"], why = "the tail's track is dense")
    no_end_pads(
        at = [side.counterpart(reach).landing],
        layers = ["m2"],
        why = "the tail's track is dense",
    )
    return interface(exports = [expose(port("inp"), inp), expose(port("inn"), inn)])
