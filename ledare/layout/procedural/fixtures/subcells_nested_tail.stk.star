# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tail drawn apart two levels deep: the block's own layout places
`lower`, which places `tail` alone and passes its pins through, each its
own pin of its net, so that `lower`'s ports are `tail`'s.
"""

def lower():
    """The tail's subcell in a row of cells, its pins passed through."""
    place_rows([cells("tails", tail)])
    for net in ["bias", "tail", "vss"]:
        for pin in contacts("tails", net):
            export(net, pin)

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
