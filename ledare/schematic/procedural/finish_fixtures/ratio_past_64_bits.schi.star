# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A dummy switch whose ratio, reduced, has a term past 64 bits: -2**63 over -1."""

ports([
    clock("clk", complement = port("clkb")),
    clock("clkb", complement = port("clk")),
    inp("vin"),
    out("vout"),
    ground("vss"),
])

nmos("MS", "core", d = net("vin"), g = net("clk"), s = net("vout"), b = net("vss"), w = 2000, l = 500)
nmos("MD", "core", d = net("vout"), g = net("clkb"), s = net("vout"), b = net("vss"), w = 1000, l = 500)

intents([dummy_switch(part("MD"), switch = part("MS"), node = net("vout"), ratio = (-9223372036854775807 - 1, -1))])
