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
    """M1 and M2 across a break, their gates, sources and drains."""
    place_rows([
        rail("ground", "s"),
        row("m", "M1 / M2", sd = "up"),
    ])
    for net in ("g", "h"):
        [g] = gate("m", net)
        reach = access(net + "_reach", g, layer = "m3", side = "down")
        column = segment(
            net + "_column",
            reach.landing,
            boundary(net + "_bottom", layer = "m3", side = "bottom"),
            layer = "m3",
            direction = "down",
        )
        export(net, column)
    for k, s in enumerate(contacts("m", "s")):
        pin = terminal("s_rail%d" % k, source = "ground.rail")
        segment("s_strap%d" % k, s, pin, layer = "m1", direction = "up")
    export("s", terminal("s_pin", source = "ground.rail"))
    [first, _] = contacts("m", "d")
    reach = access("d_reach", first, layer = "m3", side = "up")
    column = segment(
        "d_column",
        reach.landing,
        boundary("d_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    export("d", column)
    [_, second] = contacts("m", "d")
    export("d", second)

def layout():
    """The subcell alone in its row; d's pins joined from M2's on m1."""
    place_rows([cells("core", half)])
    for net in ("g", "h", "s"):
        for pin in contacts("core", net):
            export(net, pin)
    [first, second] = contacts("core", "d")
    takeoff = via("d_takeoff", bottom = "m1", top = "m3")
    turn = junction("d_turn", layer = "m3")
    segment("d_start", second, takeoff, layer = "m1", direction = "right")
    segment("d_up", takeoff, turn, layer = "m3", direction = "up")
    segment("d_join", turn, first, layer = "m3", direction = "left")
    export("d", first)
