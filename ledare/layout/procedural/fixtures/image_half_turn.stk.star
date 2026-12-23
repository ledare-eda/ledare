# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image under half_turn, free on both axes: the pair's outn drain's
access up to m2 with two cuts along y, and a stub left from it; its image
the outp drain's, the access's side and the stub's direction turned."""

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
    reach = access("outn_reach", outn, layer = "m2", side = "up", cuts = "two_y")
    stub = segment(
        "outn_stub",
        reach.landing,
        junction("outn_tip", layer = "m2"),
        layer = "m2",
        direction = "left",
    )
    turned = image(
        "turned",
        [reach, stub],
        kind = "half_turn",
        attach = {outn: outp},
        about = (outn, outp),
        free = ["x", "y"],
    )
    return interface(exports = [expose(port("outn"), stub), expose(port("outp"), turned.counterpart(stub))])
