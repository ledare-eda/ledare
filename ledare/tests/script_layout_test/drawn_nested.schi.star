# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The block of drawn.schi.star drawn from a script whose subcells nest,
drawn_nested.stk.star (procedural_layouts.md, "Subcells"): drawn_cut's
subcell `pair`, placed mirrored by a second, `outer`, which the block's own
layout places, so that its build draws two levels of subcells, the block's
`subcell_depth`. Its circuit is drawn's, M1 and M2, so that the layouts
draw the same devices, two cuts deeper, its matched group asking for the
same metal over the pair's gates too, which the block's own layout states
though `pair` draws them. It has no layout code of its own."""

ports([inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")])

unit = dict(w = p().w, l = p().l, fingers = p().fingers)
nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), **unit)
nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), **unit)

intents([
    symmetric(part("M1"), part("M2")),
    minimal_match([part("M1"), part("M2")]),
    equal_metal_coverage([part("M1"), part("M2")]),
])
