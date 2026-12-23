# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A `no_end_pads` of a via, then one of its net on the same metal, which
covers the via's lines too: the later is refused, as a diagram's is."""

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
    image(
        "tail_side",
        [reach],
        kind = "mirror_x",
        attach = {tails[0]: tails[2]},
        about = (inp, inn),
    )
    middle = access("tail_middle", tails[1], layer = "m2", side = "down")
    no_end_pads(at = [middle.landing], layers = ["m2"], why = "the tail's middle is dense")
    no_end_pads(nets = [net("tail")], layers = ["m2"], why = "the tail's track is dense")
    return interface(exports = [expose(port("inp"), inp), expose(port("inn"), inn)])
