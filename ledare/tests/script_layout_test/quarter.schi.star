# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block of one transistor drawn from a script whose subcell is turned a
quarter, quarter.stk.star (procedural_layouts.md, "Subcells"): M1 over its
tap, drawn apart as the subcell `one`, which the block's own layout places
alone in a row of cells, turned 90, passing its pins through as the
block's. It draws no pair, so its subcell may turn a quarter. Its size is
drawn's transistors'. It has no layout code of its own."""

ports([inp("g"), inout("d"), ground("vss")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("vss"), b = net("vss"), w = p().w, l = p().l, fingers = p().fingers)
