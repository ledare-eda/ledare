# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The schematic of a block drawn from its procedural layout, paired.stk.star,
that places the block drawn from its own script, `drawn`, twice, as a
mirrored row of cells: for testing that a script places blocks as the
cells that their own actions drew, given to it as data, mirrored, joins
their pins and passes them through as its own, and that a tool that draws
it in its process draws the children by their script first
(ledare/layout/child_cells.py). It names the child's target as its child,
so the build fills in its parameters from that target's. Each child joins
its pair's gates as `in` and its drains as `out`, the four transistors in
parallel; the two children stand at mirrored places about the row's axis,
a pair of the schematic's, which the rows' placement holds the mirrored
row to."""

ports([inp("in"), inout("out"), ground("vss")])

for name in ("X1", "X2"):
    instance(name, child("drawn"), inp = net("in"), inn = net("in"), outp = net("out"), outn = net("out"), vss = net("vss"))

intents([symmetric(part("X1"), part("X2"))])
