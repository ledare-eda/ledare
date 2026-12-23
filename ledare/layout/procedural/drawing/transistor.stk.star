# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""One transistor below the tap of its source and body: its drain reached
on m3 between the row and the tap and out to the cell's top edge, its gate
reached on m3 below the row and out to the bottom edge, and its source
strapped up to the tap's rail, which is the source's pin."""

def layout():
    """The transistor's row and tap, and its drain's, gate's and source's routes.

    Returns:
      The checked physical interface.
    """
    ground = rail("ground", net("s"))
    m1 = row("m1", "M1", sd = "up")
    place_rows([
        ground,
        m1,
    ])

    [d] = contacts(m1, net("d"))
    [g] = gate(m1, net("g"))
    [s] = contacts(m1, net("s"))
    drain = access("d_reach", d, layer = "m3", side = "up")
    d_column = segment(
        "d_column",
        drain.landing,
        boundary("d_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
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
    top_to_bottom(bound(ground), drain.landing, bound(m1), name = "drain_lane")
    return interface(
        exports = [
            expose(port("d"), d_column),
            expose(port("g"), g_column),
            expose(port("s"), rail_pin),
        ],
    )
