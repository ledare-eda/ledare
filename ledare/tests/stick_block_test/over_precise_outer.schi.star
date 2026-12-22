# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its procedural layout, over_precise_outer.stk.star,
that places the block over a precise pair, `over_precise_script`, as X3,
and states the precise pair's group, X3's X1's, by its members' paths two
levels down, "X3/X1/M1": for testing that a script names a group at any
depth through the blocks that it places. Its ports are its child's, whose
pins it passes through. It names its child's target, so the build fills in
its parameters from that target's. It has no layout code of its own."""

ports([
    inout("d1"),
    inout("d2"),
    inp("g"),
    ground("s"),
    inout("a"),
    inout("n"),
])

instance("X3", child("over_precise"), d1 = net("d1"), d2 = net("d2"), g = net("g"), s = net("s"), a = net("a"), n = net("n"))
