# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""uncontacted.stk.star with a join on d, whose region the rows draw without
a contact: `contacts` finds no contact of it, and refuses the join with the
region's words."""

def layout():
    """The transistors' row and tap, and their gate's and source's routes.

    Returns:
      The checked physical interface.
    """
    m1 = row("m1", "M1 M2", sd = "up")
    place_rows([
        rail("ground", "s"),
        m1,
    ])

    contacts(m1, "d")
    [g] = gate(m1, "g")
    [s] = contacts(m1, "s")
    reach = access("g_reach", g, layer = "m3", side = "down")
    g_column = segment(
        "g_column",
        reach.landing,
        boundary("g_bottom", layer = "m3", side = "bottom"),
        layer = "m3",
        direction = "down",
    )
    rail_pin = terminal("s_rail", source = "ground.rail")
    segment("s_strap", s, rail_pin, layer = "m1", direction = "up")
    return interface(
        ports = [
            port("g", g_column),
            port("s", rail_pin),
        ],
    )
