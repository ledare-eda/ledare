# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Capacitors of 3 by 3 µm, which sky130A's class takes and gf180mcuD's refuses, each made in a function of the script's."""

ports([inout("top"), inout("bottom")])

def unit(k):
    capacitor("C%d" % k, "mim", a = net("top"), b = net("bottom"), w = 3000, l = 3000)

def bank(n):
    """`n` units in parallel."""
    for k in range(n):
        unit(k)

bank(2)
