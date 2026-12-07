# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two symmetric pairs of poly_high resistors on body vss: R1 and R2 sharing
com1 to outn1/outp1, and R3 and R4 sharing com2 to outn2/outp2, with mirrored
parasitics. Sharing com1 and com2 pins each resistor's orientation uniquely."""

ports([
    inout("com1"),
    inout("com2"),
    out("outn1"),
    out("outp1"),
    out("outn2"),
    out("outp2"),
    ground("vss"),
])

resistor("R1", "poly_high", a = "com1", b = "outn1", body = "vss", l = 5000)
resistor("R2", "poly_high", a = "com1", b = "outp1", body = "vss", l = 5000)
resistor("R3", "poly_high", a = "com2", b = "outn2", body = "vss", l = 5000)
resistor("R4", "poly_high", a = "com2", b = "outp2", body = "vss", l = 5000)

intents([
    symmetric("R1", "R2"),
    symmetric("R3", "R4"),
    parasitic_symmetry(),
])
