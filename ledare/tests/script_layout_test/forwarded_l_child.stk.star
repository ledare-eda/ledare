# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural layout placing `checked_drawn_l` and forwarding its L-shaped `vss`
site directly without routing to it, while joining rectangular `in` and `out`
ports on m4."""

def layout():
    """Place one checked_drawn_l instance, route rectangular in/out, and copy L-shaped vss.

    Returns:
      The authored physical interface carrying the forwarded L-shaped `vss` site.
    """
    placed = place_rows([cell("child", part("X1"))])
    x1 = placed.cell(part("X1"))

    in_l = land("in_l", route_point("t_in_l", source = x1.port("inp").site()), top = "m4")
    in_r = land("in_r", route_point("t_in_r", source = x1.port("inn").site()), top = "m4")
    s_in = segment("s_in", in_l, in_r, layer = "m4", direction = "right")

    out_l = land("out_l", route_point("t_out_l", source = x1.port("outn").site()), top = "m4")
    out_r = land("out_r", route_point("t_out_r", source = x1.port("outp").site()), top = "m4")
    s_out = segment("s_out", out_l, out_r, layer = "m4", direction = "right")

    top_to_bottom(s_in, s_out, layers = ["m4"], name = "in_above_out")

    return interface(
        exports = [
            expose(port("in"), s_in),
            expose(port("out"), s_out),
            expose(port("vss"), x1.port("vss").site()),
        ],
    )
