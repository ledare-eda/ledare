# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell, `half`, of two narrow transistors across a break below the
tap of their sources, whose drains cross its cut: M1's, d, reached on m3 and
run to the top edge, its pin; M2's, e, exported at its contact alone, which
nothing of the subcell's draws metal on. The block's own layout places it
alone in a row of cells, passes d's, g's and s's pins through, and lands
on m4 on e's, which a via's pad, taller than its window, can't stand on."""

def half():
    """M1 and M2 across a break, their gates, sources and drains.

    Returns:
      The checked physical interface.
    """
    m = row("m", "M1 / M2", sd = "up")
    place_rows([
        rail("ground", net("s")),
        m,
    ])
    ports = []
    for signal in ("g", "h"):
        [g] = gate(m, net(signal))
        reach = access(signal + "_reach", g, layer = "m3", side = "down")
        column = segment(
            signal + "_column",
            reach.landing,
            boundary(signal + "_bottom", layer = "m3", side = "bottom"),
            layer = "m3",
            direction = "down",
        )
        ports.append(expose(net(signal), column))
    for k, s in enumerate(contacts(m, net("s"))):
        contact = route_point("s_rail%d" % k, source = "ground.rail")
        segment("s_strap%d" % k, s, contact, layer = "m1", direction = "up")
    ports.append(expose(net("s"), route_point("s_pin", source = "ground.rail")))
    [d] = contacts(m, net("d"))
    reach = access("d_reach", d, layer = "m3", side = "up")
    column = segment(
        "d_column",
        reach.landing,
        boundary("d_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    ports.append(expose(net("d"), column))
    [e] = contacts(m, net("e"))
    ports.append(expose(net("e"), e))
    return interface(exports = ports)

def layout():
    """The subcell alone in its row; e's pin landed on m4, the others passed through.

    Returns:
      The checked physical interface.
    """
    core = cell("core", subcell(half))
    place_rows([core])
    ports = [expose(port(signal), contacts(core, net(signal))[0]) for signal in ("d", "g", "h", "s")]
    [e] = contacts(core, net("e"))
    e_land = land("e_land", e, top = "m4")
    e_column = segment(
        "e_column",
        e_land,
        boundary("e_top", layer = "m4", side = "top"),
        layer = "m4",
        direction = "up",
    )
    ports.append(expose(port("e"), e_column))
    return interface(exports = ports)
