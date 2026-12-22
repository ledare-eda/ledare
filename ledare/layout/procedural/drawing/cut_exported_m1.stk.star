# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell, `half`, of two narrow transistors across a break below the
tap of their sources, whose drains cross its cut: M1's, d, reached on m3 and
run to the top edge, its pin; M2's, e, exported at its contact alone, which
nothing of the subcell's draws metal on, which the subcell grows. The
block's own layout places it alone in a row of cells, passes d's, g's, h's
and s's pins through, and runs e on m1 from its pin to the right edge: the
block's m1 and the subcell's pad are one piece."""

def half():
    """M1 and M2 across a break, their gates, sources and drains.

    Returns:
      The checked physical interface.
    """
    m = row("m", "M1 / M2", sd = "up")
    place_rows([
        rail("ground", "s"),
        m,
    ])
    ports = []
    for net in ("g", "h"):
        [g] = gate(m, net)
        reach = access(net + "_reach", g, layer = "m3", side = "down")
        column = segment(
            net + "_column",
            reach.landing,
            boundary(net + "_bottom", layer = "m3", side = "bottom"),
            layer = "m3",
            direction = "down",
        )
        ports.append(port(net, column))
    for k, s in enumerate(contacts(m, "s")):
        pin = terminal("s_rail%d" % k, source = "ground.rail")
        segment("s_strap%d" % k, s, pin, layer = "m1", direction = "up")
    ports.append(port("s", terminal("s_pin", source = "ground.rail")))
    [d] = contacts(m, "d")
    reach = access("d_reach", d, layer = "m3", side = "up")
    column = segment(
        "d_column",
        reach.landing,
        boundary("d_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    ports.append(port("d", column))
    [e] = contacts(m, "e")
    ports.append(port("e", e))
    return interface(ports = ports)

def layout():
    """The subcell alone in its row; e run on m1 to the right edge.

    Returns:
      The checked physical interface.
    """
    core = cells("core", half)
    place_rows([core])
    ports = [port(net, contacts(core, net)[0]) for net in ("d", "g", "h", "s")]
    [e] = contacts(core, "e")
    run = segment(
        "e_run",
        e,
        boundary("e_right", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
    )
    ports.append(port("e", run))
    return interface(ports = ports)
