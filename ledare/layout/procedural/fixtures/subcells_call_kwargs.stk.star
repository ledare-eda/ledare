# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tail drawn apart by a call with a float and with keywords that its
`**kwargs` takes, `z` before `a`: its part records them in the call's
order, and its own run, which the plan holds its part to, sees them so
again, its row named after them.
"""

def tail(scale, **more):
    """M0 over its tap, its row named after `more`'s keywords in their order.

    Args:
      scale: a float, which names nothing.
      **more: keywords, whose order names its row.
    """
    name = "tail_" + "_".join(more.keys())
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
        cells("tails", subcell(tail, 0.5, z = 0, a = 1)),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
