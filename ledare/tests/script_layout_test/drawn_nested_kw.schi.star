# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The block of drawn.schi.star drawn from a nested procedural layout whose
inner subcell takes keyword arguments (drawn_nested_kw.stk.star), placing
`subcell(pair, side = "left")` inside `outer` two levels deep."""

ports([inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")])

unit = dict(w = p().w, l = p().l, fingers = p().fingers)
nmos("M1", "core", d = "outn", g = "inp", s = "vss", b = "vss", **unit)
nmos("M2", "core", d = "outp", g = "inn", s = "vss", b = "vss", **unit)

intents([
    symmetric("M1", "M2"),
    minimal_match(["M1", "M2"]),
    equal_metal_coverage(["M1", "M2"]),
])
