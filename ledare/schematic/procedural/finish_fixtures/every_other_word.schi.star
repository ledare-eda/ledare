# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sampling switch with its dummy, holding a child with a pin left open: the intents that the presets and pairs don't state."""

ports([
    clock("clk", complement = "clkb"),
    clock("clkb", complement = "clk"),
    inp("vin"),
    out("vout"),
    ground("vss"),
])

nmos("MS", "core", d = "vin", g = "clk", s = "vout", b = "vss", w = 2000, l = 500)
nmos("MD", "core", d = "vout", g = "clkb", s = "vout", b = "vss", w = 1000, l = 500)
capacitor("CH", "mim", a = "vout", b = "vss", w = 6000, l = 6000)
instance("XL", child("left"), a = "vout", b = no_connect(), vss = "vss")

intents([
    dummy_switch("MD", switch = "MS", node = "vout", ratio = (2, 4)),
    aggressor("clk"),
    speed_critical("clk"),
    sensitive("vout"),
    resistance_critical("vin"),
    aging_critical("MS"),
    forward_biased("MD", "d", why = "vout swings below vss as the switch opens"),
])
