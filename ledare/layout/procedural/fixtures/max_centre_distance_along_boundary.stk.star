# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A `max_centre_distance` along y of a boundary, whose point stands at the cell's
edge."""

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
    n = access("outn_reach", outn, layer = "m3", side = "down")
    p = access("outp_reach", outp, layer = "m3", side = "down")
    n_column = segment(
        "outn_column",
        n.landing,
        boundary("outn_bottom", layer = "m3", side = "bottom"),
        layer = "m3",
        direction = "down",
    )
    bend = junction("bend", layer = "m3")
    arm = segment("outp_arm", p.landing, bend, layer = "m3", direction = "right")
    edge = boundary("edge", layer = "m3", side = "top")
    segment("rise", p.landing, edge, layer = "m3", direction = "up")
    max_centre_distance(n.landing, edge, 2400, along = "y")
