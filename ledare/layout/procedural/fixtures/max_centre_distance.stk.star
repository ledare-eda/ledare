# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's `max_centre_distance`, the graph's distance: two columns, two vias, a
terminal and a via, and a junction and a column, each held by its x; and
two of no length, which state nothing and read neither thing, one of them
naming one thing twice."""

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
    p_column = segment(
        "outp_column",
        p.landing,
        boundary("outp_bottom", layer = "m3", side = "bottom"),
        layer = "m3",
        direction = "down",
    )
    max_centre_distance(n_column, p_column, 2400)
    max_centre_distance(n.landing, p.landing, 2400)
    max_centre_distance(outn, p.landing, 2400)
    bend = junction("bend", layer = "m3")
    segment("outp_arm", p.landing, bend, layer = "m3", direction = "right")
    max_centre_distance(bend, p_column, 1200)
    max_centre_distance(n_column, p_column, None)
    max_centre_distance(n_column, n_column, None)
