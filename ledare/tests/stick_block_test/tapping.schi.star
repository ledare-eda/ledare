# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, tapping.stk, that places the block
drawn from its own diagram, `drawn`, twice side by side in a row of cells,
its child's tap rail of s exported to both of the child's edges, one pin
from edge to edge, a rail as a parent's rows read it: for testing that a
parent continues a child's supply at its rail's width, on its own metal, to
its own edges, as the DAC comparator is to continue the StrongARM's. It
names the child's target as its child, so the build fills in its
parameters from that target's, as `placing`'s, whose parameters it shares.
It has no layout code of its own."""

ports([inout("d"), inp("g"), ground("s")])

for name in ("X1", "X2"):
    instance(name, child("drawn"), d = net("d"), g = net("g"), s = net("s"))
