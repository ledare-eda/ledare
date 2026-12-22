# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, cut_upright.stk, whose one subcell,
`railed`, M1 below a tap rail of s exported to both of its edges, one pin
from edge to edge, stands turned a quarter in a row of cells of the block's
own layout, its rail upright (stick_format.md, "Subcells"): for testing
that a parent continues a turned subcell's upright supply rail by a column
on its own metal, at the rail's width, to its own edges, as it continues a
turned child block's. It has no layout code of its own."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = p().w, l = p().l)
