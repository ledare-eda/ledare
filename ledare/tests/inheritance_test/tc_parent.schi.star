# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent placing two instances of `tc_leaf` (X1 unmirrored, X2 mirrored) plus
its own PMOS `MP_TOP` above X1 whose n-well is bridged to X1's n-well."""

ports([supply("vdd"), inout("d1"), inout("d2"), inout("d_top"), inp("g")])

instance("X1", child("leaf"), vdd = net("vdd"), d = net("d1"), g = net("g"))
instance("X2", child("leaf"), vdd = net("vdd"), d = net("d2"), g = net("g"))
pmos(
    "MP_TOP",
    "core",
    d = net("d_top"),
    g = net("g"),
    s = net("vdd"),
    b = net("vdd"),
    w = p().w,
    l = p().l,
    fingers = p().fingers,
)
