# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A matched group with two members in parallel: M1 and M2 on y, and M3 on z.
It asks for no unrelated conductors over its gates and for the same metal, so
that the block's own metal and a parent's keep off them."""

ports([inp("g"), inout("y"), inout("z"), ground("vss")])

for name, drain in (("M1", "y"), ("M2", "y"), ("M3", "z")):
    nmos(name, "core", d = drain, g = "g", s = "vss", b = "vss", w = 14 * p().l, l = p().l, fingers = 2)

_MEMBERS = ["M1", "M2", "M3"]

intents([
    minimal_match(_MEMBERS),
    no_unrelated_conductors(_MEMBERS),
    equal_metal_coverage(_MEMBERS),
])
