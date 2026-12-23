# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of a diode with its cathode and tap rail exported directly."""

def layout():
    """Place D1 and export g on its cathode and vss on its tap rail."""
    guard = diodes("guard", "D1")
    place_rows([guard])
    return interface(
        exports = [
            expose(port("g"), contacts(guard, net("g"))[0]),
            expose(port("vss"), route_point("guard_rail", source = "guard.rail")),
        ],
    )
