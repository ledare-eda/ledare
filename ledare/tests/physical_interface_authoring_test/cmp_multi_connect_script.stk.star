# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural parent with two `connect` declarations on `vdd`: one satisfied `all_of`
and one insufficient `any_of`, verifying exact per-requirement diagnostic locations."""

def layout():
    """Draw the layout and return an interface with two `connect` calls on `vdd`.

    Returns:
      The authored physical interface whose second `connect` leaves branches unfed.
    """
    left_buf = cell("left_buf", part("XL"))
    right_buf = cell("right_buf", part("XR"))
    placed = place_rows(
        [
            frame("f_left", [left_buf]),
            frame("f_right", [right_buf]),
        ],
        align = (landmark_of(part("XL"), "rails_mid"), landmark_of(part("XR"), "rails_mid")),
    )
    xl = placed.cell(part("XL"))
    xr = placed.cell(part("XR"))

    [vdd_l_c] = contacts(left_buf, net("vdd"), only_sites = ["left"])
    [vdd_r_c] = contacts(right_buf, net("vdd"), without_sites = ["left"])
    a_vdd_l = access("a_vdd_l", vdd_l_c, layer = "m4", side = "up")
    a_vdd_r = access("a_vdd_r", vdd_r_c, layer = "m4", side = "up")
    segment("s_vdd_l", boundary("b_vdd_l", layer = "m4", side = "left"), a_vdd_l.landing, layer = "m4", direction = "right")
    vdd_mid = segment("s_vdd_m", a_vdd_l.landing, a_vdd_r.landing, layer = "m4", direction = "right")
    segment("s_vdd_r", a_vdd_r.landing, boundary("b_vdd_r", layer = "m4", side = "right"), layer = "m4", direction = "right")

    [vss_l_c] = contacts(left_buf, net("vss"), only = [site(pin("XL.vss"), key = "left")])
    [vss_r_c] = contacts(right_buf, net("vss"), only = [site(pin("XR.vss"), key = "right")])
    a_vss_l = access("a_vss_l", vss_l_c, layer = "m4", side = "down")
    a_vss_r = access("a_vss_r", vss_r_c, layer = "m4", side = "down")
    segment("s_vss_l", boundary("b_vss_l", layer = "m4", side = "left"), a_vss_l.landing, layer = "m4", direction = "right")
    vss_mid = segment("s_vss_m", a_vss_l.landing, a_vss_r.landing, layer = "m4", direction = "right")
    segment("s_vss_r", a_vss_r.landing, boundary("b_vss_r", layer = "m4", side = "right"), layer = "m4", direction = "right")

    above(vdd_mid, bound(left_buf), vss_mid, name = "vdd_vss_band")

    return interface(
        ports = [
            expose(port("al"), xl.port("a").site()),
            expose(port("ar"), xr.port("a").site()),
            expose(port("yl"), xl.port("y").site()),
            expose(port("yr"), xr.port("y").site()),
            expose(
                port("vdd"),
                sites = {
                    "Lleft": xl.port("vdd").site("left"),
                    "Lright": xl.port("vdd").site("right"),
                    "Rleft": xr.port("vdd").site("left"),
                    "Rright": xr.port("vdd").site("right"),
                },
                optional_sites = ["Rright"],
            ),
            expose(port("vss"), run(vss_mid)),
        ],
        requires_from_parent = [
            connect(port("vdd"), all_of = ["Lleft"]),
            connect(port("vdd"), any_of = ["Lright", "Rleft"]),
        ],
    )
