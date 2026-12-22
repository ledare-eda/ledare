# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every routing word with what it takes alone, every keyword left at its
default: a terminal of the ground's rail, the tail's ground contacts and
its gate, junctions, a boundary, a via, a landing, the tail's bound,
segments, an access, a collector, an image of a segment between two
junctions, an export of a segment and of a terminal, and an order of each
word."""

def layout():
    loads = row("loads", "M3 M4", sd = "down")
    pair = row("pair", "M1 M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", "vdd"),
        loads,
        pair,
        tail,
        rail("ground", "vss"),
    ])

    rail_pin = terminal("ground_pin", source = "ground.rail")
    [bias] = gate(tail, "bias")
    track = collect("vss_track", contacts(tail, "vss"), layer = "m2", side = "down")
    column = land("vss_column", track, top = "m3")
    foot = via("ground_via", bottom = "m1", top = "m2")
    strap = segment("ground_strap", rail_pin, foot, layer = "m1", direction = "up")
    corner = junction("corner", layer = "m3")
    edge = boundary("edge", layer = "m3", side = "bottom")
    drop = segment("drop", column, corner, layer = "m3", direction = "down")
    out = segment("out", corner, edge, layer = "m3", direction = "down")
    reach = access("bias_reach", bias, layer = "m2", side = "down")
    stub = segment(
        "stub",
        junction("stub_start", layer = "m4"),
        junction("stub_end", layer = "m4"),
        layer = "m4",
        direction = "right",
    )
    [inp] = gate(pair, "inp")
    [inn] = gate(pair, "inn")
    image("stub_image", [stub], kind = "mirror_x", attach = {}, about = (inp, inn))
    left_of(foot, column)
    above(bound(tail), corner, reach.landing)
    return interface(
        ports = [
            port("vss", out),
            port("inp", inp),
            port("inn", inn),
        ],
    )
