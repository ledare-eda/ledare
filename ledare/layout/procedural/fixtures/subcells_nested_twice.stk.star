# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that two subcells place, refused at the second placing.
"""

def first():
    """The tail placed once."""
    place_rows([cells("tails", tail)])

def second():
    """The tail placed again."""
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
        cells("firsts", first), cells("seconds", second),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
