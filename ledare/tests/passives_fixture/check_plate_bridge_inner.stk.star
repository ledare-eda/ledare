# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_plate_inner.stk.star's block placed twice, side by side, and a
parent's wire of vss, both bottom plates' net, on their metal, from each
one's pin of vss, inside the block, down to a bridge between them through
both blocks, which would make the two plates one to the decks: on m4 on
gf180mcuD and on m3 on sky130A, the bottom plates' metal."""

BOTTOM = {"gf180mcuD": "m4", "sky130A": "m3"}[pdk()]

def layout():
    """Place the two blocks and join their pins of vss on the plates' metal within them.

    Returns:
      The authored physical interface.
    """
    child = cells("child", "X1 X2")
    place_rows([child])
    left, right = contacts(child, net("vss"))
    j1 = junction("left", layer = BOTTOM)
    j2 = junction("right", layer = BOTTOM)
    segment("stub1", left, j1, layer = BOTTOM, direction = "down")
    segment("stub2", right, j2, layer = BOTTOM, direction = "down")
    both = segment("both", j1, j2, layer = BOTTOM, direction = "right")
    return interface(
        exports = [
            expose(port(name), contacts(child, net(name))[0])
            for name in ["b1", "b2", "p1", "p2", "n1", "n2"]
        ] + [expose(port("vss"), both)],
    )
