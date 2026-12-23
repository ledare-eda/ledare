# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked two-stage procedural parent using an explicit junction-aliased
`via(..., at = junction(...))` as a downward `access()` landing on X1.y's
320 nm horizontal arm with a 400 nm m4 collector spanning past X1.y onto
X1's unexported backing stub."""

def layout():
    """Draw the buffer with a junction-aliased access landing inside X1.y's 320 nm arm.

    Returns:
      The authored physical interface for the buffer layout.
    """
    stages = cells("stages", "X1 X2")
    placed = place_rows([stages])
    x1 = placed.cell(part("X1"))
    x2 = placed.cell(part("X2"))

    # Place the access landing via explicitly at a junction and pin the escape
    # strictly inside the 320 nm horizontal arm (clear of the 400 nm vertical
    # leg) so rotated pad retention and exact-site cut clipping are both
    # required on the junction-aliased access via.
    landing_j = junction("landing_j", layer = "m3")
    landing_v = via("landing_v", bottom = "m3", top = "m4", at = landing_j)
    a_mid_l = access(
        "a_mid_l",
        route_point("t_mid_l", source = x1.port("y").site(), native_area = True),
        landing = landing_v,
        side = "down",
    )
    v_mid_r = land("v_mid_r", route_point("t_mid_r", source = x2.port("a").site()), top = "m4")
    mid_corner = junction("mid_corner", layer = "m4")
    mid_seg = segment("s_mid", landing_v, mid_corner, layer = "m4", direction = "right", min_width = 400)
    segment("s_mid_up", mid_corner, v_mid_r, layer = "m4", direction = "up")
    y_rect = x1.port("y").site().rect
    statement(line_at(midline(mid_seg), y = y_rect.y0 + 200))
    statement(line_at(midline(a_mid_l.escape), x = y_rect.x0 + 600))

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
