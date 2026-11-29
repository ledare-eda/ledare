# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An RC of Ledare's passives fixture: a resistor 40 um long from a to b, and a
MIM capacitor `size` wide and long from b to vss. Its layout is its stick
diagram, rc.stk: the resistor, the columns of a and b, the capacitor and the
column of vss, left to right, each column a pin over the whole height, leaving
m3 and m4 open for a parent's tracks over it."""

ports([inout("a"), inout("b"), ground("vss")])

resistor("R", "poly_high", a = "a", b = "b", body = "vss", l = 40000)
capacitor("C", "mim", a = "b", b = "vss", w = p().size, l = p().size)
