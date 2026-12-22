# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A mirror's outputs of unequal finger counts, a matched group with two
members in parallel: M1 and M2 on y, of two and four fingers, and M3, of six,
on z. It asks for the same drops and for the same coupling per finger."""

ports([inp("g"), inout("y"), inout("z"), ground("vss")])

for name, drain, fingers in (("M1", "y", 2), ("M2", "y", 4), ("M3", "z", 6)):
    nmos(name, "core", d = net(drain), g = net("g"), s = net("vss"), b = net("vss"), w = 7 * fingers * p().l, l = p().l, fingers = fingers)

_MEMBERS = [part("M1"), part("M2"), part("M3")]

intents([
    minimal_match(_MEMBERS),
    wiring_drop_match(_MEMBERS),
    equal_coupling_per_unit(_MEMBERS),
])
