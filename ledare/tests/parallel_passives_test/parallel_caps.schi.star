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

instance("X1", child("first"), top = "top", b0 = "b0", b1 = "b1", vss = "vss")
instance("X2", child("second"), top = "top", b0 = "b0", b1 = "b1", vss = "vss")

intents([symmetric("X1", "X2")])
