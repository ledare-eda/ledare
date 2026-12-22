# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Leaf inverter schematic with a three-stop output column for pin-parity tests."""

ports([inp("a"), inp("b"), out("y"), supply("vdd"), ground("vss")])

pmos("MP1", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = p().wp, l = p().l, fingers = 1)
pmos("MP2", "core", d = net("y"), g = net("b"), s = net("vdd"), b = net("vdd"), w = p().wp, l = p().l, fingers = 1)
nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = p().wn, l = p().l, fingers = 1)
