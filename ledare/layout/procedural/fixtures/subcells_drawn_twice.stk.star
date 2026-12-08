# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A device that a subcell and the block's own layout both draw, and the
block's capacitor that none draws.
"""

def tail():
    """M0 over its tap, its gate, its drain and its rail its pins."""
    place_rows([row("tail", "M0", sd = "up"), rail("ground", "vss")])
    for pin in gate("tail", "bias"):
        export("bias", pin)
    for pin in contacts("tail", "tail"):
        export("tail", pin)
    export("vss", terminal("ground_pin", source = "ground.rail"))

def layout():
    """The block's rows, M0 among them, and the tail's subcell, but C0."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("again", "M0", sd = "up"),
        cells("tails", tail),
        resistors("bias", "R0 R1 R2", tap = "down"),
    ])
