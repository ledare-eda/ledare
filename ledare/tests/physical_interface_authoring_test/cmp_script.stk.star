# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked two-frame comparator-style procedural layout using landmark alignment,
site filters, placed instance selectors, and unions."""

def layout():
    """Draw the two-frame aligned parent and return its checked physical interface.

    Returns:
      The authored physical interface for the aligned parent layout.
    """
    left_buf = cells("left_buf", "XL")
    right_buf = cells("right_buf", "XR")
    placed = place_rows(
        [
            frame("f_left", [left_buf]),
            frame("f_right", [right_buf]),
        ],
        align = (landmark_of("XL", "rails_mid"), landmark_of("XR", "rails_mid")),
    )
    xl = placed.instance("XL")
    xr = placed.instance("XR")

    # Feed both required `vdd` sites on each child via `only_sites` and
    # `without_sites` (skipping optional `bus` by default).
    [vdd_ll_c] = contacts("left_buf", "vdd", only_sites = ["left"])
    [vdd_lr_c] = contacts("left_buf", "vdd", without_sites = ["left"])
    [vdd_rl_c] = contacts("right_buf", "vdd", only_sites = ["left"])
    [vdd_rr_c] = contacts("right_buf", "vdd", without_sites = ["left"])
    a_vdd_ll = access("a_vdd_ll", vdd_ll_c, layer = "m4", side = "up")
    a_vdd_lr = access("a_vdd_lr", vdd_lr_c, layer = "m4", side = "up")
    a_vdd_rl = access("a_vdd_rl", vdd_rl_c, layer = "m4", side = "up")
    a_vdd_rr = access("a_vdd_rr", vdd_rr_c, layer = "m4", side = "up")
    vdd_left = segment("s_vdd_l", boundary("b_vdd_l", layer = "m4", side = "left"), a_vdd_ll.landing, layer = "m4", direction = "right")
    vdd_l_span = segment("s_vdd_ls", a_vdd_ll.landing, a_vdd_lr.landing, layer = "m4", direction = "right")
    vdd_mid = segment("s_vdd_m", a_vdd_lr.landing, a_vdd_rl.landing, layer = "m4", direction = "right")
    vdd_r_span = segment("s_vdd_rs", a_vdd_rl.landing, a_vdd_rr.landing, layer = "m4", direction = "right")
    vdd_right = segment("s_vdd_r", a_vdd_rr.landing, boundary("b_vdd_r", layer = "m4", side = "right"), layer = "m4", direction = "right")

    # Select vss sites explicitly via `site(...)` in `only`.
    [vss_l_c] = contacts("left_buf", "vss", only = [site("XL.vss", "left")])
    [vss_r_c] = contacts("right_buf", "vss", only = [site("XR.vss", "right")])
    a_vss_l = access("a_vss_l", vss_l_c, layer = "m4", side = "down")
    a_vss_r = access("a_vss_r", vss_r_c, layer = "m4", side = "down")
    segment("s_vss_l", boundary("b_vss_l", layer = "m4", side = "left"), a_vss_l.landing, layer = "m4", direction = "right")
    vss_mid = segment("s_vss_m", a_vss_l.landing, a_vss_r.landing, layer = "m4", direction = "right")
    segment("s_vss_r", a_vss_r.landing, boundary("b_vss_r", layer = "m4", side = "right"), layer = "m4", direction = "right")

    above(vdd_mid, bound("left_buf"), vss_mid, name = "vdd_vss_band")

    return interface(
        ports = [
            port("al", xl.port("a").site()),
            port("ar", xr.port("a").site()),
            port("yl", xl.port("y").site()),
            port("yr", xr.port("y").site()),
            port("vdd", union(vdd_left, vdd_l_span, vdd_mid, vdd_r_span, vdd_right)),
            port("vss", run(vss_mid)),
        ],
        landmarks = {
            "left_mid": landmark_of("XL", "rails_mid"),
            "right_mid": landmark_of("XR", "rails_mid"),
        },
    )
