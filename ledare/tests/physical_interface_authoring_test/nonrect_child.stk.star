# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked leaf inverter procedural layout publishing nonrectangular m3 sites.

Publishes:
- `a`: an inverted-U access site on `m3` spanning left leg, top crossbar, and
  right leg, whose empty cavity holds the `y` output vertical stem.
- `y`: an L-shaped access site on `m3` spanning vertical stem and bottom
  horizontal arm, whose empty upper-right corner holds `a`'s right leg.
"""

PIN_WIDTH = {"gf180mcuD": 400, "sky130A": 400}[pdk()]

def layout():
    """Draw the leaf inverter with interlocking nonrectangular m3 sites.

    Returns:
      The authored physical interface with inverted-U `a` and L-shaped `y`.
    """
    vdd_rail = rail("vdd", net("vdd"))
    pmos_row = row("pmos", "MP", sd = "up")
    nmos_row = row("nmos", "MN", sd = "down")
    vss_rail = rail("vss", net("vss"))
    place_rows([vdd_rail, pmos_row, nmos_row, vss_rail])

    # Strap PMOS sources up to vdd rail and NMOS sources down to vss rail.
    for i, c in enumerate(contacts(pmos_row, net("vdd"))):
        segment("vdd_strap_%d" % i, c, route_point("vdd_t_%d" % i, source = "vdd.rail"), layer = "m1", direction = "up")
    for i, c in enumerate(contacts(nmos_row, net("vss"))):
        segment("vss_strap_%d" % i, c, route_point("vss_t_%d" % i, source = "vss.rail"), layer = "m1", direction = "down")

    # Extend rails left and right to the cell edges for abutment.
    vdd_left_via = via("vdd_via", bottom = "m1", top = "m3")
    segment("vdd_ext_l", route_point("vdd_el", source = "vdd.rail"), vdd_left_via, layer = "m1", direction = "left", continues = True)
    segment("vdd_to_l", vdd_left_via, boundary("vdd_bl", layer = "m1", side = "left"), layer = "m1", direction = "left", continues = True)
    segment("vdd_to_r", route_point("vdd_er", source = "vdd.rail"), boundary("vdd_br", layer = "m1", side = "right"), layer = "m1", direction = "right", continues = True)

    vss_right_via = via("vss_via", bottom = "m1", top = "m3")
    segment("vss_ext_r", route_point("vss_er", source = "vss.rail"), vss_right_via, layer = "m1", direction = "right", continues = True)
    segment("vss_to_r", vss_right_via, boundary("vss_br", layer = "m1", side = "right"), layer = "m1", direction = "right", continues = True)
    segment("vss_to_l", route_point("vss_el", source = "vss.rail"), boundary("vss_bl", layer = "m1", side = "left"), layer = "m1", direction = "left", continues = True)

    # Full-height m3 supply columns at far left (vdd) and far right (vss).
    vdd_col_up = segment("vdd_col_up", vdd_left_via, boundary("vdd_top", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)
    segment("vdd_col_dn", vdd_left_via, boundary("vdd_bot", layer = "m3", side = "bottom"), layer = "m3", direction = "down", min_width = PIN_WIDTH)

    vss_col_up = segment("vss_col_up", vss_right_via, boundary("vss_top", layer = "m3", side = "top"), layer = "m3", direction = "up", min_width = PIN_WIDTH)
    segment("vss_col_dn", vss_right_via, boundary("vss_bot", layer = "m3", side = "bottom"), layer = "m3", direction = "down", min_width = PIN_WIDTH)

    # Input gate net `a`: PMOS gate escapes left to a_via_l and NMOS gate escapes
    # right to a_via_r; the m3 inverted-U bridges a_via_l -> a_tl -> a_tr -> a_via_r.
    [gp] = gate(pmos_row, net("a"))
    [gn] = gate(nmos_row, net("a"))
    a_mid_l = via("a_mid_l", bottom = "m1", top = "m2")
    a_mid_r = via("a_mid_r", bottom = "m1", top = "m2")
    segment("a_gp_up", a_mid_l, gp, layer = "m1", direction = "up")
    segment("a_gn_dn", a_mid_r, gn, layer = "m1", direction = "down")
    a_via_l = via("a_via_l", bottom = "m2", top = "m3")
    a_via_r = via("a_via_r", bottom = "m2", top = "m3")
    a_m2_l = segment("a_m2_l", a_via_l, a_mid_l, layer = "m2", direction = "right")
    a_m2_r = segment("a_m2_r", a_mid_r, a_via_r, layer = "m2", direction = "right")
    a_tl = junction("a_tl", layer = "m3")
    a_tr = junction("a_tr", layer = "m3")
    a_leg_l = segment("a_leg_l", a_via_l, a_tl, layer = "m3", direction = "up", min_width = PIN_WIDTH)
    a_bar = segment("a_bar", a_tl, a_tr, layer = "m3", direction = "right", min_width = PIN_WIDTH)
    a_leg_r = segment("a_leg_r", a_tr, a_via_r, layer = "m3", direction = "down", min_width = PIN_WIDTH)

    # Output drain net `y`: PMOS drain rises into a's cavity at yp_via; an L-shaped
    # m3 conductor runs down y_vert to y_corner below nmos and right along y_arm to yn_via.
    [yp_c] = contacts(pmos_row, net("y"))
    [yn_c] = contacts(nmos_row, net("y"))
    yp_a = access("yp_a", yp_c, layer = "m2", side = "up")
    yn_a = access("yn_a", yn_c, layer = "m2", side = "down")
    yp_via = via("yp_via", bottom = "m2", top = "m3")
    yn_via = via("yn_via", bottom = "m2", top = "m3")
    segment("yp_h", yp_via, yp_a.landing, layer = "m2", direction = "right")
    segment("yn_h", yn_a.landing, yn_via, layer = "m2", direction = "right")
    y_corner = junction("y_corner", layer = "m3")
    y_vert = segment("y_vert", y_corner, yp_via, layer = "m3", direction = "up", min_width = PIN_WIDTH)
    y_arm = segment("y_arm", y_corner, yn_via, layer = "m3", direction = "right", min_width = PIN_WIDTH)

    top_to_bottom(bound(vdd_rail), a_bar, yp_via, bound(pmos_row), a_m2_l, a_m2_r, bound(nmos_row), y_arm, bound(vss_rail), name = "inv_stack")
    left_to_right(vdd_col_up, a_leg_l, layers = ["m3"], name = "vdd_left_al")
    left_to_right(a_leg_l, bound(pmos_row), name = "al_left_rows")
    left_to_right(a_leg_l, y_vert, layers = ["m3"], name = "al_left_y")
    left_to_right(y_vert, a_leg_r, layers = ["m3"], name = "y_left_ar")
    left_to_right(bound(pmos_row), a_leg_r, name = "rows_left_ar")
    left_to_right(a_leg_r, yn_via, layers = ["m3"], name = "ar_left_yn")
    left_to_right(yn_via, vss_col_up, layers = ["m3"], name = "yn_left_vss")

    return interface(
        exports = [
            expose(port("a"), union(run(a_leg_l), run(a_bar), run(a_leg_r))),
            expose(port("y"), union(run(y_vert), run(y_arm))),
            expose(port("vdd"), run(vdd_col_up)),
            expose(port("vss"), run(vss_col_up)),
        ],
        landmarks = {
            "rails_mid": midline(vdd_rail, vss_rail),
            "vdd_rail": midline(vdd_rail),
            "vss_rail": midline(vss_rail),
        },
        guarantees = [
            abut("left", "right"),
        ],
    )
