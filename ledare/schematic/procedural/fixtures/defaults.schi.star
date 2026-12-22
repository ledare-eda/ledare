# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every word with its keywords left to their defaults."""

ports([inp("a"), out("b"), inout("c"), supply("vdd"), ground("vss"), bias("nb"), clock("clk")])

nmos("M1", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
pmos("M2", "core", d = net("b"), g = net("nb"), s = net("vdd"), b = net("vdd"), w = 2000, l = 180)
resistor("R1", "poly_high", a = net("c"), b = net("b"), body = net("vss"), l = 4000)
resistor("R2", "poly_high", a = net("c"), b = net("b"), body = net("vss"), l = 4000, w = None)
capacitor("C1", "mim", a = net("clk"), b = net("vss"), w = 5000, l = 5000)
diode("D1", "ndiode", a = net("vss"), c = net("a"), w = 500, l = 500)

intents([precise_match([part("R1"), part("R2")]), parasitic_symmetry()])
