# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block that places the mismatched block as its own test checks it, for
testing that the matching test leaves that block's shortfalls to its own
test and counts those that the parent's wires add: the wire of `b` runs
across both transistors' gates, another net's metal over M1's (b is M2's
drain), as its stick diagram, mismatched_parent.stk, draws it. It names the
mismatched block's target as its child, so the build fills in its
parameters from that target's, and its children test checks that it places
it at them."""

ports([inout("a"), inout("b"), inp("g"), ground("s")])

instance("X1", child("mismatched"), a = net("a"), b = net("b"), g = net("g"), s = net("s"))
