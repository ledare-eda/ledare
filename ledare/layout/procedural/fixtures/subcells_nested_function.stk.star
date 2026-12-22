# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of cells given a function that `layout()` defines within it, of the
name of one that the top level defines.
"""

def tail():
    """M0 over its tap, its gate, its drain and its rail its pins."""
    tail_row = row("tail", "M0", sd = "up")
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
    """A row of cells of a function defined within the program."""

    def tail():
        """A rail of the ground."""
        place_rows([rail("ground", "vss")])

    place_rows([cells("tails", tail)])
