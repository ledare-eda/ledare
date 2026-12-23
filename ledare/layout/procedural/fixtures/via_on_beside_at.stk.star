# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A landing given both a node to stand at and a track to land on."""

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
    reach = access("reach", outn, layer = "m2", side = "up")
    via("lift", bottom = "m2", top = "m3", at = outn, on = (reach.landing, reach.landing))
