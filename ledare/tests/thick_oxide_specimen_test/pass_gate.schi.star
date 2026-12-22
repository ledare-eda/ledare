# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A transmission gate of gf180mcuD's 6 V devices (`thick_oxide`), MN1 and
MP1, which pass a to y while en is high, and an inverter of its 3.3 V
devices (`core`), MP2 and MN2, which drives MP1's gate, enb, from en: a
block that mixes classes, each in a frame of its own (pass_gate.stk), the
specimen that runs both classes through a spec and a sign-off."""

ports([inp("a"), inp("en"), out("y"), supply("vdd"), ground("vss")])

nmos("MN1", "thick_oxide", d = net("y"), g = net("en"), s = net("a"), b = net("vss"), size = p().switch_n)
pmos("MP1", "thick_oxide", d = net("y"), g = net("enb"), s = net("a"), b = net("vdd"), size = p().switch_p)
pmos("MP2", "core", d = net("enb"), g = net("en"), s = net("vdd"), b = net("vdd"), size = p().driver_p)
nmos("MN2", "core", d = net("enb"), g = net("en"), s = net("vss"), b = net("vss"), size = p().driver_n)
