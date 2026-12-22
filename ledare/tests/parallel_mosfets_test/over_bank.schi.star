# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A parent of `bank`, X1, whose pins it passes through, with two nets of its
own, a and n, that cross it (over_bank.stk)."""

ports([
    inp("g"),
    inout("y"),
    inout("z"),
    ground("vss"),
    inout("a", no_connect = True),
    inout("n", no_connect = True),
])

instance("X1", child("bank"), g = net("g"), y = net("y"), z = net("z"), vss = net("vss"))
