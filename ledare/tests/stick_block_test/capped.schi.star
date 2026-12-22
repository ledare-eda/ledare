# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, capped.stk, that places the block of
one MIM capacitor, `mim`, turned a quarter, and passes its pins through as
its own: for testing that LVS of a parent whose child is turned a quarter
compares the capacitor at its own width and length, as the child's own cell
draws it, width along x, where a quarter turn lays its width along y in the
parent (proposals/done/stick_hierarchy.md, "Mirrored and turned cells"). It
names the child's target, so the build fills in its parameters from that
target's. It has no layout code of its own."""

ports([inout("a"), inout("b"), ground("s")])

instance("XC", child("mim"), a = net("a"), b = net("b"), s = net("s"))
