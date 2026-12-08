# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that draws the pair and the tail, so that `tail` joins its own
devices alone and crosses no cut, which it exports.
"""

def core():
    """The pair about its axis over the tail, its nets pinned."""
    place_rows([
        row("pair", "M1 | M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])
    for net in ["inp", "inn"]:
        for pin in gate("pair", net):
            export(net, pin)
    for pin in gate("tail", "bias"):
        export("bias", pin)
    for net in ["outp", "outn", "tail"]:
        for pin in contacts("pair", net):
            export(net, pin)
    export("vss", terminal("ground_pin", source = "ground.rail"))

def layout():
    """The rest, the core's subcell among it."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        cells("cores", core),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
