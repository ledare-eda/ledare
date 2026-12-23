# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked procedural parent stacking two mating leaves with exact facing-end meet and re-offered forwards."""

def layout():
    """Stack X1 above X2 at zero gap, meet mid via facing offers, and re-offer forwarded ends.

    Returns:
      The authored physical interface for the stacked parent assembly.
    """
    upper = cell("upper", part("X1"))
    lower = cell("lower", part("X2"))
    meet(contact_set(upper, net("mid")), contact_set(lower, net("mid")))
    placed = place_rows(
        [upper, lower],
        gaps = [exact_gap(upper, lower, 0)],
    )
    x1 = placed.cell(part("X1"))
    x2 = placed.cell(part("X2"))

    # Continue supply rails straight leftward (vdd) and rightward (vss) into vertical m2 columns.
    v_vdd_u = via("v_vdd_u", bottom = "m1", top = "m2")
    v_vdd_l = via("v_vdd_l", bottom = "m1", top = "m2")
    segment("vdd_u_l", route_point("t_vdd_u", source = x1.port("vdd").site(), continues = True), v_vdd_u, layer = "m1", direction = "left")
    segment("vdd_l_l", route_point("t_vdd_l", source = x2.port("vdd").site(), continues = True), v_vdd_l, layer = "m1", direction = "left")
    vdd_top = segment("vdd_col_top", v_vdd_u, boundary("b_vdd_top", layer = "m2", side = "top"), layer = "m2", direction = "up")
    segment("vdd_col_mid", v_vdd_l, v_vdd_u, layer = "m2", direction = "up")
    segment("vdd_col_bot", v_vdd_l, boundary("b_vdd_bot", layer = "m2", side = "bottom"), layer = "m2", direction = "down")

    v_vss_u = via("v_vss_u", bottom = "m1", top = "m2")
    v_vss_l = via("v_vss_l", bottom = "m1", top = "m2")
    segment("vss_u_r", route_point("t_vss_u", source = x1.port("vss").site(), continues = True), v_vss_u, layer = "m1", direction = "right")
    segment("vss_l_r", route_point("t_vss_l", source = x2.port("vss").site(), continues = True), v_vss_l, layer = "m1", direction = "right")
    vss_top = segment("vss_col_top", v_vss_u, boundary("b_vss_top", layer = "m2", side = "top"), layer = "m2", direction = "up")
    segment("vss_col_mid", v_vss_l, v_vss_u, layer = "m2", direction = "up")
    segment("vss_col_bot", v_vss_l, boundary("b_vss_bot", layer = "m2", side = "bottom"), layer = "m2", direction = "down")

    left_to_right(vdd_top, bound(upper), name = "vdd_left_upper")
    left_to_right(vdd_top, bound(lower), name = "vdd_left_lower")
    left_to_right(bound(upper), vss_top, name = "upper_left_vss")
    left_to_right(bound(lower), vss_top, name = "lower_left_vss")

    return interface(
        exports = [
            forward(port("X1.a")),
            forward(port("X2.y")),
            expose(port("vdd"), run(vdd_top)),
            expose(port("vss"), run(vss_top)),
        ],
        landmarks = {
            "a_x": landmark_of(part("X1"), "a_col"),
            "mid_x": landmark_of(part("X1"), "y_col"),
            "supply_mid": midline(vdd_top, vss_top),
            "x2_a_x": landmark_of(part("X2"), "a_col"),
            "y_x": landmark_of(part("X2"), "y_col"),
        },
        guarantees = [
            reaches(port("a"), to = "top"),
            reaches(port("y"), to = "bottom"),
            reaches(port("vdd"), to = ["top", "bottom"]),
            reaches(port("vss"), to = ["top", "bottom"]),
            line_at(landmark("supply_mid"), x = 0),
        ],
    )
