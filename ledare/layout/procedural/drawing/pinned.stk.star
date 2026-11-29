# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""transistor.stk.star, its drain's and gate's pins placed along their edges
where the parameters state them (`pins_at`)."""

def layout():
    """The transistor's rows and routes, its pins where the parameters state them."""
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
    export("d", d_column)
    export("g", g_column)
    export("s", rail_pin)
    above(bound("ground"), drain.landing, bound("m1"), name = "drain_lane")
    pins_at(p().pins)
