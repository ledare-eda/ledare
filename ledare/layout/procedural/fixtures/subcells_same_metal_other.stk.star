# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that states the same metal of the pair, M1 and M2, which the
block's own layout draws: a subcell states the same metal of its own rows'
devices alone.
"""

def tail():
    """M0 over its tap, its pins, and the pair's same metal."""
    tail_row = row("tail", "M0", sd = "up")
    place_rows([tail_row, rail("ground", "vss")])
    same_metal(["M1", "M2"], coverage = "none")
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
    """The block's rows, the tail's row of cells among them."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cells("tails", tail),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
