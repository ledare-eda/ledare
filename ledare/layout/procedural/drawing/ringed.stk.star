# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""MP in a guard ring of vdd, its bulk, and a second ring of the substrate's
taps around that, on s, the ground port that ties the substrate: each
ring's net one of the schematic's (decisions/rows.md, "A tap row's net is
one of the schematic's, ...")."""

def layout():
    """The rings and the row, the drain's and the gate's columns, and the source's strap.

    Returns:
      The checked physical interface.
    """
    place_rows([
        rail("outer", "s"),
        rail("top", "vdd"),
        row("p", "MP", sd = "up"),
        rail("bottom", "vdd", ring = "top"),
        rail("outer_bottom", "s", ring = "outer"),
    ])

    [d] = contacts("p", "d")
    [g] = gate("p", "g")
    [source] = contacts("p", "vdd")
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
    vdd_pin = terminal("vdd_rail", source = "top.rail")
    segment("vdd_strap", source, vdd_pin, layer = "m1", direction = "up")
    return interface(
        ports = [
            port("d", d_column),
            port("g", g_column),
            port("vdd", vdd_pin),
            port("s", terminal("s_rail", source = "outer.rail")),
        ],
    )
