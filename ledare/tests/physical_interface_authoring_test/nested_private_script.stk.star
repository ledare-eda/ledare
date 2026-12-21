# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two-level nested private subcell procedural fixture exercising multi-level whole
forwards, explicit private multi-site ports with optional sites, private landmarks,
`placed.instance(subcell_fn)`, local wiring tapping a forwarded pin, and exact-site
forwarding without silent edge filtering."""

def inner():
    """Draw the depth-2 private subcell wrapping XB1 with mixed forwarding and rewritten y_l.

    Returns:
      The authored private physical interface for the depth-2 subcell.
    """
    r_xb1 = cells("r_xb1", "XB1")
    placed = place_rows([r_xb1])
    xb1 = placed.instance("XB1")

    # Local wire tapping forwarded XB1.vdd site "right" without breaking the forward chain.
    [vdd_tap_c] = contacts(r_xb1, "vdd", only_sites = ["right"])
    a_vdd_tap = access("a_vdd_tap", vdd_tap_c, layer = "m4", side = "up")
    vdd_tap = segment(
        "s_vdd_tap",
        a_vdd_tap.landing,
        boundary("b_vdd_tap", layer = "m4", side = "right"),
        layer = "m4",
        direction = "right",
    )

    # Rewritten group member XB1.y -> y_l exported as explicit local wire.
    [yl_c] = contacts(r_xb1, "y_l")
    a_yl = access("a_yl", yl_c, layer = "m4", side = "down")
    s_yl = segment(
        "s_yl",
        a_yl.landing,
        boundary("b_yl", layer = "m4", side = "right"),
        layer = "m4",
        direction = "right",
    )
    above(vdd_tap, bound("r_xb1"), s_yl, name = "inner_m4")

    return interface(
        ports = [
            forward_group("XB1", "io", without = ["y"]),
            port("y_l", run(s_yl)),
            forward("XB1.vdd"),
            port(
                "vss",
                sites = {
                    "left": xb1.port("vss").site("left"),
                    "right": xb1.port("vss").site("right"),
                },
                optional_sites = ["right"],
            ),
        ],
        landmarks = {"inner_mid": landmark_of("XB1", "rails_mid")},
    )

def mid():
    """Draw the depth-1 private subcell wrapping inner() and propagating forwards and landmarks.

    Returns:
      The authored private physical interface for the depth-1 subcell.
    """
    r_in = cells("r_in", inner)
    placed = place_rows([r_in])
    in_inst = placed.instance(inner)

    # Bulk contacts on private row skip optional_site "right", leaving only "left".
    [vss_default] = contacts(r_in, "vss")
    a_vss_tap = access("a_vss_tap", vss_default, layer = "m4", side = "down")
    s_vss_tap = segment(
        "s_vss_tap",
        a_vss_tap.landing,
        boundary("b_vss_tap", layer = "m4", side = "right"),
        layer = "m4",
        direction = "right",
    )
    above(bound("r_in"), s_vss_tap, name = "mid_m4")

    return interface(
        ports = [
            forward_group("XB1", "io", without = ["y"]),
            port("y_l", in_inst.port("y_l").site()),
            forward("XB1.vdd"),
            port(
                "vss",
                sites = {
                    "extra": in_inst.port("vss").site("right"),
                    "main": contact_set(r_in, "vss", only_sites = ["left"]),
                },
                optional_sites = ["extra"],
            ),
        ],
        landmarks = {"mid_rails": landmark_of(inner, "inner_mid")},
    )

def layout():
    """Draw the enclosing block placing mid() alongside XB2 and return its checked interface.

    Returns:
      The authored physical interface for the enclosing block layout.
    """
    r_mid = cells("r_mid", mid)
    r_xb2 = cells("r_xb2", "XB2")
    placed = place_rows(
        [
            frame("f_left", [r_mid]),
            frame("f_right", [r_xb2]),
        ],
        align = (landmark_of(mid, "mid_rails"), landmark_of("XB2", "rails_mid")),
    )
    mid_inst = placed.instance(mid)
    xb2 = placed.instance("XB2")

    # Connect vdd between r_mid ("left") and both required vdd sites of r_xb2 on m4 above rows.
    [vdd_l_c] = contacts(r_mid, "vdd", only_sites = ["left"])
    [vdd_rl_c] = contacts(r_xb2, "vdd", only_sites = ["left"])
    [vdd_rr_c] = contacts(r_xb2, "vdd", without_sites = ["left"])
    a_vdd_l = access("a_vdd_l", vdd_l_c, layer = "m4", side = "up")
    a_vdd_rl = access("a_vdd_rl", vdd_rl_c, layer = "m4", side = "up")
    a_vdd_rr = access("a_vdd_rr", vdd_rr_c, layer = "m4", side = "up")
    vdd_link = segment("s_vdd_m", a_vdd_l.landing, a_vdd_rl.landing, layer = "m4", direction = "right")
    segment("s_vdd_r", a_vdd_rl.landing, a_vdd_rr.landing, layer = "m4", direction = "right")

    # Connect vss between r_mid ("extra") and r_xb2 ("right") on m4 below rows.
    [vss_l_c] = contacts(r_mid, "vss", only_sites = ["extra"])
    [vss_r_c] = contacts(r_xb2, "vss", only = [site("XB2.vss", "right")])
    a_vss_l = access("a_vss_l", vss_l_c, layer = "m4", side = "down")
    a_vss_r = access("a_vss_r", vss_r_c, layer = "m4", side = "down")
    vss_link = segment("s_vss_m", a_vss_l.landing, a_vss_r.landing, layer = "m4", direction = "right")

    above(vdd_link, bound("r_mid"), vss_link, name = "outer_m4")

    return interface(
        ports = [
            forward_group("XB1", "io", without = ["y"]),
            port("y_l", mid_inst.port("y_l").site()),
            forward_group("XB2", "io"),
            forward("XB1.vdd"),
            port(
                "vss",
                sites = {
                    "b1": contact_set(r_mid, "vss", only_sites = ["main"]),
                    "b2": xb2.port("vss").site("left"),
                },
            ),
        ],
        landmarks = {
            "propagated_mid": landmark_of(r_mid, "mid_rails"),
            "right_mid": landmark_of("XB2", "rails_mid"),
        },
        requires_from_parent = [
            connect("vss", all_sites = True),
        ],
    )
