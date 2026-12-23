# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A small routing on each PDK: the tail's ground contacts collected on
m2, a column up from the collector's spine and the tail's gate's access,
the ground's strap to its rail, each exported or ordered."""

def layout():
    tail = row("tail", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        tail,
        rail("ground", net("vss")),
    ])

    track = collect("vss_track", contacts(tail, net("vss")), layer = "m2", side = "down")
    top = via("vss_top", bottom = "m2", top = "m3")
    column = segment("vss_column", track.spine, top, layer = "m2", direction = "right")
    [bias] = gate(tail, net("bias"))
    reach = access("bias_reach", bias, layer = "m2", side = "down")
    rail_pin = route_point("ground_pin", source = "ground.rail")
    left_to_right(reach.landing, top)
    return interface(exports = [expose(port("vss"), rail_pin)])
