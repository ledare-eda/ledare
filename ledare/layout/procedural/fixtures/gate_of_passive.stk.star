# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The gates of a row of resistors, which has none."""

def layout():
    divider = resistors("divider", "R0 R1", tap = "down")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
        divider,
    ])
    gate(divider, net("bias"))
