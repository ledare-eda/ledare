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
    tail_row = row(name, "M0", sd = "up")
    place_rows([tail_row, rail("ground", "vss")])
    bias_pins = gate(tail_row, "bias")
    tail_pins = contacts(tail_row, "tail")
    return interface(
        ports = [
            port("bias", sites = {"p%d" % k: pin for k, pin in enumerate(bias_pins)}) if len(bias_pins) > 1 else port("bias", bias_pins[0]),
            port("tail", sites = {"p%d" % k: pin for k, pin in enumerate(tail_pins)}) if len(tail_pins) > 1 else port("tail", tail_pins[0]),
            port("vss", terminal("ground_pin", source = "ground.rail")),
        ],
    )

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
