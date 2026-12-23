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
    place_rows([tail_row, rail("ground", net("vss"))])
    bias_pins = gate(tail_row, net("bias"))
    tail_pins = contacts(tail_row, net("tail"))
    return interface(
        exports = [
            expose(net("bias"), sites = {"p%d" % k: contact for k, contact in enumerate(bias_pins)}) if len(bias_pins) > 1 else expose(net("bias"), bias_pins[0]),
            expose(net("tail"), sites = {"p%d" % k: contact for k, contact in enumerate(tail_pins)}) if len(tail_pins) > 1 else expose(net("tail"), tail_pins[0]),
            expose(net("vss"), route_point("ground_pin", source = "ground.rail")),
        ],
    )

def layout():
    """The block's rows, the tail's call's row of cells among them."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cell("tails", subcell(tail, [])),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
