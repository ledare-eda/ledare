# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that places itself, refused at the placing: a script's subcells
are placed in a tree.
"""

def again():
    """Itself, placed within itself."""
    place_rows([cell("again", subcell(again))])

def layout():
    """The block's rows, the tail's row of cells among them."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cell("agains", subcell(again)),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
