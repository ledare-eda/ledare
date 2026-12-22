# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two transistors in series below the tap of their sources and body, M1
from d to s and M2 from its open drain to d, sharing d, whose contacts no
routing takes: their gate reached on m3 below the row and out to the bottom
edge, and M1's source strapped up to the tap's rail, which is its pin. The
`.` between them keeps d's contact, which the rows' rule would draw without
one, as nothing but the two joins d (uncontacted.stk.star draws it so)."""

def layout():
    """The transistors' row and tap, and their gate's and source's routes.

    Returns:
      The checked physical interface.
    """
    m1 = row("m1", "M1 . M2", sd = "up")
    place_rows([
        rail("ground", "s"),
        m1,
    ])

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
