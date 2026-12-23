# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Three resistors R0 R1 R2 with R1 turned 180 degrees, all terminals exported."""

def layout():
    """Place R0 R1 R2 (R1 flipped) and export all terminals and body rail."""
    r = resistors("r", "R0 R1 R2", tap = "down", turned = [part("R1")])
    place_rows([r])
    return interface(
        exports = [
            expose(port(signal), contacts(r, net(signal))[0])
            for signal in ("a0", "b0", "a1", "b1", "a2", "b2")
        ] + [expose(port("vss"), route_point("r_rail", source = "r.rail"))],
    )
