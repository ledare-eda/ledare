# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An order that names a thing twice, apart, in a longer `top_to_bottom`."""

def layout():
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        tail,
        rail("ground", net("vss")),
    ])
    a = junction("a", layer = "m2")
    b = junction("b", layer = "m2")
    top_to_bottom(a, b, bound(tail), a)
