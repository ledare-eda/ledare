# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell, `half`, of two narrow transistors across a break below the
tap of their sources, whose drains cross its cut: M1's, d, reached on m3 and
run to the top edge, its pin; M2's, e, exported at its contact alone, which
nothing of the subcell's draws metal on. The block's own layout places it
alone in a row of cells, passes d's, g's and s's pins through, and lands
on m4 on e's, which a via's pad, taller than its window, can't stand on."""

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
    [d] = contacts("m", "d")
    reach = access("d_reach", d, layer = "m3", side = "up")
    column = segment(
        "d_column",
        reach.landing,
        boundary("d_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    export("d", column)
    [e] = contacts("m", "e")
    export("e", e)

def layout():
    """The subcell alone in its row; e's pin landed on m4, the others passed through."""
    place_rows([cells("core", half)])
    for net in ("d", "g", "h", "s"):
        for pin in contacts("core", net):
            export(net, pin)
    [e] = contacts("core", "e")
    e_land = land("e_land", e, top = "m4")
    e_column = segment(
        "e_column",
        e_land,
        boundary("e_top", layer = "m4", side = "top"),
        layer = "m4",
        direction = "up",
    )
    export("e", e_column)
