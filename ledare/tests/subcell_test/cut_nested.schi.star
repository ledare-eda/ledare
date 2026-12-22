# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The block of cut.schi.star drawn from a diagram whose subcells nest,
cut_nested.stk (stick_format.md, "Subcells", "Its depth"): cut's two subcells,
`ringed` and `held`, placed by a third, `both`, which the block's own layout
places, so that its build draws two levels of subcells, the block's
`subcell_depth`. Its circuit is cut's, M1 and X1, the block drawn from its own
diagram, `drawn_opened`, so that the two layouts draw the same devices, one cut
deeper. It has no layout code of its own."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = p().w, l = p().l, fingers = 2)
instance("X1", child("drawn"), d = net("d"), g = net("g"), s = net("s"))
