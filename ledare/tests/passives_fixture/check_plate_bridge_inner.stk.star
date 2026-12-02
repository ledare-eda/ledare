# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_plate_inner.stk.star's block placed twice, side by side, and a
parent's wire of vss, both bottom plates' net, on their metal, from each
one's pin of vss, inside the block, down to a bridge between them through
both blocks, which would make the two plates one to the decks."""

def layout():
    """Place the two blocks and join their pins of vss on m4 within them."""
    place_rows([cells("child", "X1 X2")])
    for port in ["b1", "b2", "p1", "p2", "n1", "n2"]:
        export(port, contacts("child", port)[0])
    left, right = contacts("child", "vss")
    j1 = junction("left", layer = "m4")
    j2 = junction("right", layer = "m4")
    segment("stub1", left, j1, layer = "m4", direction = "down")
    segment("stub2", right, j2, layer = "m4", direction = "down")
    export("vss", segment("both", j1, j2, layer = "m4", direction = "right"))
