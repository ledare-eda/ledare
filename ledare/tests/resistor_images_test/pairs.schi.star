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

resistor("R1", "poly_high", a = net("com1"), b = net("outn1"), body = net("vss"), l = 5000)
resistor("R2", "poly_high", a = net("com1"), b = net("outp1"), body = net("vss"), l = 5000)
resistor("R3", "poly_high", a = net("com2"), b = net("outn2"), body = net("vss"), l = 5000)
resistor("R4", "poly_high", a = net("com2"), b = net("outp2"), body = net("vss"), l = 5000)

intents([
    symmetric(part("R1"), part("R2")),
    symmetric(part("R3"), part("R4")),
    parasitic_symmetry(),
])
