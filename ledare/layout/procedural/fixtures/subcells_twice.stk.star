# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that one layout places twice, refused at its second row of
cells.
"""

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
    """The tail placed by two rows of cells."""
    place_rows([cell("tails", subcell(tail)), cell("more", subcell(tail))])
