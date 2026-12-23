# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked two-stage buffer procedural layout declaring two distinct `any_of` choices on `vdd`."""

def layout():
    """Draw the two-stage buffer and return its checked physical interface.

    Returns:
      The authored physical interface with `any_of(["left", "bus"])` and `any_of(["left", "right"])`.
    """
    stages = cells("stages", "X1 X2")
    placed = place_rows([stages])
    x1 = placed.cell(part("X1"))
    x2 = placed.cell(part("X2"))

    v_mid_l = land("v_mid_l", route_point("t_mid_l", source = x1.port("y").site()), top = "m4")
    v_mid_r = land("v_mid_r", route_point("t_mid_r", source = x2.port("a").site()), top = "m4")
    mid_seg = segment("s_mid", v_mid_l, v_mid_r, layer = "m4", direction = "right")

    v_vdd_l = land("v_vdd_l", route_point("t_vdd_l", source = x1.port("vdd").site()), top = "m4")
    v_vdd_r = land("v_vdd_r", route_point("t_vdd_r", source = x2.port("vdd").site()), top = "m4")
    segment("s_vdd_l", boundary("b_vdd_l", layer = "m4", side = "left"), v_vdd_l, layer = "m4", direction = "right")
    vdd_mid = segment("s_vdd_m", v_vdd_l, v_vdd_r, layer = "m4", direction = "right")
    segment("s_vdd_r", v_vdd_r, boundary("b_vdd_r", layer = "m4", side = "right"), layer = "m4", direction = "right")

    v_vss_l = land("v_vss_l", route_point("t_vss_l", source = x1.port("vss").site()), top = "m4")
    v_vss_r = land("v_vss_r", route_point("t_vss_r", source = x2.port("vss").site()), top = "m4")
    segment("s_vss_l", boundary("b_vss_l", layer = "m4", side = "left"), v_vss_l, layer = "m4", direction = "right")
    vss_mid = segment("s_vss_m", v_vss_l, v_vss_r, layer = "m4", direction = "right")
    segment("s_vss_r", v_vss_r, boundary("b_vss_r", layer = "m4", side = "right"), layer = "m4", direction = "right")

    top_to_bottom(vdd_mid, mid_seg, vss_mid, name = "m4_stack")

    return interface(
        exports = [
            expose(port("a"), x1.port("a").site()),
            expose(port("y"), x2.port("y").site()),
            expose(
                port("vdd"),
                sites = {
                    "bus": run(vdd_mid),
                    "left": x1.port("vdd").site(),
                    "right": x2.port("vdd").site(),
                },
            ),
            expose(
                port("vss"),
                sites = {
                    "left": x1.port("vss").site(),
                    "right": x2.port("vss").site(),
                },
            ),
        ],
        landmarks = {
            "rails_mid": landmark_of(part("X1"), "rails_mid"),
            "vdd_bus": midline(vdd_mid),
        },
        requires_from_parent = [
            connect(port("vdd"), any_of = ["left", "bus"]),
            connect(port("vdd"), any_of = ["left", "right"]),
            connect(port("vss"), any_of = ["left", "right"]),
        ],
    )
