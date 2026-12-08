# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent placing two instances of `tc_leaf` (X1 unmirrored, X2 mirrored) plus
its own PMOS `MP_TOP` above X1 whose n-well is bridged to X1's n-well."""

ports([supply("vdd"), inout("d1"), inout("d2", edge = "right"), inout("d_top"), inp("g")])

instance("X1", child("leaf"), vdd = "vdd", d = "d1", g = "g")
instance("X2", child("leaf"), vdd = "vdd", d = "d2", g = "g")
pmos(
    "MP_TOP",
    "core",
    d = "d_top",
    g = "g",
    s = "vdd",
    b = "vdd",
    w = p().w,
    l = p().l,
    fingers = p().fingers,
)
