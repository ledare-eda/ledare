# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A spine's gap between two contacts that aren't neighbours in the list's
order."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    tails = contacts(pair, net("tail"))
    collect(
        "track",
        tails,
        layer = "m2",
        side = "up",
        spine = (tails[0], tails[2]),
        spine_layer = "m3",
    )
