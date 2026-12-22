# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its procedural layout, tapping_script.stk.star, that
places the block drawn from its own diagram, `drawn`, twice side by side in
a row of cells, its child's tap rail of s exported to both of the child's
edges, one pin from edge to edge, a rail as a parent's rows read it, as
`tapping` does from its diagram: for testing that a script continues a
child's rail pin at its width, on its own metal, from each end of it, to its
own edges and between the two, and pins each outer piece. It names the
child's target as its child, so the build fills in its parameters from that
target's. It has no layout code of its own."""

ports([inout("d"), inp("g"), ground("s")])

for name in ("X1", "X2"):
    instance(name, child("drawn"), d = net("d"), g = net("g"), s = net("s"))
