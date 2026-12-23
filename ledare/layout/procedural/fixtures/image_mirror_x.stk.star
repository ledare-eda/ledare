# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image under mirror_x: the pair's outn drain collected on m2 and
landed up to m3 with two cuts, a column up from it to a bend and out to the
cell's left edge, and the inp gate's access with two cuts and a feed left
from it; their images outp's and inn's, each copy named after the image
and in the order in which the things hold their parts, the landing's and
the access's cuts its image's too."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    [left] = contacts(pair, net("outn"))
    [right] = contacts(pair, net("outp"))
    [inp] = gate(pair, net("inp"))
    [inn] = gate(pair, net("inn"))
    track = collect("outn_track", [left], layer = "m2", side = "up")
    column = land("outn_column", track, top = "m3", cuts = "two_x")
    bend = junction("outn_bend", layer = "m3")
    rise = segment("outn_rise", column, bend, layer = "m3", direction = "up")
    out = segment(
        "outn_out",
        bend,
        boundary("outn_edge", layer = "m3", side = "left"),
        layer = "m3",
        direction = "left",
    )
    lift = access("inp_lift", inp, layer = "m2", side = "down", cuts = "two_y")
    feed = segment(
        "inp_feed",
        lift.landing,
        junction("inp_end", layer = "m2"),
        layer = "m2",
        direction = "left",
    )
    outp = image(
        "outp_side",
        [track, column, rise, out, lift, feed],
        kind = "mirror_x",
        attach = {left: right, inp: inn},
        about = (inp, inn),
    )
    left_to_right(column, outp.counterpart(column))
    return interface(exports = [expose(port("outn"), out), expose(port("outp"), outp.counterpart(out))])
