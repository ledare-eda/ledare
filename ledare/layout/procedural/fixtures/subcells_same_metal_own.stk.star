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
    pair = row("pair", "M1 | M2", sd = "up")
    place_rows([pair, rail("ground", "vss")])
    same_metal(["M1", "M2"], coverage = "none")
    ports = []
    for net in ["inp", "inn"]:
        pins = gate(pair, net)
        ports.append(port(net, sites = {"p%d" % k: pin for k, pin in enumerate(pins)}) if len(pins) > 1 else port(net, pins[0]))
    for net in ["outn", "outp", "tail"]:
        pins = contacts(pair, net)
        ports.append(port(net, sites = {"p%d" % k: pin for k, pin in enumerate(pins)}) if len(pins) > 1 else port(net, pins[0]))
    ports.append(port("vss", terminal("ground_pin", source = "ground.rail")))
    return interface(ports = ports)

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
