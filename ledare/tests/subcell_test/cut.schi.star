# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, cut.stk, cut into two subcells
(stick_format.md, "Subcells"), each a `def` of the diagram drawn apart, by
a chain of its own, and placed by the block's own rows of cells: `ringed`,
M1, of two fingers, in a transistor row inside a guard ring of s, whose
lower side is its tap rail; and `held`, which places X1, the block drawn from its
own diagram, `drawn_opened`, in its own row of cells. d, g and s cross
both cuts. It names its child's target, so the build fills in its
parameters from that target's. It has no layout code of its own."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = p().w, l = p().l, fingers = 2)
instance("X1", child("drawn"), d = net("d"), g = net("g"), s = net("s"))
