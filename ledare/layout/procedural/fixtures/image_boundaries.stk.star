# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Images of segments that end at the cell's edges: an m3 lift from the
outn drain, a segment up from it to the top edge and one down to the
bottom edge, and their images under each kind, each free on the axes that
it reflects: under mirror_x the edges kept, under mirror_y and half_turn
the top's copy at the bottom and the bottom's at the top."""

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
    lift = via("lift", bottom = "m1", top = "m3")
    segment("leave", outn, lift, layer = "m1", direction = "right")
    rise = segment(
        "rise",
        lift,
        boundary("up", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    fall = segment(
        "fall",
        lift,
        boundary("down", layer = "m3", side = "bottom"),
        layer = "m3",
        direction = "down",
    )
    for kind, free in (("mirror_x", ["x"]), ("mirror_y", ["y"]), ("half_turn", ["x", "y"])):
        image(kind, [rise, fall], kind = kind, attach = {}, about = (outn, outp), free = free)
    return interface(exports = [expose(port("outn"), rise), expose(port("outp"), outp)])
