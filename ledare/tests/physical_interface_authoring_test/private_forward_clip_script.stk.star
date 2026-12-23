# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unchanged private forward of `buf_adj_any_script` fed on M1 at `left`."""

def inner():
    """Place `X1` (`buf_adj_any_script`) and forward all ports unchanged.

    Returns:
      The private physical interface forwarding `X1`'s `vdd` sites unchanged.
    """
    stage = cell("stage", part("X1"))
    place_rows([stage])
    return interface(
        exports = [
            forward(port("X1.a")),
            forward(port("X1.y")),
            forward(port("X1.vdd")),
            forward(port("X1.vss")),
        ],
    )

def layout():
    """Feed `inner`'s forwarded `left` `vdd` site on M1 and export it cleanly.

    Returns:
      The authored physical interface exporting the M1 `vdd` feed.
    """
    stage = cell("stage", subcell(inner))
    placed = place_rows([stage])
    inst = placed.cell(subcell(inner))
    t_left = route_point("t_left", source = inst.site(net("vdd"), key = "left"))
    feed = segment(
        "feed",
        t_left,
        boundary("vdd_top", layer = "m1", side = "top"),
        layer = "m1",
        direction = "up",
        min_width = 300,
    )
    statement(line_at(midline(feed), x = -1200))
    return interface(
        exports = [
            expose(port("a"), inst.site(net("a"))),
            expose(port("y"), inst.site(net("y"))),
            expose(port("vdd"), run(feed)),
            expose(port("vss"), inst.site(net("vss"))),
        ],
    )
