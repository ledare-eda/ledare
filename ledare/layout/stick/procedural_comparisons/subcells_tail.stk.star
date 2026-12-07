# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tail and its tap drawn apart, as the subcell `tail`, which the block's
own layout places alone in a row of cells: its gate's, its drain's and its
source's nets are its pins, each an export."""

def tail():
    """M0 over its tap, its gate, its drain and its rail its pins."""
    place_rows([row("t", "M0", sd = "up"), rail("ground", "vss")])
    for pin in gate("t", "bias"):
        export("bias", pin)
    for pin in contacts("t", "tail"):
        export("tail", pin)
    export("vss", terminal("ground_pin", source = "ground.rail"))

def layout():
    """The block's rows, the tail's row of cells among them."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cells("tails", tail),
        resistors("divider", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
