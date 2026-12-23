# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Private union of `X1.vdd:left` and a joined M1 wire `b` forwarded cleanly by an outer cell."""

def inner():
    """Place `X1`, join M1 wire `b` to `X1.vdd:left`, and export `union(left, run(b))`.

    Returns:
      The private physical interface exporting `union(left, run(b))` on M1.
    """
    stage = cell("stage", part("X1"))
    placed = place_rows([stage])
    x1 = placed.cell(part("X1"))
    t_left = terminal("t_left", source = x1.port("vdd").site("left"))
    b = segment(
        "b",
        t_left,
        boundary("vdd_top", layer = "m1", side = "top"),
        layer = "m1",
        direction = "up",
        min_width = 300,
    )
    statement(line_at(midline(b), x = -1200))
    return interface(
        ports = [
            expose(port("a"), x1.port("a").site()),
            expose(port("y"), x1.port("y").site()),
            expose(port("vdd"), union(x1.port("vdd").site("left"), run(b))),
            expose(port("vss"), x1.port("vss").site()),
        ],
    )

def layout():
    """Forward `inner`'s composite M1 `vdd` union site cleanly.

    Returns:
      The authored physical interface forwarding `inner`'s ports.
    """
    stage = cell("stage", subcell(inner))
    placed = place_rows([stage])
    inst = placed.cell(subcell(inner))
    return interface(
        ports = [
            expose(port("a"), inst.port("a").site()),
            expose(port("y"), inst.port("y").site()),
            expose(port("vdd"), inst.port("vdd").site()),
            expose(port("vss"), inst.port("vss").site()),
        ],
    )
