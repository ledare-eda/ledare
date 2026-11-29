# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A matched group of a capacitor and a child's instance, and a net sensitive that is a supply: validation's problems, at no place."""

ports([inout("a"), inout("b"), supply("vdd"), ground("vss")])

capacitor("C1", "mim", a = "a", b = "b", w = 6000, l = 6000)
capacitor("C2", "mim", a = "a", b = "vdd", w = 6000, l = 6000)
instance("XL", child("left"), a = "a", b = "b", vss = "vss")

intents([
    minimal_match(["C1", "XL"]),
    sensitive("vdd"),
])
