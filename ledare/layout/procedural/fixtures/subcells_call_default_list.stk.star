# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call given an empty list where its function's default is a list of the
top level's, `shared`: a list never binds as left out, as the default would
be the one list that every call shares, so its own run is given a list of
its own, which it fills, `shared` staying empty, its row named after it.
"""

shared = []

def tail(values = shared):
    """M0 over its tap, its row named after `shared`'s length once it fills `values`.

    Args:
      values: a list, which it fills.
    """
    values.append("M0")
    name = "tail_%d" % len(shared)
    place_rows([row(name, "M0", sd = "up"), rail("ground", "vss")])
    for pin in gate(name, "bias"):
        export("bias", pin)
    for pin in contacts(name, "tail"):
        export("tail", pin)
    export("vss", terminal("ground_pin", source = "ground.rail"))

def layout():
    """The block's rows, the tail's call's row of cells among them."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cells("tails", subcell(tail, [])),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
