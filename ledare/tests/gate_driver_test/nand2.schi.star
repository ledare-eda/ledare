# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A fixture of Ledare's, a gate of two inputs: a NAND, y low where a and b
are both high, whose bench drives each input from copies of the gate."""

ports([inp("a"), inp("b"), out("y"), supply("vdd"), ground("vss")])

pmos("MPA", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = p().wp, l = p().l)
pmos("MPB", "core", d = net("y"), g = net("b"), s = net("vdd"), b = net("vdd"), w = p().wp, l = p().l)
nmos("MNB", "core", d = net("y"), g = net("b"), s = net("mid"), b = net("vss"), w = p().wn, l = p().l)
nmos("MNA", "core", d = net("mid"), g = net("a"), s = net("vss"), b = net("vss"), w = p().wn, l = p().l)
