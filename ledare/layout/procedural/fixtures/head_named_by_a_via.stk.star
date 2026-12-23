# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A via named as a head of the rows is named, by its gate terminal's pin,
where the script names its terminal at that pin otherwise: refused where the
via is named, as the parameters' `single_cuts` name a head by its pin in
`at`, so that a name there is a head's or a via's alone."""

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    bias = route_point("bias_pin", source = "tail.bias.gate.0")
    via("tail.bias.gate.0", bottom = "m1", top = "m2", at = bias)
