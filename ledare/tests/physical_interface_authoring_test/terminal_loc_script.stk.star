# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural layout whose private subcell MOSFET gates (`MP`, `MN`) fail `connect_coverage` on `yl`."""

PIN_WIDTH = {"gf180mcuD": 0, "sky130A": 330}[pdk()]

def receiver():
    """Draw the leaf inverter subcell whose `pmos` and `nmos` rows own `MP` and `MN`.

    Returns:
      The private physical interface for the receiver subcell.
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
    segment("vdd_ext_l", route_point("vdd_el", source = "vdd.rail"), vdd_left_via, layer = "m1", direction = "left", continues = True)
    segment("vdd_to_l", vdd_left_via, boundary("vdd_bl", layer = "m1", side = "left"), layer = "m1", direction = "left", continues = True)
    segment("vdd_to_r", route_point("vdd_er", source = "vdd.rail"), boundary("vdd_br", layer = "m1", side = "right"), layer = "m1", direction = "right", continues = True)

    vss_right_via = via("vss_via", bottom = "m1", top = "m3")
    segment("vss_ext_r", route_point("vss_er", source = "vss.rail"), vss_right_via, layer = "m1", direction = "right", continues = True)
    segment("vss_to_r", vss_right_via, boundary("vss_br", layer = "m1", side = "right"), layer = "m1", direction = "right", continues = True)
    segment("vss_to_l", route_point("vss_el", source = "vss.rail"), boundary("vss_bl", layer = "m1", side = "left"), layer = "m1", direction = "left", continues = True)

    vdd_col_up = segment("vdd_col_up", vdd_left_via, boundary("vdd_top", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)
    segment("vdd_col_dn", vdd_left_via, boundary("vdd_bot", layer = "m3", side = "bottom"), layer = "m3", direction = "down", min_width = PIN_WIDTH)

    vss_col_up = segment("vss_col_up", vss_right_via, boundary("vss_top", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)
    segment("vss_col_dn", vss_right_via, boundary("vss_bot", layer = "m3", side = "bottom"), layer = "m3", direction = "down", min_width = PIN_WIDTH)

    [gp] = gate(pmos_row, net("yl"))
    [gn] = gate(nmos_row, net("yl"))
    a_mid = via("a_mid", bottom = "m1", top = "m2")
    segment("a_up", a_mid, gp, layer = "m1", direction = "up")
    segment("a_dn", a_mid, gn, layer = "m1", direction = "down")
    a_via = via("a_via", bottom = "m2", top = "m3")
    a_l = segment("a_l", a_via, a_mid, layer = "m2", direction = "right")
    a_col_up = segment("a_col_up", a_via, boundary("a_top", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)
    segment("a_col_dn", a_via, boundary("a_bot", layer = "m3", side = "bottom"), layer = "m3", direction = "down", min_width = PIN_WIDTH)

    [yp_c] = contacts(pmos_row, net("yr"))
    [yn_c] = contacts(nmos_row, net("yr"))
    yp_a = access("yp_a", yp_c, layer = "m2", side = "up")
    yn_a = access("yn_a", yn_c, layer = "m2", side = "down")
    yp_via = via("yp_via", bottom = "m2", top = "m3")
    yn_via = via("yn_via", bottom = "m2", top = "m3")
    segment("yp_h", yp_via, yp_a.landing, layer = "m2", direction = "right")
    segment("yn_h", yn_via, yn_a.landing, layer = "m2", direction = "right")
    segment("y_mid", yn_via, yp_via, layer = "m3", direction = "up", min_width = PIN_WIDTH)
    y_top = segment("y_top", yp_via, boundary("y_top_b", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)

    top_to_bottom(bound(vdd_rail), yp_via, bound(pmos_row), a_l, bound(nmos_row), yn_via, bound(vss_rail), name = "inv_stack")
    left_to_right(a_col_up, vdd_col_up, layers = ["m3"], name = "a_left_vdd")
    left_to_right(vdd_col_up, bound(pmos_row), name = "vdd_left_rows")
    left_to_right(bound(pmos_row), vss_col_up, name = "rows_left_vss")
    left_to_right(vdd_col_up, y_top, layers = ["m3"], name = "vdd_left_y")
    left_to_right(y_top, vss_col_up, layers = ["m3"], name = "y_left_vss")

    return interface(
        exports = [
            expose(net("yl"), run(a_col_up)),
            expose(net("yr"), run(y_top)),
            expose(net("vdd"), run(vdd_col_up)),
            expose(net("vss"), run(vss_col_up)),
        ],
        landmarks = {
            "rails_mid": midline(vdd_rail, vss_rail),
            "vdd_rail": midline(vdd_rail),
            "vss_rail": midline(vss_rail),
            "y_col": midline(y_top),
        },
        guarantees = [
            abut("left", "right"),
            line_at(landmark("y_col"), x = 0),
        ],
    )

def layout():
    """Wire `receiver.yl` only to `XL.y:left` while exporting `XL.y:right` as `yl`.

    Returns:
      The authored physical interface leaving `MP.g` and `MN.g` uncovered on `yl`.
    """
    stages = cells("stages", [part("XL"), subcell(receiver)])
    placed = place_rows([stages])
    xl = placed.cell(part("XL"))
    xr = placed.cell(subcell(receiver))

    v_vdd_l = land("v_vdd_l", route_point("t_vdd_l", source = xl.port("vdd").site()), top = "m4")
    v_vdd_r = land("v_vdd_r", route_point("t_vdd_r", source = xr.site(net("vdd"))), top = "m4")
    s_vdd = segment("s_vdd", v_vdd_l, v_vdd_r, layer = "m4", direction = "right")

    v_yl_l = land("v_yl_l", route_point("t_yl_l", source = xl.port("y").site("left")), top = "m4")
    v_yl_r = land("v_yl_r", route_point("t_yl_r", source = xr.site(net("yl"))), top = "m4")
    s_yl = segment("s_yl", v_yl_l, v_yl_r, layer = "m4", direction = "right")

    v_vss_l = land("v_vss_l", route_point("t_vss_l", source = xl.port("vss").site()), top = "m4")
    v_vss_r = land("v_vss_r", route_point("t_vss_r", source = xr.site(net("vss"))), top = "m4")
    s_vss = segment("s_vss", v_vss_l, v_vss_r, layer = "m4", direction = "right")

    top_to_bottom(s_vdd, s_yl, s_vss, name = "m4_stack")

    return interface(
        exports = [
            expose(port("al"), xl.port("a").site()),
            expose(port("yl"), xl.port("y").site("right")),
            expose(port("yr"), xr.site(net("yr"))),
            expose(port("vdd"), xl.port("vdd").site()),
            expose(port("vss"), xl.port("vss").site()),
        ],
    )
