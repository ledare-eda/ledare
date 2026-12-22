# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A collector's sides, not one for each contact."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    collect("track", contacts(pair, "tail"), layer = "m2", side = ["up", "up"])
