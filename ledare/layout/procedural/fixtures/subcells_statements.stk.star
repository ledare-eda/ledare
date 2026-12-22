# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that waives the matched group of M1 and M2, which the block's
own layout draws.
"""

def tail():
    """M0 over its tap, its pins and a waiver."""
    allow_unrelated_conductors(["M1", "M2"], why = "the pair's own")
    tail_row = row("tail", "M0", sd = "up")
    place_rows([tail_row, rail("ground", "vss")])
    return interface(ports = [
        port("bias", gate(tail_row, "bias")[0]),
        port("tail", contacts(tail_row, "tail")[0]),
        port("vss", terminal("ground_pin", source = "ground.rail")),
    ])

def layout():
    """The block's rows, the tail's row of cells among them."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cells("tails", tail),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
