# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural layout wrapping `paired`'s child row and routing inside a private
subcell `inner`, passing all pins through to verify named forwarded sites,
clipped regions, and transformed extraction points survive private subcell
boundaries through post-draw merging."""

def _joined(signal, pins):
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

def inner():
    """Mirrored child pair and m4 connections inside a private subcell.

    Returns:
      The authored private physical interface.
    """
    pair = cells("pair", "X1 | X2", mirrored = [part("X1")])
    placed = place_rows([pair])

    across_in = _joined("in", contacts(pair, net("in")))
    across_vss = _joined("vss", contacts(pair, net("vss"), key = "north"))
    across_out = _joined("out", contacts(pair, net("out")))
    top_to_bottom(across_in, across_vss, across_out, layers = ["m4"], name = "lanes")

    x1 = placed.cell(part("X1"))
    x2 = placed.cell(part("X2"))
    return interface(
        exports = [
            expose(net("in"), across_in),
            expose(net("out"), across_out),
            expose(
                net("vss"),
                sites = {
                    "x1_north": x1.port("vss").site("north"),
                    "x1_south": x1.port("vss").site("south"),
                    "x2_north": x2.port("vss").site("north"),
                    "x2_south": x2.port("vss").site("south"),
                },
            ),
        ],
    )

def layout():
    """Places the private subcell `inner` and forwards every pin through.

    Returns:
      The authored physical interface.
    """
    placed = place_rows([cell("wrap", subcell(inner))])
    wrap = placed.cell(subcell(inner))
    vss_keys = ["x1_north", "x1_south", "x2_north", "x2_south"]
    return interface(
        exports = [
            expose(port("in"), wrap.site(net("in"))),
            expose(port("out"), wrap.site(net("out"))),
            expose(port("vss"), sites = {k: wrap.site(net("vss"), key = k) for k in vss_keys}),
        ],
        requires_from_parent = [
            connect(port("vss"), all_of = vss_keys),
        ],
    )
