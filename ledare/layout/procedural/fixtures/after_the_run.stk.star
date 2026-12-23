# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The checks after a run that completes, each at what it names, in the
order of the text: a row that no `place_rows` took, a terminal that
nothing meets, and a relaxation of a net without its image's."""

def layout():
    spare = row("spare", "M0", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
    route_point("unmet", source = "ground.rail")
    allow_min_space(nets = [net("outn")], layers = ["m3"], why = "outn's track is dense")
