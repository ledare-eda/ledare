# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, precise.stk, whose two transistors
are a precise matched group, which asks for no unrelated conductors and the
same metal over its gates: two NMOS of one size, each with a drain of its
own, d1 and d2, and their gate and source shared, a symmetric pair about its
row's axis, `precise_match`, their sources tied to the bulk, leaving m4 and
m5 open. For testing a parent that routes over the pair on a layer that it
leaves open, and states its group by its members' paths (`over_precise`). It
has no layout code of its own."""

ports([inout("d1"), inout("d2"), inp("g"), ground("s")])

unit = dict(w = p().w, l = p().l, fingers = p().fingers)
for name, drain in (("M1", "d1"), ("M2", "d2")):
    nmos(name, "core", d = drain, g = "g", s = "s", b = "s", **unit)

intents([symmetric("M1", "M2"), precise_match(["M1", "M2"])])
