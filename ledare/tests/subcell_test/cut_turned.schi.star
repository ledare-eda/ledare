# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, cut_turned.stk, cut into three
subcells, two of them turned a quarter (stick_format.md, "Subcells"):
`ringed`, M1, of two fingers, in a guard ring of s whose lower side is its
tap rail, turned 90; `first`, M2, of one finger, above a tap rail of s,
turned 270; and `second`, M3, M2's like, upright. M2's and M3's sources are
on n, off their body, so that the source taps' check measures each against
its subcell's tap where its placement puts it. M2 and M3 are a matched
group, `minimal_match`, standing in two subcells, one of them turned a
quarter, so that M2's gate runs across where M3's runs up: the matching test
reads each where its placement puts it, and the group falls short of gate
direction, as it should. It has no layout code of its own."""

ports([inout("d"), inout("d1"), inout("d2"), inout("n"), inp("g"), ground("s")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = p().w, l = p().l, fingers = 2)
for name, drain in (("M2", "d1"), ("M3", "d2")):
    nmos(name, "core", d = net(drain), g = net("g"), s = net("n"), b = net("s"), w = p().w, l = p().l)

intents([minimal_match([part("M2"), part("M3")])])
