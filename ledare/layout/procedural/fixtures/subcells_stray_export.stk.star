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
        rail("ground", "vss"),
    ])
    return interface(ports = [
        port("inp", gate(pair, "inp")[0]),
        port("inn", gate(pair, "inn")[0]),
        port("bias", gate(tail, "bias")[0]),
        port("outp", contacts(pair, "outp")[0]),
        port("outn", contacts(pair, "outn")[0]),
        port("tail", contacts(pair, "tail")[0]),
        port("vss", terminal("ground_pin", source = "ground.rail")),
    ])

def layout():
    """The rest, the core's subcell among it."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        cells("cores", core),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
