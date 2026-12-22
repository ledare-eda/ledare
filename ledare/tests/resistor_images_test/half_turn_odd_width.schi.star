# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two symmetric pairs of 1,005 nm wide gf180mcuD poly_high resistors from vss
to differential outputs: R1+R2 (laid across 90/270 under half_turn) and R3+R4
(upright 0/180 under half_turn), exercising off-midpoint cut-array grid snapping
on paired resistor rows."""

ports([
    out("outn1"),
    out("outp1"),
    out("outn2"),
    out("outp2"),
    ground("vss"),
])

resistor("R1", "poly_high", a = net("vss"), b = net("outn1"), body = net("vss"), w = 1005, l = 5000)
resistor("R2", "poly_high", a = net("vss"), b = net("outp1"), body = net("vss"), w = 1005, l = 5000)
resistor("R3", "poly_high", a = net("vss"), b = net("outn2"), body = net("vss"), w = 1005, l = 5000)
resistor("R4", "poly_high", a = net("vss"), b = net("outp2"), body = net("vss"), w = 1005, l = 5000)

intents([
    symmetric(part("R1"), part("R2")),
    symmetric(part("R3"), part("R4")),
    parasitic_symmetry(),
])
