# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An order that names a thing twice, next to each other, in `left_of`:
an exported terminal."""

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
    t = route_point("t", source = "ground.rail")
    left_of(t, t)
    return interface(exports = [expose(port("vss"), t)])
