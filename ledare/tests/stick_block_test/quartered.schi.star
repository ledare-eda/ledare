# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, quartered.stk, that places blocks
turned a quarter: the block drawn from its own diagram, `drawn_opened`, four
times, each alone in a row of cells, turned 90, turned 270, mirrored and
turned 90, and mirrored and turned 270. For testing that the build draws a
diagram whose children are turned a quarter, through its checks, DRC, LVS
and the sign-off among them. It names its children's targets, so the build
fills in their parameters from those targets'. It has no layout code of its
own."""

ports([inout("d"), inp("g"), ground("s")])

for name in ("X1", "X2", "X3", "X4"):
    instance(name, child("drawn"), d = net("d"), g = net("g"), s = net("s"))
