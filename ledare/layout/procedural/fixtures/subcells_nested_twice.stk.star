# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that two subcells place, refused at the second placing.
"""

def first():
    """The tail placed once."""
    place_rows([cell("tails", subcell(tail))])

def second():
    """The tail placed again."""
    place_rows([cell("tails", subcell(tail))])

def tail():
    """M0 over its tap, its gate, its drain and its rail its pins."""
    tail_row = row("tail", "M0", sd = "up")
    place_rows([tail_row, rail("ground", net("vss"))])
    bias_pins = gate(tail_row, net("bias"))
    tail_pins = contacts(tail_row, net("tail"))
    return interface(
        ports = [
            expose(port("bias"), sites = {"p%d" % k: contact for k, contact in enumerate(bias_pins)}) if len(bias_pins) > 1 else expose(port("bias"), bias_pins[0]),
            expose(port("tail"), sites = {"p%d" % k: contact for k, contact in enumerate(tail_pins)}) if len(tail_pins) > 1 else expose(port("tail"), tail_pins[0]),
            expose(port("vss"), terminal("ground_pin", source = "ground.rail")),
        ],
    )

def layout():
    """The block's rows, the tail's row of cells among them."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cell("firsts", subcell(first)), cell("seconds", subcell(second)),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
