# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two symmetric pairs of 1,005 nm wide gf180mcuD poly_high resistors from vss
to differential outputs: R1/R2 (laid across 90/270 under half_turn) and R3/R4
(upright 0/180 under half_turn), exercising off-midpoint cut-array grid snapping
on paired resistor rows."""

ports([
    out("outn1"),
    out("outp1"),
    out("outn2"),
    out("outp2"),
    ground("vss"),
])

resistor("R1", "poly_high", a = "vss", b = "outn1", body = "vss", w = 1005, l = 5000)
resistor("R2", "poly_high", a = "vss", b = "outp1", body = "vss", w = 1005, l = 5000)
resistor("R3", "poly_high", a = "vss", b = "outn2", body = "vss", w = 1005, l = 5000)
resistor("R4", "poly_high", a = "vss", b = "outp2", body = "vss", w = 1005, l = 5000)

intents([
    symmetric("R1", "R2"),
    symmetric("R3", "R4"),
    parasitic_symmetry(),
])
