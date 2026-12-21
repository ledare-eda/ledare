# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unchanged private forward of `buf_adj_any_script` fed on M1 at `left`."""

def inner():
    """Place `X1` (`buf_adj_any_script`) and forward all ports unchanged.

    Returns:
      The private physical interface forwarding `X1`'s `vdd` sites unchanged.
    """
    stage = cells("stage", "X1")
    place_rows([stage])
    return interface(
        ports = [
            forward("X1.a"),
            forward("X1.y"),
            forward("X1.vdd"),
            forward("X1.vss"),
        ],
    )

def layout():
    """Feed `inner`'s forwarded `left` `vdd` site on M1 and export it cleanly.

    Returns:
      The authored physical interface exporting the M1 `vdd` feed.
    """
    stage = cells("stage", inner)
    placed = place_rows([stage])
    inst = placed.instance(inner)
    t_left = terminal("t_left", source = inst.port("vdd").site("left"))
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
        ports = [
            port("a", inst.port("a").site()),
            port("y", inst.port("y").site()),
            port("vdd", run(feed)),
            port("vss", inst.port("vss").site()),
        ],
    )
