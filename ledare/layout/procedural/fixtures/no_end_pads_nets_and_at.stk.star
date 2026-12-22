# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A `no_end_pads` given both `nets` and `at`."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    [outn] = contacts(pair, "outn")
    reach = access("outn_reach", outn, layer = "m2", side = "down")
    no_end_pads(nets = ["outn"], at = [reach.landing], why = "the output's track is dense")
