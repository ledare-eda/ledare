# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""paired.stk.star, its row of cells written as a list of its cells, `"|"` its axis.

What paired's script draws: two of the child, X1 mirrored left of the row's
axis and X2 right of it, written `["X1", "|", "X2"]` in place of
`"X1 | X2"`, which writes the same declaration.
"""

def _joined(signal, pins):
    """`signal`'s pins, X1's half and X2's, left to right, joined on m4.

    X1's pins land on m4 and join left to right; X2's are their image about
    the row's axis, each pin attached to its mirror image; the two halves
    join across the axis. Gives the segment across it.
    """
    half = len(pins) // 2
    left, right = pins[:half], pins[half:]
    lands = [land("%s_land%d" % (signal, i), contact, top = "m4") for i, contact in enumerate(left)]
    links = [
        segment("%s_link%d" % (signal, i), lands[i], lands[i + 1], layer = "m4", direction = "right")
        for i in range(len(lands) - 1)
    ]
    side = image(
        signal + "_side",
        lands + links,
        kind = "mirror_x",
        attach = dict(zip(left, reversed(right))),
        about = (left[-1], right[0]),
    )
    return segment(
        signal + "_across",
        lands[-1],
        side.counterpart(lands[-1]),
        layer = "m4",
        direction = "right",
    )

def layout():
    """The pair of cells, each net's pins joined on m4, and the pins.

    Returns:
      The authored physical interface.
    """
    pair = cells("pair", [part("X1"), "|", part("X2")], mirrored = [part("X1")])
    place_rows([pair])

    across_in = _joined("in", contacts(pair, net("in")))
    across_vss = _joined("vss", contacts(pair, net("vss")))
    across_out = _joined("out", contacts(pair, net("out")))
    top_to_bottom(across_in, across_vss, across_out, layers = ["m4"], name = "lanes")

    # Each child's ground pin, passed through as the block's.
    vss_pins = contacts(pair, net("vss"))
    return interface(
        exports = [
            expose(port("in"), across_in),
            expose(port("out"), across_out),
            expose(port("vss"), sites = {"pin_0": vss_pins[0], "pin_1": vss_pins[1]}),
        ],
        requires_from_parent = [
            connect(port("vss"), any_of = ["pin_0", "pin_1"]),
        ],
    )
