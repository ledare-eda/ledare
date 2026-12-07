# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single resistor R0 in a row, all terminals and body rail exported."""

def layout():
    """Place R0 and export its terminals and body rail."""
    place_rows([resistors("r", "R0", tap = "down")])
    export("a0", contacts("r", "a0")[0])
    export("b0", contacts("r", "b0")[0])
    export("vss", terminal("r_rail", source = "r.rail"))
