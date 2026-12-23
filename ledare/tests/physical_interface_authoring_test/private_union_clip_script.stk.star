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
    t_left = route_point("t_left", source = x1.port("vdd").pin("left"))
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
        exports = [
            expose(net("a"), x1.port("a").pin()),
            expose(net("y"), x1.port("y").pin()),
            expose(net("vdd"), union(x1.port("vdd").pin("left"), run(b))),
            expose(net("vss"), x1.port("vss").pin()),
        ],
    )

def layout():
    """Forward `inner`'s composite M1 `vdd` union pin cleanly.

    Returns:
      The authored physical interface forwarding `inner`'s ports.
    """
    stage = cell("stage", subcell(inner))
    placed = place_rows([stage])
    inst = placed.cell(subcell(inner))
    return interface(
        exports = [
            expose(port("a"), inst.pin(net("a"))),
            expose(port("y"), inst.pin(net("y"))),
            expose(port("vdd"), inst.pin(net("vdd"))),
            expose(port("vss"), inst.pin(net("vss"))),
        ],
    )
