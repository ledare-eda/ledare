# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_plate_legs.stk.star's capacitor placed twice, side by side, and a
parent's wire of vss, both bottom plates' net, on their metal, from each
one's pin of vss, at the block's edge, down to a bridge between them below
the blocks, which makes the two plates one to the decks, within MIMTM.11's
area for two small ones."""

def layout():
    """Place the two capacitors and join their pins of vss on m4.

    Returns:
      The authored physical interface.
    """
    child = cells("child", "X1 X2")
    place_rows([child])
    left, right = contacts(child, net("vss"))
    j1 = junction("left", layer = "m4")
    j2 = junction("right", layer = "m4")
    segment("stub1", left, j1, layer = "m4", direction = "down")
    segment("stub2", right, j2, layer = "m4", direction = "down")
    both = segment("both", j1, j2, layer = "m4", direction = "right")
    return interface(
        exports = [
            expose(port("b1"), contacts(child, net("b1"))[0]),
            expose(port("b2"), contacts(child, net("b2"))[0]),
            expose(port("vss"), both),
        ],
    )
