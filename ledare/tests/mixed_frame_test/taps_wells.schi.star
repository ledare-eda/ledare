# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PMOS of gf180mcuD's 6 V devices (`thick_oxide`), MP1, and one of its
3.3 V devices (`core`), MP2, on one supply, each in a well of its own, the
substrate's taps between the wells, and a core NMOS, MN3, below them
(taps_wells.stk)."""

ports([inp("a1"), inp("a2"), inp("a3"), out("y1"), out("y2"), out("y3"), supply("vdd"), ground("vss")])

pmos("MP1", "thick_oxide", d = net("y1"), g = net("a1"), s = net("vdd"), b = net("vdd"), w = 2000, l = 700)
pmos("MP2", "core", d = net("y2"), g = net("a2"), s = net("vdd"), b = net("vdd"), w = 2000, l = 280)
nmos("MN3", "core", d = net("y3"), g = net("a3"), s = net("vss"), b = net("vss"), w = 1000, l = 280)
