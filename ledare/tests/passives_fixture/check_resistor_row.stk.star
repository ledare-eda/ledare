# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Three resistors R0 R1 R2 with R1 turned 180 degrees, all terminals exported."""

def layout():
    """Place R0 R1 R2 (R1 flipped) and export all terminals and body rail."""
    r = resistors("r", "R0 R1 R2", tap = "down", turned = ["R1"])
    place_rows([r])
    return interface(
        ports = [
            port(net, contacts(r, net)[0])
            for net in ("a0", "b0", "a1", "b1", "a2", "b2")
        ] + [port("vss", terminal("r_rail", source = "r.rail"))],
    )
