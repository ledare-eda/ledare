# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The procedural layout of a block that places the block drawn from its diagram twice, continuing its tap rails.

Two of the child side by side, each with its tap rail of s exported to both
of its edges, a rail pin. Each end of each rail is a terminal of its own, a
continuation starting at each: on m1, at the rails' width, from X1's left
end to the cell's left edge, from X1's right end to X2's left end, and from
X2's right end to the cell's right edge. Each outer piece is a pin of s of
its own, as a diagram's wire pins each piece that continues a cell's rail,
the rail being its child's metal, which no pin of the block's covers. The
children's pins of d and of g land on m4 and join there, each net's pin.
"""

def _ends(contact):
    """The two ends of the rail pin `contact`, each a terminal of its own."""
    return (
        route_point(contact + ".left", source = contact, continues = True),
        route_point(contact + ".right", source = contact, continues = True),
    )

def _joined(stages, signal):
    """The pins of `signal` of the children in the row `stages`, landed on m4 and joined left to right.

    Gives the first piece of the join, the net's pin.
    """
    lands = [land("%s_land%d" % (signal, i), contact, top = "m4") for i, contact in enumerate(contacts(stages, net(signal)))]
    pieces = [
        segment("%s_link%d" % (signal, i), lands[i], lands[i + 1], layer = "m4", direction = "right")
        for i in range(len(lands) - 1)
    ]
    return pieces[0]

def layout():
    """The row of cells, its rails continued and pinned, and its ports' joins.

    Returns:
      The authored physical interface.
    """
    stages = cells("stages", "X1 X2")
    place_rows([stages])

    x1_left, x1_right = _ends("stages.X1.s")
    x2_left, x2_right = _ends("stages.X2.s")
    outer_left = segment(
        "s_left",
        x1_left,
        boundary("s_left_edge", layer = "m1", side = "left"),
        layer = "m1",
        direction = "left",
    )
    segment("s_between", x1_right, x2_left, layer = "m1", direction = "right")
    outer_right = segment(
        "s_right",
        x2_right,
        boundary("s_right_edge", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
    )
    return interface(
        exports = [
            expose(port("s"), sites = {"left": outer_left, "right": outer_right}),
            expose(port("d"), _joined(stages, "d")),
            expose(port("g"), _joined(stages, "g")),
        ],
        requires_from_parent = [
            connect(port("s"), any_of = ["left", "right"]),
        ],
    )
