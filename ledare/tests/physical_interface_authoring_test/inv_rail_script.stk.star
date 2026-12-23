# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked leaf inverter exporting its full-width M1 `vdd` rail for direct abutment."""

PIN_WIDTH = {"gf180mcuD": 0, "sky130A": 330}[pdk()]

def layout():
    """Draw the leaf inverter exporting full-width M1 `vdd` from left to right edge.

    Returns:
      The authored physical interface with `vdd` spanning the full cell width on M1.
    """
    vdd_rail = rail("vdd", net("vdd"))
    pmos_row = row("pmos", "MP", sd = "up")
    nmos_row = row("nmos", "MN", sd = "down")
    vss_rail = rail("vss", net("vss"))
    place_rows([vdd_rail, pmos_row, nmos_row, vss_rail])

    for i, c in enumerate(contacts(pmos_row, net("vdd"))):
        segment("vdd_strap_%d" % i, c, route_point("vdd_t_%d" % i, source = "vdd.rail"), layer = "m1", direction = "up")
    for i, c in enumerate(contacts(nmos_row, net("vss"))):
        segment("vss_strap_%d" % i, c, route_point("vss_t_%d" % i, source = "vss.rail"), layer = "m1", direction = "down")

    vdd_left_via = via("vdd_via", bottom = "m1", top = "m3")
    segment("vdd_ext_l", route_point("vdd_el", source = "vdd.rail", continues = True), vdd_left_via, layer = "m1", direction = "left")
    segment("vdd_to_l", vdd_left_via, boundary("vdd_bl", layer = "m1", side = "left"), layer = "m1", direction = "left")
    segment("vdd_to_r", route_point("vdd_er", source = "vdd.rail", continues = True), boundary("vdd_br", layer = "m1", side = "right"), layer = "m1", direction = "right")

    vss_right_via = via("vss_via", bottom = "m1", top = "m3")
    segment("vss_ext_r", route_point("vss_er", source = "vss.rail", continues = True), vss_right_via, layer = "m1", direction = "right")
    segment("vss_to_r", vss_right_via, boundary("vss_br", layer = "m1", side = "right"), layer = "m1", direction = "right")
    segment("vss_to_l", route_point("vss_el", source = "vss.rail", continues = True), boundary("vss_bl", layer = "m1", side = "left"), layer = "m1", direction = "left")

    vdd_col_up = segment("vdd_col_up", vdd_left_via, boundary("vdd_top", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)
    segment("vdd_col_dn", vdd_left_via, boundary("vdd_bot", layer = "m3", side = "bottom"), layer = "m3", direction = "down", min_width = PIN_WIDTH)

    vss_col_up = segment("vss_col_up", vss_right_via, boundary("vss_top", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)
    segment("vss_col_dn", vss_right_via, boundary("vss_bot", layer = "m3", side = "bottom"), layer = "m3", direction = "down", min_width = PIN_WIDTH)

    [gp] = gate(pmos_row, net("a"))
    [gn] = gate(nmos_row, net("a"))
    a_mid = via("a_mid", bottom = "m1", top = "m2")
    segment("a_up", a_mid, gp, layer = "m1", direction = "up")
    segment("a_dn", a_mid, gn, layer = "m1", direction = "down")
    a_via = via("a_via", bottom = "m2", top = "m3")
    a_l = segment("a_l", a_via, a_mid, layer = "m2", direction = "right")
    a_col_up = segment("a_col_up", a_via, boundary("a_top", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)
    segment("a_col_dn", a_via, boundary("a_bot", layer = "m3", side = "bottom"), layer = "m3", direction = "down", min_width = PIN_WIDTH)

    [yp_c] = contacts(pmos_row, net("y"))
    [yn_c] = contacts(nmos_row, net("y"))
    yp_a = access("yp_a", yp_c, layer = "m2", side = "down")
    yn_a = access("yn_a", yn_c, layer = "m2", side = "down")
    yp_via = via("yp_via", bottom = "m2", top = "m3")
    yn_via = via("yn_via", bottom = "m2", top = "m3")
    segment("yp_h", yp_via, yp_a.landing, layer = "m2", direction = "right")
    segment("yn_h", yn_via, yn_a.landing, layer = "m2", direction = "right")
    segment("y_mid", yn_via, yp_via, layer = "m3", direction = "up", min_width = PIN_WIDTH)
    y_top = segment("y_top", yp_via, boundary("y_top_b", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)

    top_to_bottom(bound(vdd_rail), bound(pmos_row), a_l, bound(nmos_row), yn_via, bound(vss_rail), name = "inv_stack")
    top_to_bottom(bound(vdd_rail), yp_via, a_l, name = "yp_stack")
    left_to_right(a_col_up, vdd_col_up, layers = ["m3"], name = "a_left_vdd")
    left_to_right(vdd_col_up, bound(pmos_row), name = "vdd_left_rows")
    left_to_right(bound(pmos_row), vss_col_up, name = "rows_left_vss")
    left_to_right(vdd_col_up, y_top, layers = ["m3"], name = "vdd_left_y")
    left_to_right(y_top, vss_col_up, layers = ["m3"], name = "y_left_vss")

    return interface(
        exports = [
            expose(port("a"), run(a_col_up)),
            expose(port("y"), run(y_top)),
            expose(port("vdd"), vdd_rail),
            expose(port("vss"), run(vss_col_up)),
        ],
        guarantees = [
            abut("left", "right"),
            reaches(port("vdd"), to = ["left", "right"]),
        ],
    )
