# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, matched.stk, whose two transistors
are a matched group: two NMOS of one size, each with a drain of its own,
d1 and d2, and their gate and source shared, a symmetric pair about its
row's axis, `minimal_match`, their sources tied to the bulk. For
testing that a parent that places it turned a quarter reads its group where
its placement puts it, its gates running across (`turned_checks`). It has no
layout code of its own."""

ports([inout("d1"), inout("d2"), inp("g"), ground("s")])

unit = dict(w = p().w, l = p().l, fingers = p().fingers)
for name, drain in (("M1", "d1"), ("M2", "d2")):
    nmos(name, "core", d = net(drain), g = net("g"), s = net("s"), b = net("s"), **unit)

intents([symmetric(part("M1"), part("M2")), minimal_match([part("M1"), part("M2")])])
