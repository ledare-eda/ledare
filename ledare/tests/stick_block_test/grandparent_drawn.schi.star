# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, grandparent_drawn.stk, that places
`parent_drawn` twice, a block drawn from a diagram that places a block
itself: for testing that the build draws a diagram two levels above a leaf,
its drawing reading the cells that it places at every depth through its
circuit's blocks (`Block.of_package`), and that its wires continue a
child's rail pins on their own layer. Its two instances share the ports,
side by side. It has no layout code of its own."""

ports([inout("d"), inp("g"), ground("s")])

for name in ("X1", "X2"):
    instance(name, child("parent"), d = net("d"), g = net("g"), s = net("s"))
