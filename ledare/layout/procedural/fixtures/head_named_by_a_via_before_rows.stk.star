# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A via named as a head of the rows, by its gate terminal's pin, before
`place_rows` places the rows, and without `cuts`: refused where the via is
named, by the check after the run, once the rows' heads are known."""

def layout():
    joint = junction("joint", layer = "m1")
    via("tail.bias.gate.0", bottom = "m1", top = "m2", at = joint)

    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
