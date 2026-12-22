# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two inverters of gf180mcuD's 6 V devices (`thick_oxide`), on one supply,
each in a frame of its own (two_thick.stk)."""

ports([inp("a1"), inp("a2"), out("y1"), out("y2"), supply("vdd"), ground("vss")])

pmos("MP1", "thick_oxide", d = net("y1"), g = net("a1"), s = net("vdd"), b = net("vdd"), w = 2000, l = 700)
nmos("MN1", "thick_oxide", d = net("y1"), g = net("a1"), s = net("vss"), b = net("vss"), w = 1000, l = 700)
pmos("MP2", "thick_oxide", d = net("y2"), g = net("a2"), s = net("vdd"), b = net("vdd"), w = 2000, l = 700)
nmos("MN2", "thick_oxide", d = net("y2"), g = net("a2"), s = net("vss"), b = net("vss"), w = 1000, l = 700)
