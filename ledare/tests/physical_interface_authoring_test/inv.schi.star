# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked leaf inverter schematic for physical interface authoring tests."""

ports([inp("a"), out("y"), supply("vdd"), ground("vss")])

pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = p().wp, l = p().l, fingers = 1)
nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = p().wn, l = p().l, fingers = 1)
