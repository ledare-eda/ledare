# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two leaf blocks whose MIM capacitors the parent's nets join in parallel:
X1/C0 and X2/C0 on (top, b0), and X1/C1 and X2/C1 on (top, b1)."""

ports([
    inout("top"),
    inout("b0"),
    inout("b1"),
    ground("vss"),
])

instance("X1", child("first"), top = net("top"), b0 = net("b0"), b1 = net("b1"), vss = net("vss"))
instance("X2", child("second"), top = net("top"), b0 = net("b0"), b1 = net("b1"), vss = net("vss"))

intents([symmetric(part("X1"), part("X2"))])
