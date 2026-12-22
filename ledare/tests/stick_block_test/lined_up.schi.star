# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block that places the block drawn from its own diagram, `drawn`,
three times in two rows of cells of unlike widths, X1 and X2 side by side
and X3 below them, X2's drain and X3's joined as mid, which a line-up
stands X3 under. Its layout is a stick diagram, lined_up.stk, and
//ledare/tests/script_layout_test's `lined_up`, a script of this same
schematic, draws the same cell. It names the child's target as its child,
so the build fills in its parameters from that target's. It has no layout
code of its own."""

ports([inout("d"), inp("g"), ground("s")])

instance("X1", child("drawn"), d = net("d"), g = net("g"), s = net("s"))
instance("X2", child("drawn"), d = net("mid"), g = net("g"), s = net("s"))
instance("X3", child("drawn"), d = net("mid"), g = net("d"), s = net("s"))
