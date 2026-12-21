# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Private union of `X1.vdd:left` and a joined M1 wire `b` forwarded cleanly by an outer cell."""

def inner():
    """Place `X1`, join M1 wire `b` to `X1.vdd:left`, and export `union(left, run(b))`.

    Returns:
      The private physical interface exporting `union(left, run(b))` on M1.
    """
    stage = cells("stage", "X1")
    placed = place_rows([stage])
    x1 = placed.instance("X1")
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
            port("a", x1.port("a").site()),
            port("y", x1.port("y").site()),
            port("vdd", union(x1.port("vdd").site("left"), run(b))),
            port("vss", x1.port("vss").site()),
        ],
    )

def layout():
    """Forward `inner`'s composite M1 `vdd` union site cleanly.

    Returns:
      The authored physical interface forwarding `inner`'s ports.
    """
    stage = cells("stage", inner)
    placed = place_rows([stage])
    inst = placed.instance(inner)
    return interface(
        ports = [
            port("a", inst.port("a").site()),
            port("y", inst.port("y").site()),
            port("vdd", inst.port("vdd").site()),
            port("vss", inst.port("vss").site()),
        ],
    )
