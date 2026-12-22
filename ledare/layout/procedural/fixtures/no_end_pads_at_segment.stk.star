# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A `no_end_pads` whose `at` holds a segment, not a via."""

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
    no_end_pads(nets = [net("outn"), net("outp")], at = [n_column], why = "the outputs' tracks are dense")
