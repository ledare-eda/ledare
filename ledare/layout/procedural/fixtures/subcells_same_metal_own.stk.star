# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that draws the pair, M1 and M2, and states their same metal,
its own rows' devices, which its run takes; and the block's own layout,
which states it too after its rows, as the block's own layout may name a
group that its subcells draw: the plan stops before it, and the block's own
run, which places its subcells' cells, holds no cut's rules.
"""

def core():
    """The pair about its axis over its tap, its pins, and its same metal."""
    place_rows([row("pair", "M1 | M2", sd = "up"), rail("ground", "vss")])
    for net in ["inp", "inn"]:
        for pin in gate("pair", net):
            export(net, pin)
    for net in ["outn", "outp", "tail"]:
        for pin in contacts("pair", net):
            export(net, pin)
    export("vss", terminal("ground_pin", source = "ground.rail"))
    same_metal(["M1", "M2"], coverage = "none")

def layout():
    """The block's rows, the pair's row of cells among them."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        cells("cores", core),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
    same_metal(["M1", "M2"], coverage = "none")
