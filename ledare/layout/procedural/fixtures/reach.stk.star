# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two rows' facing contacts of one net joined on one via by a reach: the
loads' contact of outn escaping down to its access's via, and the pair's,
which stands across from it as the pair's devices are written the other
way round, escaping up to a turn and running left along the track to that
via; and a column landed on the track of that via alone, up to the top
edge, the output's pin."""

def layout():
    """The rows, outn's contacts joined on one via by a reach, and its column."""
    loads = row("loads", "M3 M4", sd = "down")
    pair = row("pair", "M2 M1", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        loads,
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
    [upper] = contacts(loads, net("outn"))
    [lower] = contacts(pair, net("outn"))
    kept = access("kept", upper, layer = "m2", side = "down")
    reach("reached", lower, landing = kept.landing, side = "up")
    lift = via("lift", bottom = "m2", top = "m3", on = (kept.landing, kept.landing))
    top = boundary("top_edge", layer = "m3", side = "top")
    return interface(exports = [expose(port("outn"), segment("column", lift, top, layer = "m3", direction = "up"))])
