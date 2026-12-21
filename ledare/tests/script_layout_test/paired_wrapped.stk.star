# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural layout wrapping `paired`'s child row and routing inside a private
subcell `inner`, passing all pins through to verify named forwarded sites,
clipped regions, and transformed extraction points survive private subcell
boundaries through post-draw merging."""

def _joined(net, pins):
    half = len(pins) // 2
    left, right = pins[:half], pins[half:]
    lands = [land("%s_land%d" % (net, i), pin, top = "m4") for i, pin in enumerate(left)]
    links = [
        segment("%s_link%d" % (net, i), lands[i], lands[i + 1], layer = "m4", direction = "right")
        for i in range(len(lands) - 1)
    ]
    side = image(
        net + "_side",
        lands + links,
        kind = "mirror_x",
        attach = dict(zip(left, reversed(right))),
        about = (left[-1], right[0]),
    )
    return segment(
        net + "_across",
        lands[-1],
        side.counterpart(lands[-1]),
        layer = "m4",
        direction = "right",
    )

def inner():
    """Mirrored child pair and m4 connections inside a private subcell."""
    place_rows([cells("pair", "X1 | X2", mirrored = ["X1"])])

    across_in = _joined("in", contacts("pair", "in"))
    across_vss = _joined("vss", contacts("pair", "vss", only_sites = ["north"]))
    across_out = _joined("out", contacts("pair", "out"))
    above(across_in, across_vss, across_out, layers = ["m4"], name = "lanes")

    export("in", across_in)
    export("out", across_out)
    for pin in contacts("pair", "vss"):
        export("vss", pin)

def layout():
    """Places the private subcell `inner` and forwards every pin through."""
    place_rows([cells("wrap", inner)])
    for net in ["in", "out", "vss"]:
        for pin in contacts("wrap", net):
            export(net, pin)
