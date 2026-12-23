# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image under mirror_y: the loads' outn drain's access down to m2,
an m2 segment down to a junction and one up to the cell's top edge; their
images the pair's outn drain's, the segments' directions and the
boundary's edge turned."""

def layout():
    loads = row("loads", "M3 M4", sd = "down")
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        loads,
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    [upper] = contacts(loads, net("outn"))
    [lower] = contacts(pair, net("outn"))
    reach = access("upper_reach", upper, layer = "m2", side = "down")
    down = segment(
        "upper_down",
        reach.landing,
        junction("meet", layer = "m2"),
        layer = "m2",
        direction = "down",
    )
    up = segment(
        "upper_up",
        reach.landing,
        boundary("upper_edge", layer = "m2", side = "top"),
        layer = "m2",
        direction = "up",
    )
    low = image(
        "lower_side",
        [reach, down, up],
        kind = "mirror_y",
        attach = {upper: lower},
        about = (upper, lower),
    )
    return interface(exports = [expose(port("outn"), low.counterpart(up))])
