# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked procedural parent exercising reversed and via-split rail continuations with a side branch."""

def layout():
    """Place two inverters in separate frames and continue vdd and vss across them.

    Returns:
      The authored physical interface re-offering continuable supply rails and signal columns.
    """
    s_left = cell("s_left", part("X1"))
    s_right = cell("s_right", part("X2"))
    placed = place_rows(
        [
            frame("f_left", [s_left]),
            frame("f_right", [s_right]),
        ],
        align = (landmark_of(part("X1"), "rails_mid"), landmark_of(part("X2"), "rails_mid")),
    )
    x1 = placed.cell(part("X1"))
    x2 = placed.cell(part("X2"))

    s_x1_vdd = x1.port("vdd").site()
    s_x2_vdd = x2.port("vdd").site()
    s_x1_vss = x1.port("vss").site()
    s_x2_vss = x2.port("vss").site()

    # Reversed-direction m1 bridge joining X2.vdd leftward into X1.vdd plus outer edge extensions.
    vdd_l = segment(
        "vdd_l",
        route_point("t_vdd_x1_l", source = s_x1_vdd, continues = True),
        boundary("b_vdd_l", layer = "m1", side = "left"),
        layer = "m1",
        direction = "left",
    )
    vdd_bridge = segment(
        "vdd_bridge",
        route_point("t_vdd_x2_l", source = s_x2_vdd, continues = True),
        route_point("t_vdd_x1_r", source = s_x1_vdd, continues = True),
        layer = "m1",
        direction = "left",
    )
    vdd_r = segment(
        "vdd_r",
        route_point("t_vdd_x2_r", source = s_x2_vdd, continues = True),
        boundary("b_vdd_r", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
    )

    # Opposing-direction m1 bridge meeting at an intermediate m1-m2 via with an m2 side branch.
    v_vss_mid = via("v_vss_mid", bottom = "m1", top = "m2")
    vss_l = segment(
        "vss_l",
        route_point("t_vss_x1_l", source = s_x1_vss, continues = True),
        boundary("b_vss_l", layer = "m1", side = "left"),
        layer = "m1",
        direction = "left",
    )
    vss_from_x1 = segment(
        "vss_from_x1",
        route_point("t_vss_x1_r", source = s_x1_vss, continues = True),
        v_vss_mid,
        layer = "m1",
        direction = "right",
    )
    vss_from_x2 = segment(
        "vss_from_x2",
        route_point("t_vss_x2_l", source = s_x2_vss, continues = True),
        v_vss_mid,
        layer = "m1",
        direction = "left",
    )
    segment(
        "vss_m2_branch",
        v_vss_mid,
        boundary("b_vss_m2_top", layer = "m2", side = "top"),
        layer = "m2",
        direction = "up",
    )
    vss_r = segment(
        "vss_r",
        route_point("t_vss_x2_r", source = s_x2_vss, continues = True),
        boundary("b_vss_r", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
    )
    left_to_right(bound(s_left), v_vss_mid, bound(s_right), name = "vss_mid_in_gap")

    # Ordinary m4 landing on continuable m3 sites X1.y and X2.a.
    v_mid_l = land("v_mid_l", route_point("t_mid_l", source = x1.port("y").site()), top = "m4")
    v_mid_r = land("v_mid_r", route_point("t_mid_r", source = x2.port("a").site()), top = "m4")
    segment("s_mid", v_mid_l, v_mid_r, layer = "m4", direction = "right")

    return interface(
        exports = [
            expose(port("a"), x1.port("a").site()),
            expose(port("y"), x2.port("y").site()),
            expose(port("vdd"), union(s_x1_vdd, vdd_l, vdd_bridge, s_x2_vdd, vdd_r)),
            expose(port("vss"), union(s_x1_vss, vss_l, vss_from_x1, vss_from_x2, s_x2_vss, vss_r)),
        ],
        guarantees = [
            continuable(port("vdd"), along = vdd_bridge),
            continuable(port("vss"), along = vss_from_x1),
            continuable(port("a"), to = "top"),
            continuable(port("y"), to = "top"),
        ],
    )
