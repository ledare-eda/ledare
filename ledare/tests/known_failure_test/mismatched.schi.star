# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block whose layout is known to fall short of its matched group's level,
for testing `known_violations` in `ledare_block` for the matching and
symmetry tests: two transistors that must match precisely, drawn side by
side, which no common centroid is, from its stick diagram, mismatched.stk:
the pair sharing its source above its tap, the gates collected on a track
above the row, from which g's column rises to the top edge, each drain's
column rising from its contact, below the row, across it to the top edge,
so that a parent's wire can join them at any height of the row, and s's
column beside the row, spanning the cell; a's and b's vias one cut."""

ports([inout("a"), inout("b"), inp("g"), ground("s")])

unit = dict(w = 4 * p().l, l = p().l)
nmos("M1", "core", d = net("a"), g = net("g"), s = net("s"), b = net("s"), **unit)
nmos("M2", "core", d = net("b"), g = net("g"), s = net("s"), b = net("s"), **unit)

intents([precise_match([part("M1"), part("M2")])])
