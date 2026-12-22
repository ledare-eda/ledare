# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two inverters of gf180mcuD's 3.3 V devices (`core`), on one supply, each
in a frame of its own: the baseline that beside_core's gap is measured
against (two_core.stk)."""

ports([inp("a1"), inp("a2"), out("y1"), out("y2"), supply("vdd"), ground("vss")])

pmos("MP1", "core", d = net("y1"), g = net("a1"), s = net("vdd"), b = net("vdd"), w = 2000, l = 280)
nmos("MN1", "core", d = net("y1"), g = net("a1"), s = net("vss"), b = net("vss"), w = 1000, l = 280)
pmos("MP2", "core", d = net("y2"), g = net("a2"), s = net("vdd"), b = net("vdd"), w = 2000, l = 280)
nmos("MN2", "core", d = net("y2"), g = net("a2"), s = net("vss"), b = net("vss"), w = 1000, l = 280)
