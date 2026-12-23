# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The procedural layout of the parent of a precise pair, as over_precise.stk draws it.

X1, `precise`, in a row of cells, its pins passed through as the block's,
crossed by two nets of the block's own, a and n, each a column on m4, over
X1, from the cell's bottom edge to its top, a left of n, each held
within X1's row by its points, as the diagram writes both between the row's
ends, so that the script draws what the diagram draws. Where the lowering
doesn't keep them off X1's gates, n stands over M1's on gf180mcuD. The script
states X1's group by its members' paths as its parameters say. Where it
states the same metal at equal coverage, or nothing and says so
(`unequal`), it crosses the pair with a wide column of g instead, X1's gate
net, from a via on X1's pin of g up to the top edge, and a and n stand right
of the row.
"""

def _column(signal):
    """`signal`'s column on m4 from the cell's bottom edge to its top, its pin its whole run."""
    bottom = boundary(signal + "_bottom", layer = "m4", side = "bottom")
    top = boundary(signal + "_top", layer = "m4", side = "top")
    return segment(signal + "_column", bottom, top, layer = "m4", direction = "up")

def _held_column(xp, signal):
    """`signal`'s column on m4 across X1's row, `xp`, held within it by its points.

    From the cell's bottom edge to its top, its pin its whole run, as the
    diagram writes a column between the row's ends: its edges top first, as
    Stick's expansion writes them.
    """
    top = boundary(signal + "_top", layer = "m4", side = "top")
    bottom = boundary(signal + "_bottom", layer = "m4", side = "bottom")
    column = segment(signal + "_column", bottom, top, layer = "m4", direction = "up")
    within(column, bound(xp), points = True)
    return column

def layout():
    """X1's row of cells, the columns over it or beside it, the pins and the statement.

    Returns:
      The authored physical interface.
    """
    statement = p().statement
    crossed = statement in ["equal", "unequal"]
    xp = cell("xp", part("X1"))
    place_rows([xp])

    if crossed:
        # g's wide column up across the pair from a junction left of the
        # via on X1's pin of g, then a and n right of the row.
        [contact] = contacts(xp, net("g"))
        foot = land("g_foot", contact, top = "m4")
        corner = junction("g_corner", layer = "m4")
        segment("g_wire", corner, foot, layer = "m4", direction = "right")
        g_column = segment(
            "g_column",
            corner,
            boundary("g_top", layer = "m4", side = "top"),
            layer = "m4",
            direction = "up",
            min_width = {"gf180mcuD": 500, "sky130A": 400}[pdk()],
        )
        a_column = _column("a")
        n_column = _column("n")
        left_to_right(g_column, a_column, n_column, layers = ["m4"])
        left_to_right(bound(xp), a_column)
        left_to_right(bound(xp), n_column)
        ports = [
            expose(port("g"), g_column),
            expose(port("a"), run(a_column)),
            expose(port("n"), run(n_column)),
            forward(port("X1.d1")),
            forward(port("X1.d2")),
            forward(port("X1.s")),
        ]
    else:
        a_column = _held_column(xp, "a")
        n_column = _held_column(xp, "n")
        left_to_right(a_column, n_column, layers = ["m4"], own = True)
        ports = [
            expose(port("a"), run(a_column)),
            expose(port("n"), run(n_column)),
            forward(port("X1.d1")),
            forward(port("X1.d2")),
            forward(port("X1.g")),
            forward(port("X1.s")),
        ]

    if statement == "waived":
        allow_unrelated_conductors(
            [part("X1/M1"), part("X1/M2")],
            why = "the parent's column of n crosses the pair",
        )
    elif statement == "none":
        same_metal([part("X1/M1"), part("X1/M2")], coverage = "none")
    elif statement == "equal":
        same_metal([part("X1/M1"), part("X1/M2")], coverage = "equal")
    return interface(exports = ports)
