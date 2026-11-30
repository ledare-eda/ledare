# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A pad's side stated twice, otherwise."""

def layout():
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    [bias] = gate("tail", "bias")
    reach = access("reach", bias, layer = "m2", side = "down")
    side(reach.landing, bound("tail"), "above", layer = "m2")
    side(reach.landing, bound("tail"), "below", layer = "m2")
