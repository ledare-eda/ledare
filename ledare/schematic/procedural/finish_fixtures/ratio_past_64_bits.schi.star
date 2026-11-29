# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A dummy switch whose ratio, reduced, has a term past 64 bits: -2**63 over -1."""

ports([
    clock("clk", complement = "clkb"),
    clock("clkb", complement = "clk"),
    inp("vin"),
    out("vout"),
    ground("vss"),
])

nmos("MS", "core", d = "vin", g = "clk", s = "vout", b = "vss", w = 2000, l = 500)
nmos("MD", "core", d = "vout", g = "clkb", s = "vout", b = "vss", w = 1000, l = 500)

intents([dummy_switch("MD", switch = "MS", node = "vout", ratio = (-9223372036854775807 - 1, -1))])
