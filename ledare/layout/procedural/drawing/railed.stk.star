# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""One transistor below the tap of its source and body, as transistor.stk.star
draws it, but the tap's rail continued on m1 to the cell's left and right
edges, a continuation from each end of it, each end a terminal of its own,
and the rail and its pieces the source's pin, one rectangle from edge to
edge (`parts`)."""

def layout():
    """The transistor's row and tap, its drain's, gate's and source's routes, and its rail continued.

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
    left_end = route_point("s_left_end", source = "ground.rail", continues = True)
    right_end = route_point("s_right_end", source = "ground.rail", continues = True)
    segment(
        "s_left",
        left_end,
        boundary("s_left_edge", layer = "m1", side = "left"),
        layer = "m1",
        direction = "left",
    )
    segment(
        "s_right",
        right_end,
        boundary("s_right_edge", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
    )
    top_to_bottom(bound(ground), drain.landing, bound(m1), name = "drain_lane")
    return interface(
        exports = [
            expose(port("d"), d_column),
            expose(port("g"), g_column),
            expose(port("s"), ground),
        ],
    )
