# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural buffer landing an M2 via on a private M1 union of abutted child rails."""

def inner():
    """Place `X1 X2` abutted so `X1.vdd` and `X2.vdd` form a direct M1 mating seam.

    Returns:
      The private physical interface with the two directly mated M1 rails exposed as one site.
    """
    stages = cells("stages", "X1 X2")
    placed = place_rows([stages])
    x1 = placed.cell(part("X1"))
    x2 = placed.cell(part("X2"))

    v_mid_l = land("v_mid_l", route_point("t_mid_l", source = x1.port("y").site()), top = "m4")
    v_mid_r = land("v_mid_r", route_point("t_mid_r", source = x2.port("a").site()), top = "m4")
    s_mid = segment("s_mid", v_mid_l, v_mid_r, layer = "m4", direction = "right")

    v_vss_l = land("v_vss_l", route_point("t_vss_l", source = x1.port("vss").site()), top = "m4")
    v_vss_r = land("v_vss_r", route_point("t_vss_r", source = x2.port("vss").site()), top = "m4")
    s_vss = segment("s_vss", v_vss_l, v_vss_r, layer = "m4", direction = "right")

    top_to_bottom(s_mid, s_vss, name = "m4_stack")

    return interface(
        exports = [
            expose(net("a"), x1.port("a").site()),
            expose(net("y"), x2.port("y").site()),
            expose(net("vdd"), union(x1.port("vdd").site(), x2.port("vdd").site())),
            expose(net("vss"), x1.port("vss").site()),
        ],
    )

def layout():
    """Land an M2 via across the private M1 union to test physically accurate cut witnesses.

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
    statement(line_at(midline(feed), x = {"gf180mcuD": 0, "sky130A": 260}[pdk()]))
    return interface(
        exports = [
            expose(port("a"), inst.site(net("a"))),
            expose(port("y"), inst.site(net("y"))),
            expose(port("vdd"), run(feed)),
            expose(port("vss"), inst.site(net("vss"))),
        ],
    )
