# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The block of drawn.schi.star drawn from a script with a subcell turned,
drawn_turned.stk.star (procedural_layouts.md, "Subcells"): its pair, the
construction of drawn.stk.star, drawn apart as the subcell `pair`, which the
block's own layout places alone in a row of cells, turned a half, passing
each of its pins through as the block's. Its circuit is drawn's, M1 and M2,
so that the two layouts draw the same devices, one cut deeper. It has no
layout code of its own."""

ports([inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")])

unit = dict(w = p().w, l = p().l, fingers = p().fingers)
nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), **unit)
nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), **unit)

intents([symmetric(part("M1"), part("M2")), minimal_match([part("M1"), part("M2")])])
