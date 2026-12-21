# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Nested private subcells where `outer` lands wholly inside `X1.vdd:left` on `inner`'s unbridged M1 union."""

def inner():
    """Place `X1` and expose an unbridged union of `X1.vdd:left` and `X1.vdd:right`.

    Returns:
      The private physical interface whose unbridged union lacks an external bridge.
    """
    stage = cells("stage", "X1")
    placed = place_rows([stage])
    x1 = placed.instance("X1")
    return interface(
        ports = [
            port("a", x1.port("a").site()),
            port("y", x1.port("y").site()),
            port("vdd", union(x1.port("vdd").site("left"), x1.port("vdd").site("right"))),
            port("vss", x1.port("vss").site()),
        ],
    )

def outer():
    """Place `inner` and land an M2 via wholly inside `X1.vdd:left` without straddling the seam.

    Returns:
      The private physical interface exposing the M2 feed while `inner`'s private union stays unbridged.
    """
    stage = cells("stage", inner)
    placed = place_rows([stage])
    inst = placed.instance(inner)
    supply = terminal("vdd_t", source = inst.port("vdd").site())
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
        ports = [
            port("a", inst.port("a").site()),
            port("y", inst.port("y").site()),
            port("vdd", run(feed)),
            port("vss", inst.port("vss").site()),
        ],
    )

def layout():
    """Place `outer` at depth 2 and re-export its ports.

    Returns:
      The authored physical interface forwarding `outer`'s ports.
    """
    stage = cells("stage", outer)
    placed = place_rows([stage])
    inst = placed.instance(outer)
    return interface(
        ports = [
            port("a", inst.port("a").site()),
            port("y", inst.port("y").site()),
            port("vdd", inst.port("vdd").site()),
            port("vss", inst.port("vss").site()),
        ],
    )
