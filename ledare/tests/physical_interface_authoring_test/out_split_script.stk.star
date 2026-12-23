# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked procedural cascade deriving `yl.can_leave_open = False`."""

def layout():
    """Draw the cascade wiring `XR.a` only to `XL.y:left` and return its checked interface.

    Returns:
      The authored physical interface with `yl` deriving `can_leave_open = False`.
    """
    stages = cells("stages", "XL XR")
    placed = place_rows([stages])
    xl = placed.cell(part("XL"))
    xr = placed.cell(part("XR"))

    v_vdd_l = land("v_vdd_l", route_point("t_vdd_l", source = xl.port("vdd").site()), top = "m4")
    v_vdd_r = land("v_vdd_r", route_point("t_vdd_r", source = xr.port("vdd").site()), top = "m4")
    s_vdd = segment("s_vdd", v_vdd_l, v_vdd_r, layer = "m4", direction = "right")

    # Wire `XR.a` ONLY to `XL.y:left`; `XL.y:right` stays on its own external component.
    v_yl_l = land("v_yl_l", route_point("t_yl_l", source = xl.port("y").site("left")), top = "m4")
    v_yl_r = land("v_yl_r", route_point("t_yl_r", source = xr.port("a").site()), top = "m4")
    s_yl = segment("s_yl", v_yl_l, v_yl_r, layer = "m4", direction = "right")

    v_vss_l = land("v_vss_l", route_point("t_vss_l", source = xl.port("vss").site()), top = "m4")
    v_vss_r = land("v_vss_r", route_point("t_vss_r", source = xr.port("vss").site()), top = "m4")
    s_vss = segment("s_vss", v_vss_l, v_vss_r, layer = "m4", direction = "right")

    top_to_bottom(s_vdd, s_yl, s_vss, name = "m4_stack")

    return interface(
        exports = [
            expose(port("al"), xl.port("a").site()),
            expose(port("yl"), sites = {"left": xl.port("y").site("left"), "right": xl.port("y").site("right")}),
            expose(port("yr"), sites = {"left": xr.port("y").site("left"), "right": xr.port("y").site("right")}),
            expose(port("vdd"), xl.port("vdd").site()),
            expose(port("vss"), xl.port("vss").site()),
        ],
        requires_from_parent = [
            connect(port("yl"), all_of = ["left", "right"]),
            connect(port("yr"), all_of = ["left", "right"]),
        ],
    )
