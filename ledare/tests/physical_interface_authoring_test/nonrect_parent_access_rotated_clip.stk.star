# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked two-stage procedural parent landing a downward `access()` on X1.y's
320 nm horizontal arm with a 400 nm m4 collector spanning past X1.y onto
X1's unexported backing stub."""

def layout():
    """Draw the buffer with a wide m4 collector aligned to X1.y's 320 nm arm.

    Returns:
      The authored physical interface for the buffer layout.
    """
    stages = cells("stages", "X1 X2")
    placed = place_rows([stages])
    x1 = placed.cell(part("X1"))
    x2 = placed.cell(part("X2"))

    # Land a downward access() with a 400 nm m4 collector on X1.y's 320 nm
    # horizontal arm so lowering must retain the rotated m3 pad (380x280 on
    # gf180mcuD, 380x320 on sky130A) and clip filled via3 cuts strictly before
    # X1's unexported backing stub.
    a_mid_l = access("a_mid_l", route_point("t_mid_l", source = x1.port("y").site()), layer = "m4", side = "down")
    v_mid_r = land("v_mid_r", route_point("t_mid_r", source = x2.port("a").site()), top = "m4")
    mid_corner = junction("mid_corner", layer = "m4")
    mid_seg = segment("s_mid", a_mid_l.landing, mid_corner, layer = "m4", direction = "right", min_width = 400)
    segment("s_mid_up", mid_corner, v_mid_r, layer = "m4", direction = "up")
    y_rect = x1.port("y").site().rect

    # `y_vert` is 400 nm wide, so `y_corner.y` (the centerline of the 320 nm
    # `y_arm`) sits 200 nm above `y_rect.y0`.
    statement(line_at(midline(mid_seg), y = y_rect.y0 + 200))
    statement(line_at(midline(a_mid_l.escape), x = y_rect.x0 + 200))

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

    top_to_bottom(vdd_mid, vss_mid, v_mid_r, mid_seg, name = "m4_stack")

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
