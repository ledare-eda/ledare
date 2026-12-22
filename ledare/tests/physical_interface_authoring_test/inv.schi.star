# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked leaf inverter schematic for physical interface authoring tests."""

ports([inp("a"), out("y"), supply("vdd"), ground("vss")])

pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = p().wp, l = p().l, fingers = 1)
nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = p().wn, l = p().l, fingers = 1)
