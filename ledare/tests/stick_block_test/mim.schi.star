# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, mim.stk, of one MIM capacitor, its
width and its length unlike, and the substrate's tie to its ground port, s,
a rail among its passive rows alone (decisions/rows.md, "Taps are rows."):
for testing that a parent that places it turned a quarter passes LVS,
which compares the capacitor in the child's own cell, as its row drew it,
width along x (`capped`), and that a diagram ties its substrate beside a
passive row with no transistor. s joins no device of the schematic, as the
substrate is none (`no_connect`). It has no layout code of its own."""

ports([inout("a"), inout("b"), ground("s", no_connect = True)])

capacitor("C1", "mim", a = net("a"), b = net("b"), w = p().w, l = p().l)
