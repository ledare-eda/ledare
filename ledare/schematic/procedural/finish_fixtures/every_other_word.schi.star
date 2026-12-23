# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sampling switch with its dummy, holding a child with a connection left open: the intents that the presets and pairs don't state."""

ports([
    clock("clk", complement = port("clkb")),
    clock("clkb", complement = port("clk")),
    inp("vin"),
    out("vout"),
    ground("vss"),
])

nmos("MS", "core", d = net("vin"), g = net("clk"), s = net("vout"), b = net("vss"), w = 2000, l = 500)
nmos("MD", "core", d = net("vout"), g = net("clkb"), s = net("vout"), b = net("vss"), w = 1000, l = 500)
capacitor("CH", "mim", a = net("vout"), b = net("vss"), w = 6000, l = 6000)
instance("XL", child("left"), a = net("vout"), b = no_connect(), vss = net("vss"))

intents([
    dummy_switch(part("MD"), switch = part("MS"), node = net("vout"), ratio = (2, 4)),
    aggressor(net("clk")),
    speed_critical(net("clk")),
    sensitive(net("vout")),
    resistance_critical(net("vin")),
    aging_critical(part("MS")),
    forward_biased(term("MD.d"), why = "vout swings below vss as the switch opens"),
])
