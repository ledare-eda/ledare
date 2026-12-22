# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two RCs, each a block, and a parent's wire through one of them: a port of
the parent's, t, at its left edge, joined to X1's b by a wire that crosses
X1's interior, where X1's fill gives way to it, while X2's stays whole. Its
layout is its stick diagram, crossed.stk."""

ports([
    inout("a"),
    inout("t"),
    inout("n"),
    inout("y"),
    ground("vss"),
])

instance("X1", child("first"), a = net("a"), b = net("t"), vss = net("vss"))
instance("X2", child("second"), a = net("n"), b = net("y"), vss = net("vss"))
