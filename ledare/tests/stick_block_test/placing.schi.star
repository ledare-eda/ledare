# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, placing.stk, that places the block
drawn from its own diagram, `drawn`, four times in two rows of cells, each
row a mirrored pair: the upper row's two flipped top to bottom, one of them
mirrored and turned a half, the other turned a half, and the lower row's
one mirrored, the other as its target drew it. For testing that the build
draws a diagram whose children are mirrored and turned, through its
checks, DRC, LVS and the matching test among them, and that a lowering
that widens the gap between two rows of cells moves the cells with their
rows. It names the child's target as its child, so the build fills in its
parameters from that target's. It has no layout code of its own."""

ports([inout("d"), inp("g"), ground("s")])

for name in ("X1", "X2", "X3", "X4"):
    instance(name, child("drawn"), d = "d", g = "g", s = "s")

# Each row's two cells stand at mirrored places about its axis, which
# the rows' placement holds to pairs of the schematic's.
intents([symmetric("X1", "X2"), symmetric("X3", "X4")])
