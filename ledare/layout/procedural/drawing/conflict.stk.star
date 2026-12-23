# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""transistor.stk.star, its drain's and gate's columns made by a function of
the script's and ordered both ways round on m3 by another, which the
lowering can't hold: its conflict names each of the script's things with
its place, the orders among them, and shows each place with the call of
the function that made it."""

def _column(name, start, side, direction):
    """A column on m3 from `start` to the cell's edge on `side`."""
    edge = boundary(name + "_edge", layer = "m3", side = side)
    return segment(name, start, edge, layer = "m3", direction = direction)

def _both_ways(one, other):
    """`one` left of `other` on m3, and `other` left of `one`."""
    left_to_right(one, other, layers = ["m3"], name = "there")
    left_to_right(other, one, layers = ["m3"], name = "back")

def layout():
    """The transistor's rows and routes, its columns ordered both ways round.

    Returns:
      The checked physical interface.
    """
    ground = rail("ground", net("s"))
    m1 = row("m1", "M1", sd = "up")
    place_rows([
        ground,
        m1,
    ])

    [d] = contacts(m1, net("d"))
    [g] = gate(m1, net("g"))
    [s] = contacts(m1, net("s"))
    drain = access("d_reach", d, layer = "m3", side = "up")
    d_column = _column("d_column", drain.landing, "top", "up")
    reach = access("g_reach", g, layer = "m3", side = "down")
    g_column = _column("g_column", reach.landing, "bottom", "down")
    rail_pin = route_point("s_rail", source = "ground.rail")
    segment("s_strap", s, rail_pin, layer = "m1", direction = "up")
    top_to_bottom(bound(ground), drain.landing, bound(m1), name = "drain_lane")
    _both_ways(d_column, g_column)
    return interface(
        exports = [
            expose(port("d"), d_column),
            expose(port("g"), g_column),
            expose(port("s"), rail_pin),
        ],
    )
