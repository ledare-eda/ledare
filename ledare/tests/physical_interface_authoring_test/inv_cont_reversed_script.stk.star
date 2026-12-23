# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked leaf inverter exercising reversed tap-rail extensions and a via-aliased continuation tail."""

PIN_WIDTH = {"gf180mcuD": 300, "sky130A": 340}[pdk()]

def layout():
    """Draw the leaf inverter with reversed vdd extensions and a via-aliased vss tail.

    Returns:
      The authored physical interface offering continuable rails and columns.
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

    # Both vdd extensions authored inward (boundary -> requesting terminal).
    segment(
        "vdd_to_l",
        boundary("vdd_bl", layer = "m1", side = "left"),
        route_point("vdd_el", source = "vdd.rail", continues = True),
        layer = "m1",
        direction = "right",
    )
    segment(
        "vdd_to_r",
        boundary("vdd_br", layer = "m1", side = "right"),
        route_point("vdd_er", source = "vdd.rail", continues = True),
        layer = "m1",
        direction = "left",
    )

    # Split vss left extension at junction `vss_j`, place via `vss_lift` at `vss_j`,
    # and start the remaining m1 segment `vss_tail` at `vss_lift`.
    vss_j = junction("vss_j", layer = "m1")
    vss_lift = via("vss_lift", bottom = "m1", top = "m2", at = vss_j)
    segment(
        "vss_head_l",
        route_point("vss_el", source = "vss.rail", continues = True),
        vss_j,
        layer = "m1",
        direction = "left",
    )
    vss_tail = segment(
        "vss_tail",
        vss_lift,
        boundary("vss_bl", layer = "m1", side = "left"),
        layer = "m1",
        direction = "left",
    )
    segment(
        "vss_m2_bot",
        vss_lift,
        boundary("vss_m2_b", layer = "m2", side = "bottom"),
        layer = "m2",
        direction = "down",
    )
    segment(
        "vss_to_r",
        route_point("vss_er", source = "vss.rail", continues = True),
        boundary("vss_br", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
    )

    # Input gate strap tapped out to full-height m3 column on the left.
    [gp] = gate(pmos_row, net("a"))
    [gn] = gate(nmos_row, net("a"))
    a_mid = via("a_mid", bottom = "m1", top = "m2")
    segment("a_up", a_mid, gp, layer = "m1", direction = "up")
    segment("a_dn", a_mid, gn, layer = "m1", direction = "down")
    a_via = via("a_via", bottom = "m2", top = "m3")
    a_l = segment("a_l", a_via, a_mid, layer = "m2", direction = "right")
    a_col_up = segment("a_col_up", a_via, boundary("a_top", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)
    segment("a_col_dn", a_via, boundary("a_bot", layer = "m3", side = "bottom"), layer = "m3", direction = "down", min_width = PIN_WIDTH)

    # Output drains joined on a one-ended m3 column reaching top.
    [yp_c] = contacts(pmos_row, net("y"))
    [yn_c] = contacts(nmos_row, net("y"))
    yp_a = access("yp_a", yp_c, layer = "m2", side = "up")
    yn_a = access("yn_a", yn_c, layer = "m2", side = "down")
    yp_via = via("yp_via", bottom = "m2", top = "m3")
    yn_via = via("yn_via", bottom = "m2", top = "m3")
    segment("yp_h", yp_via, yp_a.landing, layer = "m2", direction = "right")
    segment("yn_h", yn_via, yn_a.landing, layer = "m2", direction = "right")
    segment("y_mid", yn_via, yp_via, layer = "m3", direction = "up", min_width = PIN_WIDTH)
    y_top = segment("y_top", yp_via, boundary("y_top_b", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)

    top_to_bottom(bound(vdd_rail), yp_via, bound(pmos_row), a_l, bound(nmos_row), yn_via, bound(vss_rail), name = "inv_stack")
    left_to_right(a_col_up, bound(pmos_row), name = "a_left_rows")
    left_to_right(a_col_up, y_top, layers = ["m3"], name = "a_left_y")

    return interface(
        exports = [
            expose(port("a"), run(a_col_up)),
            expose(port("y"), run(y_top)),
            expose(port("vdd"), vdd_rail),
            expose(port("vss"), vss_rail),
        ],
        landmarks = {
            "rails_mid": midline(vdd_rail, vss_rail),
            "vdd_rail": midline(vdd_rail),
            "vss_rail": midline(vss_rail),
        },
        guarantees = [
            abut("left", "right"),
            continuable(port("vdd")),
            continuable(port("vss"), along = vss_tail),
            continuable(port("a")),
            continuable(port("y"), to = "top"),
        ],
    )
