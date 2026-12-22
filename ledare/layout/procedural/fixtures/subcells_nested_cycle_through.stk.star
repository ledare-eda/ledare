# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two subcells that place each other, refused at the second's placing of
the first: a script's subcells are placed in a tree.
"""

def first():
    """The second, placed."""
    place_rows([cell("seconds", subcell(second))])

def second():
    """The first, placed again."""
    place_rows([cell("firsts", subcell(first))])

def layout():
    """The block's rows, the first's row of cells among them."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cell("firsts", subcell(first)),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
