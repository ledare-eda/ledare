# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that leaves its drain's net, which M1 and M2 join outside it,
unexported.
"""

def tail():
    """M0 over its tap, its gate and its rail its pins."""
    tail_row = row("tail", "M0", sd = "up")
    place_rows([tail_row, rail("ground", net("vss"))])
    return interface(exports = [
        expose(net("bias"), gate(tail_row, net("bias"))[0]),
        expose(net("vss"), route_point("ground_pin", source = "ground.rail")),
    ])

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
