# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""One transistor below the tap of its source and body, as transistor.stk.star
draws it, but the tap's rail continued on m1 to the cell's left and right
edges, a continuation from each end of it, each end a terminal of its own,
and the rail and its pieces the source's pin, one rectangle from edge to
edge (`parts`)."""

def layout():
    """The transistor's row and tap, its drain's, gate's and source's routes, and its rail continued."""
    place_rows([
        rail("ground", "s"),
        row("m1", "M1", sd = "up"),
    ])

    [d] = contacts("m1", "d")
    [g] = gate("m1", "g")
    [s] = contacts("m1", "s")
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
    rail_pin = terminal("s_rail", source = "ground.rail")
    segment("s_strap", s, rail_pin, layer = "m1", direction = "up")
    left_end = terminal("s_left_end", source = "ground.rail")
    right_end = terminal("s_right_end", source = "ground.rail")
    left = segment(
        "s_left",
        left_end,
        boundary("s_left_edge", layer = "m1", side = "left"),
        layer = "m1",
        direction = "left",
        continues = True,
    )
    right = segment(
        "s_right",
        right_end,
        boundary("s_right_edge", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
    export("d", d_column)
    export("g", g_column)
    export("s", left, parts = [left_end, right])
    above(bound("ground"), drain.landing, bound("m1"), name = "drain_lane")
