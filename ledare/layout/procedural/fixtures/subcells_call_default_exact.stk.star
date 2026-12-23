# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call given values that a script writes as its function's defaults are
written, but that are other values: a float that its default's text rounds
to, and True beside the default 1. Neither binds as left out, so its own
run sees each exactly, its row named after what it saw.
"""

def tail(scale = 1e30, unit = 1):
    """M0 over its tap, its row named after its arguments' values.

    Args:
      scale: a float.
      unit: an int, or another value.
    """
    seen = "exact" if scale != 1e30 else "rounded"
    name = "tail_%s_%s" % (seen, type(unit))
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
        cell("tails", subcell(tail, 1.0000000000000002e30, True)),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
