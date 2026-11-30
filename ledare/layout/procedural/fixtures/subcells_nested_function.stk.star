# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of cells given a function that `layout()` defines within it, of the
name of one that the top level defines.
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
    """A row of cells of a function defined within the program."""

    def tail():
        """A rail of the ground."""
        place_rows([rail("ground", "vss")])

    place_rows([cells("tails", tail)])
