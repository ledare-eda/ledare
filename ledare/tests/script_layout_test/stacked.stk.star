# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The procedural layout of a block that places the block drawn from its script twice, one above the other.

X1 stands above X2, flipped top to bottom, the two rows abutting: its gates'
pins and its ground's, which reach its bottom edge flipped, meet X2's, which
reach its top edge, each at its own place across, as each child stands on
the frame's axis. The drains' pins of `q` join on m4: X2's, at the bottom
edge, collected on a track within them, and X1's, at the top edge, each
accessed down within it and dropped to X2's below it. Every pin of the
cells' is passed through as the block's, but those of `q` only where they
reach the top edge, where the schematic places the port: X1's.
"""

def layout():
    """The two rows of cells, meeting, the drains joined, and the pins passed through."""
    upper = cells("upper", "X1", mirrored = ["X1"], turned = ["X1"])
    lower = cells("lower", "X2")
    for net in ["g1", "g2", "vss"]:
        meet(contact_set("upper", net), contact_set("lower", net))
    place_rows([upper, lower], gaps = [exact_gap("upper", "lower", 0)])

    # X2's drains collected on m4 within its pins; each of X1's accessed down
    # on m4 within its pin and dropped to the via of X2's below it.
    below = contacts("lower", "q")
    track = collect("q_track", below, layer = "m4", side = "up")
    above_pins = contacts("upper", "q")
    for i, pin in enumerate(above_pins):
        reach = access("q_reach%d" % i, pin, layer = "m4", side = "down")
        segment("q_drop%d" % i, reach.landing, track.taps[i], layer = "m4", direction = "down")

    # Every pin of the cells', passed through; of `q`, only `upper`'s pins,
    # which reach the top edge.
    for row in ["upper", "lower"]:
        for net in ["g1", "g2", "q", "vss"]:
            if net == "q" and row != "upper":
                continue
            for pin in contacts(row, net):
                export(net, pin)
