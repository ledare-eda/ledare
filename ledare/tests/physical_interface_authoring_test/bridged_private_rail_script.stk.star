# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural parent landing on a composite private M1 site bridged across M2."""

def inner():
    """Join `X1.vdd:left` and `X1.vdd:right` with two M1->M2 vias and an off-rail M2 strap.

    Returns:
      The private physical interface exposing the M2-bridged M1 `vdd` union.
    """
    stage = cell("stage", part("X1"))
    placed = place_rows([stage])
    x1 = placed.cell(part("X1"))
    left = route_point("l", source = x1.port("vdd").site("left"))
    right = route_point("r", source = x1.port("vdd").site("right"))
    v1 = land("v1", left, top = "m2")
    v2 = land("v2", right, top = "m2")
    a = junction("a_j", layer = "m2")
    b = junction("b_j", layer = "m2")
    ll = segment("left", v1, a, layer = "m2", direction = "down")
    rr = segment("right", v2, b, layer = "m2", direction = "down")
    s = segment("strap", a, b, layer = "m2", direction = "right")
    top_to_bottom(v1, s, name = "off_rail")
    statement(line_at(midline(ll), x = -1200))
    statement(line_at(midline(rr), x = {"gf180mcuD": 3500, "sky130A": 2200}[pdk()]))
    statement(line_at(midline(s), y = {"gf180mcuD": 6800, "sky130A": 6000}[pdk()]))
    return interface(
        exports = [
            expose(net("a"), x1.port("a").site()),
            expose(net("y"), x1.port("y").site()),
            expose(net("vdd"), union(x1.port("vdd").site("left"), x1.port("vdd").site("right"))),
            expose(net("vss"), x1.port("vss").site()),
        ],
    )

def layout():
    """Land a centered M2 via on `inner`'s bridged private M1 `vdd` site.

    Returns:
      The authored physical interface exporting the M2 `vdd` feed.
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
    statement(line_at(midline(feed), x = 0))
    return interface(
        exports = [
            expose(port("a"), inst.site(net("a"))),
            expose(port("y"), inst.site(net("y"))),
            expose(port("vdd"), run(feed)),
            expose(port("vss"), inst.site(net("vss"))),
        ],
    )
