# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tail and its tap drawn apart, as the subcell `tail`, which the block's
own layout places alone in a row of cells: its gate's, its drain's and its
source's nets are its pins, each an export."""

def tail():
    """M0 over its tap, its gate, its drain and its rail its pins.

    Returns:
      The checked physical interface.
    """
    t = row("t", "M0", sd = "up")
    place_rows([t, rail("ground", "vss")])
    bias_pins = gate(t, "bias")
    tail_pins = contacts(t, "tail")
    return interface(
        ports = [
            port("bias", sites = {"g%d" % k: pin for k, pin in enumerate(bias_pins)}) if len(bias_pins) > 1 else port("bias", bias_pins[0]),
            port("tail", sites = {"d%d" % k: pin for k, pin in enumerate(tail_pins)}) if len(tail_pins) > 1 else port("tail", tail_pins[0]),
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
        resistors("divider", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
