# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An inverter of gf180mcuD's 6 V devices (`thick_oxide`), at the class's
least length: the thick-oxide fixtures' frame alone (alone.stk)."""

ports([inp("a"), out("y"), supply("vdd"), ground("vss")])

pmos("MP", "thick_oxide", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = 2000, l = 700)
nmos("MN", "thick_oxide", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 700)
