# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symmetric pair of poly_high resistors R1 (com..outn) and R2 (com..outp)
on body vss, beside an unpaired MIM capacitor CB (cb_a..cb_b) for an unmirrored
neighbour frame. Each resistor has 8 parallel 10 um strips so the mirrored
subcell's strip holds mirrored fill on both sky130A and gf180mcuD
(`subcell_mirror_y_res.stk`)."""

ports([
    inout("com"),
    out("outn"),
    out("outp"),
    ground("vss"),
    inout("cb_a"),
    inout("cb_b"),
])

resistor("R1", "poly_high", a = net("com"), b = net("outn"), body = net("vss"), l = 10000, multiplier = 8)
resistor("R2", "poly_high", a = net("com"), b = net("outp"), body = net("vss"), l = 10000, multiplier = 8)
capacitor("CB", "mim", a = net("cb_a"), b = net("cb_b"), w = 5000, l = 5000)

intents([symmetric(part("R1"), part("R2")), parasitic_symmetry()])
