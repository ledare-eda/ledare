# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The same `max_centre_distance` stated twice, which names its distance twice."""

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
    max_centre_distance(n_column, p_column, 2400)
