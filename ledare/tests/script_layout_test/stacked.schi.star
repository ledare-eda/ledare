# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The schematic of a block drawn from its procedural layout, stacked.stk.star,
that places the block drawn from its own script, `drawn`, twice, one above
the other: for testing that a script's rows of cells meet, abutting, the
upper child's pins touching the lower's on nets of the parent's, that the
drawing checks the meets, places the cells and passes their pins through,
and that its routes take the cells' pins by `access` and
`collect`. It names the child's target as its child, so the build fills in
its parameters from that target's.

X1 and X2 are joined alike, in parallel: their gates on `g1` and `g2`,
which the two children meet on, their drains on `q`, and their grounds,
which meet too. The layout exports `q` from X1."""

ports([inp("g1"), inp("g2"), inout("q"), ground("vss")])

for name in ("X1", "X2"):
    instance(name, child("drawn"), inp = net("g1"), inn = net("g2"), outp = net("q"), outn = net("q"), vss = net("vss"))
