# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A resistor of a class that neither PDK has, its call over several lines."""

ports([inout("a"), inout("b"), ground("vss")])

resistor(
    "R1",
    "poly_hi",
    a = net("a"),
    b = net("b"),
    body = net("vss"),
    l = 4000,
)
