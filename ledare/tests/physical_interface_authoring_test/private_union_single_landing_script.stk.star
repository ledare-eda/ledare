# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Nested private subcells where `outer` lands wholly inside `X1.vdd:left` on `inner`'s unbridged M1 union."""

def inner():
    """Place `X1` and expose an unbridged union of `X1.vdd:left` and `X1.vdd:right`.

    Returns:
      The private physical interface whose unbridged union lacks an external bridge.
    """
    stage = cell("stage", part("X1"))
    placed = place_rows([stage])
    x1 = placed.cell(part("X1"))
    return interface(
        exports = [
            expose(net("a"), x1.port("a").site()),
            expose(net("y"), x1.port("y").site()),
            expose(net("vdd"), union(x1.port("vdd").site("left"), x1.port("vdd").site("right"))),
            expose(net("vss"), x1.port("vss").site()),
        ],
    )

def outer():
    """Place `inner` and land an M2 via wholly inside `X1.vdd:left` without straddling the seam.

    Returns:
      The private physical interface exposing the M2 feed while `inner`'s private union stays unbridged.
    """
    stage = cell("stage", subcell(inner))
    placed = place_rows([stage])
    inst = placed.cell(subcell(inner))
    supply = route_point("vdd_t", source = inst.site(net("vdd")))
    v = land("v", supply, top = "m2")
    feed = segment(
        "feed",
        v,
        boundary("vdd_top", layer = "m2", side = "top"),
        layer = "m2",
        direction = "up",
    )
    statement(line_at(midline(feed), x = -1200))
    return interface(
        exports = [
            expose(net("a"), inst.site(net("a"))),
            expose(net("y"), inst.site(net("y"))),
            expose(net("vdd"), run(feed)),
            expose(net("vss"), inst.site(net("vss"))),
        ],
    )

def layout():
    """Place `outer` at depth 2 and re-export its ports.

    Returns:
      The authored physical interface forwarding `outer`'s ports.
    """
    stage = cell("stage", subcell(outer))
    placed = place_rows([stage])
    inst = placed.cell(subcell(outer))
    return interface(
        exports = [
            expose(port("a"), inst.site(net("a"))),
            expose(port("y"), inst.site(net("y"))),
            expose(port("vdd"), inst.site(net("vdd"))),
            expose(port("vss"), inst.site(net("vss"))),
        ],
    )
