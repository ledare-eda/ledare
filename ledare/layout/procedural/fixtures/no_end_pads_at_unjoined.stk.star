# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A `no_end_pads` that lists a via joined to no terminal."""

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    alone = via("alone", bottom = "m1", top = "m2")
    no_end_pads(at = [alone], why = "the via stands alone")
