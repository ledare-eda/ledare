# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that one layout places twice, refused at its second row of
cells.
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
    """The tail placed by two rows of cells."""
    place_rows([cells("tails", tail), cells("more", tail)])
