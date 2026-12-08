# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""sky130A leaf for routing_over_resistors inheritance: a poly_high resistor R1
plus a small NMOS M1 whose drain net `sig` crosses R1's body on m3 via
`rr_leaf_edit`."""

ports([inout("a"), inout("b"), inout("sig"), ground("vss")])

resistor("R1", "poly_high", a = "a", b = "b", body = "vss", l = 5000)
nmos("M1", "core", d = "sig", g = "a", s = "vss", b = "vss", w = p().w, l = p().l, fingers = 1)
