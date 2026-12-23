# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""One transistor below the tap of its source and body, its drain's
contact exported as its port's pin with no routing of its own, its gate
reached on m3 below the row and out to the bottom edge, and its source
strapped up to the tap's rail, which is the source's pin."""

def layout():
    """The transistor's row and tap, its drain's export, and its gate's and source's routes.

    Returns:
      The checked physical interface.
    """
    m1 = row("m1", "M1", sd = "up")
    place_rows([
        rail("ground", net("s")),
        m1,
    ])

    [d] = contacts(m1, net("d"))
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
            expose(port("d"), d),
            expose(port("g"), g_column),
            expose(port("s"), rail_pin),
        ],
    )
