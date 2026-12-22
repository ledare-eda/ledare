# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that draws the pair and the tail, so that `tail` joins its own
devices alone and crosses no cut, which it exports.
"""

def core():
    """The pair about its axis over the tail, its nets pinned."""
    pair = row("pair", "M1 | M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    place_rows([
        pair,
        tail,
        rail("ground", net("vss")),
    ])
    return interface(ports = [
        expose(port("inp"), gate(pair, net("inp"))[0]),
        expose(port("inn"), gate(pair, net("inn"))[0]),
        expose(port("bias"), gate(tail, net("bias"))[0]),
        expose(port("outp"), contacts(pair, net("outp"))[0]),
        expose(port("outn"), contacts(pair, net("outn"))[0]),
        expose(port("tail"), contacts(pair, net("tail"))[0]),
        expose(port("vss"), terminal("ground_pin", source = "ground.rail")),
    ])

def layout():
    """The rest, the core's subcell among it."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        cell("cores", subcell(core)),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
