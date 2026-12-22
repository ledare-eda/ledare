# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The block of drawn.schi.star drawn from a nested procedural layout whose
inner subcell takes keyword arguments (drawn_nested_kw.stk.star), placing
`subcell(pair, side = "left")` inside `outer` two levels deep."""

ports([inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")])

unit = dict(w = p().w, l = p().l, fingers = p().fingers)
nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), **unit)
nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), **unit)

intents([
    symmetric(part("M1"), part("M2")),
    minimal_match([part("M1"), part("M2")]),
    equal_metal_coverage([part("M1"), part("M2")]),
])
