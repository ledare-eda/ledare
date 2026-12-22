# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A leaf block of two matched MIM capacitors, C0 and C1, sharing `top` with
bottom plates `b0` and `b1`, and a substrate tie on `vss` (`no_connect`)."""

ports([
    inout("top"),
    inout("b0"),
    inout("b1"),
    ground("vss", no_connect = True),
])

capacitor("C0", "mim", a = net("top"), b = net("b0"), w = p().size, l = p().size)
capacitor("C1", "mim", a = net("top"), b = net("b1"), w = p().size, l = p().size)

intents([minimal_match([part("C0"), part("C1")])])
