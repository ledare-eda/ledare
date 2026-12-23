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
    outer = rail("outer", net("s"))
    top = rail("top", net("vdd"))
    p_row = row("p", "MP", sd = "up")
    place_rows([
        outer,
        top,
        p_row,
        rail("bottom", net("vdd"), ring = top),
        rail("outer_bottom", net("s"), ring = outer),
    ])

    [d] = contacts(p_row, net("d"))
    [g] = gate(p_row, net("g"))
    [source] = contacts(p_row, net("vdd"))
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
    vdd_pin = route_point("vdd_rail", source = "top.rail")
    segment("vdd_strap", source, vdd_pin, layer = "m1", direction = "up")
    return interface(
        exports = [
            expose(port("d"), d_column),
            expose(port("g"), g_column),
            expose(port("vdd"), vdd_pin),
            expose(port("s"), route_point("s_rail", source = "outer.rail")),
        ],
    )
