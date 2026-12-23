# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell, `half`, of two narrow transistors across a break, whose drains'
pins stand nearer each other than two runs on m4 of the block's width may: the
block steps d's aside on m4 from its landing before it runs up."""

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
    for signal in ("d", "e"):
        [drain] = contacts(m, net(signal))
        reach = access(signal + "_reach", drain, layer = "m3", side = "up")
        column = segment(
            signal + "_column",
            reach.landing,
            boundary(signal + "_top", layer = "m3", side = "top"),
            layer = "m3",
            direction = "up",
            min_width = 500,
        )
        ports.append(expose(net(signal), column))
    return interface(exports = ports)

def layout():
    """The subcell alone in its row, d's and e's pins run up on m4.

    Returns:
      The checked physical interface.
    """
    width = 1600 if pdk() == "gf180mcuD" else 1000
    core = cell("core", subcell(half))
    place_rows([core])
    ports = [expose(port(signal), contacts(core, net(signal))[0]) for signal in ("g", "h", "s")]
    [d] = contacts(core, net("d"))
    d_land = land("d_land", d, top = "m4")
    d_foot = junction("d_foot", layer = "m4")
    segment("d_step", d_land, d_foot, layer = "m4", direction = "left")
    d_edge = boundary("d_edge", layer = "m4", side = "top")
    d_run = segment("d_run", d_foot, d_edge, layer = "m4", direction = "up", min_width = width)
    [e] = contacts(core, net("e"))
    e_land = land("e_land", e, top = "m4")
    e_edge = boundary("e_edge", layer = "m4", side = "top")
    e_run = segment("e_run", e_land, e_edge, layer = "m4", direction = "up", min_width = width)
    left_to_right(d_run, e_run)
    ports.append(expose(port("d"), d_run))
    ports.append(expose(port("e"), e_run))
    return interface(exports = ports)
