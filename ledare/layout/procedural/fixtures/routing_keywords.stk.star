# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every routing word with each keyword that it takes: terminals of each
native area; a reaching junction; a via at a terminal with two cuts along
x; a landing with two along y; a segment as wide as stated that continues
the top rail, and one that continues it further; an access with two cuts;
a collector with a side for each contact and its spine at a contact, and
one with its spine between two contacts and two cuts; an image free on x;
an export of a straight run; and orders on layers and named."""

def layout():
    loads_row = row("loads", "M3 M4", sd = "down")
    pair = row("pair", "M1 M2", sd = "up")
    tail_row = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        loads_row,
        pair,
        tail_row,
        rail("ground", net("vss")),
    ])

    rail_end = route_point("top_end", source = "top.rail", native_area = True)
    auto = route_point("auto", source = "top.rail", native_area = "auto")
    off = route_point("off", source = "ground.rail", native_area = False)
    lead = junction("lead", layer = "m1")
    far = junction("far", layer = "m1")
    segment(
        "rail_on",
        rail_end,
        lead,
        layer = "m1",
        direction = "right",
        min_width = 380,
        continues = True,
    )
    segment("rail_further", lead, far, layer = "m1", direction = "right", continues = True)
    lift = via("auto_lift", bottom = "m1", top = "m2", at = auto, cuts = "two_x")
    segment("off_lift", off, via("off_via", bottom = "m1", top = "m2"), layer = "m1", direction = "up")
    loads = contacts(loads_row, net("vdd"))
    supply = collect(
        "supply",
        loads,
        layer = "m2",
        side = ["up", "down", "up"],
        spine = loads[1],
        spine_layer = "m3",
    )
    tails = contacts(pair, net("tail"))
    tail = collect(
        "tail",
        tails,
        layer = "m2",
        side = "up",
        spine = (tails[0], tails[1]),
        spine_layer = "m3",
        cuts = "two_y",
    )
    landing = land("tail_column", tail, top = "m4", cuts = "two_y")
    [bias] = gate(tail_row, net("bias"))
    reach = access("bias_reach", bias, layer = "m3", side = "down", cuts = "two_x")
    dangle = junction("dangle", layer = "m3", reaching = True)
    arm = segment("arm", reach.landing, dangle, layer = "m3", direction = "left")
    [inp] = gate(pair, net("inp"))
    [inn] = gate(pair, net("inn"))
    image(
        "arm_image",
        [arm],
        kind = "half_turn",
        attach = {},
        about = (inp, inn),
        free = ["x"],
    )
    left_to_right(lift, supply.spine, tail.spine, layers = ["m2"], name = "spines")
    top_to_bottom(landing, reach.landing, layers = ["m3", "via2"])
    return interface(
        exports = [
            expose(port("vdd"), run(supply.buses[0])),
            expose(port("inp"), inp),
            expose(port("inn"), inn),
        ],
    )
