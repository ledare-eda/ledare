# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, over_precise.stk, that routes over a
placed block's precise pair on a layer that the block leaves open: X1,
`precise`, whose M1 and M2 ask for no unrelated conductors and the same
metal, its pins passed through as the block's, and a and n, ports of the
block's own that it passes through on m4 from its bottom edge to its top,
across X1: a at X1's left end, and n beside it, where it falls over M1's
gate unless the lowering keeps it off.
Its parameters say which statement it makes of X1's group by its members'
paths (`OverPreciseParameters.statement`): none, as the lowering holds the
group by default; a waiver of its keep-off; or the same metal at either
coverage; with the same metal at equal coverage, and with none, said so,
it crosses the pair with a wide column of g, X1's gate net, instead. It names
its child's target, so the build fills in its parameters from that target's.
It has no layout code of its own."""

ports([
    inout("d1"),
    inout("d2"),
    inp("g"),
    ground("s"),
    inout("a", no_connect = True),
    inout("n", no_connect = True),
])

instance("X1", child("precise"), d1 = "d1", d2 = "d2", g = "g", s = "s")
