# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A differential pair of gf180mcuD's 6 V devices (`thick_oxide`), MN1 and
MN2, each the other's image under the circuit's symmetry, their parasitics
mirrored: a mirrored block under one Dualgate band (fill_mirrored.stk)."""

ports([inp("inp1"), inp("inn1"), out("outn1"), out("outp1"), ground("vss")])

nmos("MN1", "thick_oxide", d = "outn1", g = "inp1", s = "vss", b = "vss", w = 240000, l = 1000, fingers = 48)
nmos("MN2", "thick_oxide", d = "outp1", g = "inn1", s = "vss", b = "vss", w = 240000, l = 1000, fingers = 48)

intents([symmetric("MN1", "MN2"), parasitic_symmetry()])
