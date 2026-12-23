# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image of an image's copy: a stub between two junctions mirrored
across x, and the stub with its copy mirrored across y, each copy named
after its image and the thing that it copies."""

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
    stub = segment(
        "stub",
        junction("a", layer = "m3"),
        junction("b", layer = "m3"),
        layer = "m3",
        direction = "right",
    )
    side = image("side", [stub], kind = "mirror_x", attach = {}, about = (inp, inn))
    below = image(
        "below",
        [stub, side.counterpart(stub)],
        kind = "mirror_y",
        attach = {},
        about = (inp, inn),
    )
    left_to_right(below.counterpart(side.counterpart(stub)), side.counterpart(stub))
    return interface(exports = [expose(port("inp"), inp), expose(port("inn"), inn)])
