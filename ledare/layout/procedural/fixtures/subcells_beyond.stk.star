# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell placed two levels deep where the block's `subcell_depth` is 1,
refused at its placing, naming the depth that the block needs.
"""

def lower():
    """The tail's subcell in a row of cells."""
    place_rows([cells("tails", tail)])

def tail():
    """M0 over its tap, its gate, its drain and its rail its pins."""
    place_rows([row("tail", "M0", sd = "up"), rail("ground", "vss")])
    for pin in gate("tail", "bias"):
        export("bias", pin)
    for pin in contacts("tail", "tail"):
        export("tail", pin)
    export("vss", terminal("ground_pin", source = "ground.rail"))

def layout():
    """The block's rows, the tail's row of cells among them."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cells("lowers", lower),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
