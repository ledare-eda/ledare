# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's `most_gap` along y, the graph's distance across y: two vias,
a via and a junction, a terminal and a via, and a segment that runs right
and a via, each held by its y; along x, written or left out, or None, as
before, the same two things along x and along y two distances of two
texts; and one of no length along y, which states nothing."""

def layout():
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    [outn] = contacts("pair", "outn")
    [outp] = contacts("pair", "outp")
    n = access("outn_reach", outn, layer = "m3", side = "down")
    p = access("outp_reach", outp, layer = "m3", side = "down")
    n_column = segment(
        "outn_column",
        n.landing,
        boundary("outn_bottom", layer = "m3", side = "bottom"),
        layer = "m3",
        direction = "down",
    )
    bend = junction("bend", layer = "m3")
    arm = segment("outp_arm", p.landing, bend, layer = "m3", direction = "right")
    most_gap(n.landing, p.landing, 2400, along = "y")
    most_gap(n.landing, bend, 1200, along = "y")
    most_gap(outn, p.landing, 2400, along = "y")
    most_gap(arm, n.landing, 1200, along = "y")
    most_gap(n.landing, p.landing, 2400)
    most_gap(n_column, bend, 1200, along = "x")
    most_gap(outn, bend, 1200, along = None)
    most_gap(arm, n_column, None, along = "y")
