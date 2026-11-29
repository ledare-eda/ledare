# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A diode of Ledare's passives fixture: an N+ diode `size` square from vss,
the substrate, to g. Its layout is its stick diagram, diode.stk: the diode over
its tap and its terminals' columns to its right, each a pin over the whole
height, leaving m3 and m4 open for a parent's tracks over it."""

ports([inout("g"), ground("vss")])

diode("D", "ndiode", a = "vss", c = "g", w = p().size, l = p().size)
