# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that draws the schematic's pair about its axis, turned a quarter.
"""

def core():
    """The pair about its axis."""
    place_rows([row("pair", "M1 | M2", sd = "up")])

def layout():
    """The rest, the pair's subcell turned a quarter among it."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        cell("cores", subcell(core), turned = 90),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
