# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell, `pair`, of a diode-connected MA, on k, a net that it exports
nothing of, beside MB: MA's drain reached on m2 above the row and run round
its left end to its head's access below it; MB's drain, y, reached on m3
and run to the top edge, and its gate, g, to the bottom edge, its pins; and
the sources strapped up to the tap's rail, vss's pin. The block's own
layout places it alone in a row of cells and passes its pins through."""

def pair():
    """The row and its tap, k's loop round the row, the columns and the straps.

    Returns:
      The checked physical interface.
    """
    m = row("m", "MA MB", sd = "up")
    place_rows([
        rail("ground", net("vss")),
        m,
    ])
    for i, s in enumerate(contacts(m, net("vss"))):
        contact = route_point("s_rail%d" % i, source = "ground.rail")
        segment("s_strap%d" % i, s, contact, layer = "m1", direction = "up")
    vss_pin = route_point("vss_pin", source = "ground.rail")
    [y] = contacts(m, net("y"))
    reach = access("y_reach", y, layer = "m3", side = "up")
    column = segment(
        "y_column",
        reach.landing,
        boundary("y_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    [g] = gate(m, net("g"))
    g_reach = access("g_reach", g, layer = "m3", side = "down")
    g_column = segment(
        "g_column",
        g_reach.landing,
        boundary("g_bottom", layer = "m3", side = "bottom"),
        layer = "m3",
        direction = "down",
    )
    [drain] = contacts(m, net("k"))
    [head] = gate(m, net("k"))
    up = access("k_up", drain, layer = "m2", side = "up")
    down = access("k_down", head, layer = "m2", side = "down")
    top = junction("k_top", layer = "m2")
    bottom = junction("k_bottom", layer = "m2")
    segment("k_over", up.landing, top, layer = "m2", direction = "left")
    segment("k_side", top, bottom, layer = "m2", direction = "down")
    segment("k_under", bottom, down.landing, layer = "m2", direction = "right")
    left_to_right(top, bound(m), own = True, name = "k_beyond")
    return interface(
        exports = [
            expose(net("vss"), vss_pin),
            expose(net("y"), column),
            expose(net("g"), g_column),
        ],
    )

def layout():
    """The subcell alone in its row, its pins passed through.

    Returns:
      The checked physical interface.
    """
    core = cell("core", subcell(pair))
    place_rows([core])
    return interface(
        exports = [expose(port(signal), contacts(core, net(signal))[0]) for signal in ("g", "vss", "y")],
    )
