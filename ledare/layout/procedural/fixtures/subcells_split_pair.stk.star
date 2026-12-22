# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that draws M1 alone, its pair M2 the block's: the pair split
between two layouts.
"""

def half():
    """M1 alone."""
    place_rows([row("half", "M1", sd = "up")])

def layout():
    """The rest, M2 among it."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M2", sd = "up"),
        cell("halves", subcell(half)),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
