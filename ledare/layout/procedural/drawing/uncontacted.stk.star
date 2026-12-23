# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""untaken.stk.star's two transistors in series, M1 from d to s and M2 from
its open drain to d, without its `.`: the rows draw d's region without a
contact, as nothing but the two joins d (rows/uncontacted.rs)."""

def layout():
    """The transistors' row and tap, and their gate's and source's routes.

    Returns:
      The checked physical interface.
    """
    m1 = row("m1", "M1 M2", sd = "up")
    place_rows([
        rail("ground", net("s")),
        m1,
    ])

    [g] = gate(m1, net("g"))
    [s] = contacts(m1, net("s"))
    reach = access("g_reach", g, layer = "m3", side = "down")
    g_column = segment(
        "g_column",
        reach.landing,
        boundary("g_bottom", layer = "m3", side = "bottom"),
        layer = "m3",
        direction = "down",
    )
    rail_pin = route_point("s_rail", source = "ground.rail")
    segment("s_strap", s, rail_pin, layer = "m1", direction = "up")
    return interface(
        exports = [
            expose(port("g"), g_column),
            expose(port("s"), rail_pin),
        ],
    )
