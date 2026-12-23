# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single resistor R0 turned 90 degrees, all terminals and body rail exported."""

def layout():
    """Place R0 turned 90 degrees and export its terminals and body rail."""
    r = resistors("r", "R0", tap = "down", turned = {part("R0"): 90})
    place_rows([r])
    return interface(
        exports = [
            expose(port("a0"), contacts(r, net("a0"))[0]),
            expose(port("b0"), contacts(r, net("b0"))[0]),
            expose(port("vss"), route_point("r_rail", source = "r.rail")),
        ],
    )
