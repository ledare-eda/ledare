# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A fixture of Ledare's, a gate of two inputs: a NAND, y low where a and b
are both high, whose bench drives each input from copies of the gate."""

ports([inp("a"), inp("b"), out("y"), supply("vdd"), ground("vss")])

pmos("MPA", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = p().wp, l = p().l)
pmos("MPB", "core", d = "y", g = "b", s = "vdd", b = "vdd", w = p().wp, l = p().l)
nmos("MNB", "core", d = "y", g = "b", s = "mid", b = "vss", w = p().wn, l = p().l)
nmos("MNA", "core", d = "mid", g = "a", s = "vss", b = "vss", w = p().wn, l = p().l)
