# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of a diode with its cathode and tap rail exported directly."""

def layout():
    """Place D1 and export g on its cathode and vss on its tap rail."""
    guard = diodes("guard", "D1")
    place_rows([guard])
    return interface(
        ports = [
            port("g", contacts(guard, "g")[0]),
            port("vss", terminal("guard_rail", source = "guard.rail")),
        ],
    )
