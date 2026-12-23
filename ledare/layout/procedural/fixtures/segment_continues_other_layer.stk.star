# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A segment that continues a rail's continuation on another layer."""

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    rail_end = route_point("rail_end", source = "top.rail")
    lead = junction("lead", layer = "m1")
    segment("on", rail_end, lead, layer = "m1", direction = "right", continues = True)
    segment(
        "further",
        lead,
        junction("far", layer = "m2"),
        layer = "m2",
        direction = "right",
        continues = True,
    )
