# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A tail's via and its image listed by two `no_end_pads`, one on every
metal and the other on m1 and m2, the metals of their stack, which release
the same; and the tail's via on the axis, which no image pairs, listed
alone."""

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
    middle = access("tail_middle", tails[1], layer = "m2", side = "down")
    no_end_pads(at = [reach.landing], why = "the tail's track is dense")
    no_end_pads(
        at = [side.counterpart(reach).landing],
        layers = ["m1", "m2"],
        why = "the tail's track is dense",
    )
    no_end_pads(at = [middle.landing], layers = ["m2"], why = "the tail's middle is dense")
    return interface(exports = [expose(port("inp"), inp), expose(port("inn"), inn)])
