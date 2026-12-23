# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked two-stage procedural parent sharing one L-shaped terminal across orthogonal vias and downward access()."""

def layout():
    """Draw the buffer with shared-terminal orthogonal vias and downward access() on both sites.

    Returns:
      The authored physical interface for the buffer layout.
    """
    stages = cells("stages", "X1 X2")
    placed = place_rows([stages])
    x1 = placed.cell(part("X1"))
    x2 = placed.cell(part("X2"))

    # Share one terminal on L-shaped X1.y across orthogonal `two_x` and `two_y`
    # vias plus a downward native access(), and escape downward from inverted-U X2.a.
    tm = route_point("t_mid_l", source = x1.port("y").site())
    ex = via("extra_x", bottom = "m3", top = "m4", at = tm, cuts = "two_x")
    via("extra_y", bottom = "m2", top = "m3", at = tm, cuts = "two_y")
    a_mid_l = access("a_mid_l", tm, layer = "m4", side = "down")
    top_to_bottom(ex, a_mid_l.landing, name = "drop", layers = ["m4"])
    v_mid_r = access("v_mid_r", route_point("t_mid_r", source = x2.port("a").site()), layer = "m4", side = "down").landing
    mid_seg = segment("s_mid", a_mid_l.landing, v_mid_r, layer = "m4", direction = "right")

    # Route vdd across X1.vdd and X2.vdd on m4 reaching left and right edges.
    v_vdd_l = land("v_vdd_l", route_point("t_vdd_l", source = x1.port("vdd").site()), top = "m4")
    v_vdd_r = land("v_vdd_r", route_point("t_vdd_r", source = x2.port("vdd").site()), top = "m4")
    segment("s_vdd_l", boundary("b_vdd_l", layer = "m4", side = "left"), v_vdd_l, layer = "m4", direction = "right")
    vdd_mid = segment("s_vdd_m", v_vdd_l, v_vdd_r, layer = "m4", direction = "right")
    segment("s_vdd_r", v_vdd_r, boundary("b_vdd_r", layer = "m4", side = "right"), layer = "m4", direction = "right")

    # Route vss across X1.vss and X2.vss on m4 reaching left and right edges.
    v_vss_l = land("v_vss_l", route_point("t_vss_l", source = x1.port("vss").site()), top = "m4")
    v_vss_r = land("v_vss_r", route_point("t_vss_r", source = x2.port("vss").site()), top = "m4")
    segment("s_vss_l", boundary("b_vss_l", layer = "m4", side = "left"), v_vss_l, layer = "m4", direction = "right")
    vss_mid = segment("s_vss_m", v_vss_l, v_vss_r, layer = "m4", direction = "right")
    segment("s_vss_r", v_vss_r, boundary("b_vss_r", layer = "m4", side = "right"), layer = "m4", direction = "right")

    top_to_bottom(vdd_mid, vss_mid, mid_seg, name = "m4_stack")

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
                optional_sites = ["bus"],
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
            connect(port("vdd"), all_of = ["left", "right"]),
            connect(port("vss"), any_of = ["left", "right"]),
        ],
    )
