# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell, `half`, of two narrow transistors across a break below the
tap of their sources, whose drains, both on d, cross its cut: M1's reached
on m3 and run to the top edge, its pin, M2's exported at its contact alone,
which nothing of the subcell's draws metal on. The block's own layout places
it alone in a row of cells, passes g's, h's and s's pins through, and lands
on m4 on M2's, which a via's pad, taller than its window, can't stand on, to
join the two."""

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
    [first, _] = contacts(m, "d")
    reach = access("d_reach", first, layer = "m3", side = "up")
    column = segment(
        "d_column",
        reach.landing,
        boundary("d_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    [_, second] = contacts(m, "d")
    ports.append(port("d", sites = {"col": column, "pad": second}))
    return interface(ports = ports)

def layout():
    """The subcell alone in its row; d's pins joined on m4, the others passed through.

    Returns:
      The checked physical interface.
    """
    core = cells("core", half)
    place_rows([core])
    ports = [port(net, contacts(core, net)[0]) for net in ("g", "h", "s")]
    lands = [land("d_land%d" % k, pin, top = "m4") for k, pin in enumerate(contacts(core, "d"))]
    ports.append(port("d", segment("d_join", lands[0], lands[1], layer = "m4", direction = "right")))
    return interface(ports = ports)
