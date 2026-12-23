# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two `no_end_pads` that cover the same lines, which `Layout.state`'s
check refuses."""

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    no_end_pads(nets = [net("outn"), net("outp")], layers = ["m2"], why = "the outputs' tracks are dense")
    no_end_pads(layers = ["m2", "m3"], why = "every track is dense")
