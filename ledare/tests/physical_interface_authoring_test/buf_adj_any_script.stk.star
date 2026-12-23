# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked buffer placing two abutted inverters with `any_of` on adjacent M1 `vdd` sites."""

def layout():
    """Place `X1 X2` abutted and expose adjacent M1 `vdd` sites under `any_of`.

    Returns:
      The authored physical interface with `connect("vdd", any_of = ["left", "right"])`.
    """
    stages = cells("stages", "X1 X2")
    placed = place_rows([stages])
    x1 = placed.cell(part("X1"))
    x2 = placed.cell(part("X2"))

    v_mid_l = land("v_mid_l", route_point("t_mid_l", source = x1.port("y").site()), top = "m4")
    v_mid_r = land("v_mid_r", route_point("t_mid_r", source = x2.port("a").site()), top = "m4")
    s_mid = segment("s_mid", v_mid_l, v_mid_r, layer = "m4", direction = "right")

    v_vss_l = land("v_vss_l", route_point("t_vss_l", source = x1.port("vss").site()), top = "m4")
    v_vss_r = land("v_vss_r", route_point("t_vss_r", source = x2.port("vss").site()), top = "m4")
    s_vss = segment("s_vss", v_vss_l, v_vss_r, layer = "m4", direction = "right")

    top_to_bottom(s_mid, s_vss, name = "m4_stack")

    return interface(
        exports = [
            expose(port("a"), x1.port("a").site()),
            expose(port("y"), x2.port("y").site()),
            expose(port("vdd"), sites = {"left": x1.port("vdd").site(), "right": x2.port("vdd").site()}),
            expose(port("vss"), x1.port("vss").site()),
        ],
        requires_from_parent = [
            connect(port("vdd"), any_of = ["left", "right"]),
        ],
    )
