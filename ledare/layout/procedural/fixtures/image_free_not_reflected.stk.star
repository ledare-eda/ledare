# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image free on an axis that its kind doesn't reflect."""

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
    s = segment(
        "s",
        junction("a", layer = "m3"),
        junction("b", layer = "m3"),
        layer = "m3",
        direction = "right",
    )
    image("other", [s], kind = "mirror_x", attach = {}, about = (inp, inn), free = ["y"])
