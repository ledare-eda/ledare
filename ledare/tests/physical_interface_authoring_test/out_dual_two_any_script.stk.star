# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked parallel dual-output stage declaring two passing `any_of` choices on `y`."""

def layout():
    """Draw the parallel dual-output stage with `any_of(["left", "bus"])` and `any_of(["left", "right"])`.

    Returns:
      The authored physical interface exposing `bus`, `left`, and `right` on `y`.
    """
    stages = cells("stages", "X1 X2")
    placed = place_rows([stages])
    x1 = placed.cell(part("X1"))
    x2 = placed.cell(part("X2"))

    v_vdd_l = land("v_vdd_l", route_point("t_vdd_l", source = x1.port("vdd").site()), top = "m4")
    v_vdd_r = land("v_vdd_r", route_point("t_vdd_r", source = x2.port("vdd").site()), top = "m4")
    s_vdd = segment("s_vdd", v_vdd_l, v_vdd_r, layer = "m4", direction = "right")

    v_a_l = land("v_a_l", route_point("t_a_l", source = x1.port("a").site()), top = "m4")
    v_a_r = land("v_a_r", route_point("t_a_r", source = x2.port("a").site()), top = "m4")
    s_a = segment("s_a", v_a_l, v_a_r, layer = "m4", direction = "right")

    v_y_l = land("v_y_l", route_point("t_y_l", source = x1.port("y").site()), top = "m4")
    v_y_r = land("v_y_r", route_point("t_y_r", source = x2.port("y").site()), top = "m4")
    s_y = segment("s_y", v_y_l, v_y_r, layer = "m4", direction = "right")

    v_vss_l = land("v_vss_l", route_point("t_vss_l", source = x1.port("vss").site()), top = "m4")
    v_vss_r = land("v_vss_r", route_point("t_vss_r", source = x2.port("vss").site()), top = "m4")
    s_vss = segment("s_vss", v_vss_l, v_vss_r, layer = "m4", direction = "right")

    top_to_bottom(s_vdd, s_a, s_y, s_vss, name = "m4_stack")

    return interface(
        exports = [
            expose(port("a"), x1.port("a").site()),
            expose(
                port("y"),
                sites = {
                    "bus": run(s_y),
                    "left": x1.port("y").site(),
                    "right": x2.port("y").site(),
                },
            ),
            expose(port("vdd"), x1.port("vdd").site()),
            expose(port("vss"), x1.port("vss").site()),
        ],
        landmarks = {
            "rails_mid": landmark_of(part("X1"), "rails_mid"),
        },
        requires_from_parent = [
            connect(port("y"), any_of = ["left", "bus"]),
            connect(port("y"), any_of = ["left", "right"]),
        ],
    )
