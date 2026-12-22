# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A correspondence of two boundaries at one edge under a mirror across x."""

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
    left = boundary("left", layer = "m3", side = "left")
    other = boundary("other", layer = "m3", side = "left")
    correspondence("edges", [(left, other)], kind = "mirror_x", about = (outn, outp))
