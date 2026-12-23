# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that states the same metal of the pair, M1 and M2, which the
block's own layout draws: a subcell states the same metal of its own rows'
devices alone.
"""

def tail():
    """M0 over its tap, its pins, and the pair's same metal."""
    tail_row = row("tail", "M0", sd = "up")
    place_rows([tail_row, rail("ground", net("vss"))])
    same_metal([part("M1"), part("M2")], coverage = "none")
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
    """The block's rows, the tail's row of cells among them."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cell("tails", subcell(tail)),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
