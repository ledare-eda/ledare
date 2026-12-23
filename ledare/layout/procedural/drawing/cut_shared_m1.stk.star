# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell, `half`, of two narrow transistors across a break below the
tap of their sources, whose drains, both on d, cross its cut: M1's reached
on m3 and run to the top edge, its pin, M2's exported at its contact alone,
which nothing of the subcell's draws metal on, d being taken in the row, so
that its pad keeps its one contact's metal. The block's own layout places it
alone in a row of cells, passes g's, h's and s's pins through, and runs m1
from M2's pin, which no via can stand on, to a via up to m3 and on to M1's
column: the block's m1 and the subcell's pad are one piece, which the
block's `finish` measures."""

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
    [first, _] = contacts(m, net("d"))
    reach = access("d_reach", first, layer = "m3", side = "up")
    column = segment(
        "d_column",
        reach.landing,
        boundary("d_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    [_, second] = contacts(m, net("d"))
    ports.append(expose(net("d"), sites = {"col": column, "pad": second}))
    return interface(exports = ports)

def layout():
    """The subcell alone in its row; d's pins joined from M2's on m1.

    Returns:
      The checked physical interface.
    """
    core = cell("core", subcell(half))
    place_rows([core])
    ports = [expose(port(signal), contacts(core, net(signal))[0]) for signal in ("g", "h", "s")]
    [first, second] = contacts(core, net("d"))
    takeoff = via("d_takeoff", bottom = "m1", top = "m3")
    turn = junction("d_turn", layer = "m3")
    segment("d_start", second, takeoff, layer = "m1", direction = "right")
    segment("d_up", takeoff, turn, layer = "m3", direction = "up")
    segment("d_join", turn, first, layer = "m3", direction = "left")
    ports.append(expose(port("d"), first))
    return interface(exports = ports)
