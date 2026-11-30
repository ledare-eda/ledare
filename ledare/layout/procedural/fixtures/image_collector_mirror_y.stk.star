# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image under mirror_y of a collector with a side for each contact,
the loads' vdd sources attached to the pair's tail sources: each
access's copy leaves on the other side."""

def layout():
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    loads = contacts("loads", "vdd")
    tails = contacts("pair", "tail")
    route = collect("route", loads, layer = "m2", side = ["down", "up", "down"])
    image(
        "turned",
        [route],
        kind = "mirror_y",
        attach = {loads[0]: tails[0], loads[1]: tails[1], loads[2]: tails[2]},
        about = (loads[0], tails[0]),
    )
