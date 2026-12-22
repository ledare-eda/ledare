# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""paired's schematic, of a block drawn from paired_list.stk.star, paired's
script with its row of cells written as a list of its cells, `"|"` its
axis, `["X1", "|", "X2"]`: for testing that a list writes what a pattern
does, through the drawing and the checks. It has no layout code of its own."""

ports([inp("in"), inout("out"), ground("vss")])

for name in ("X1", "X2"):
    instance(name, child("drawn"), inp = net("in"), inn = net("in"), outp = net("out"), outn = net("out"), vss = net("vss"))

intents([symmetric(part("X1"), part("X2"))])
