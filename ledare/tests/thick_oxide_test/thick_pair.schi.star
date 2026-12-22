# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A differential pair of gf180mcuD's 6 V devices (`thick_oxide`), MN1 and
MN2, each the other's image under the circuit's symmetry, their parasitics
mirrored, and an NMOS of its 3.3 V devices (`core`), MN3, which has no image:
a mirrored block whose pair stands under a Dualgate band and whose core
device stands beside it (fill_mirrored.stk)."""

ports([inp("inp1"), inp("inn1"), inp("a3"), out("outn1"), out("outp1"), out("y3"), ground("vss")])

nmos("MN1", "thick_oxide", d = net("outn1"), g = net("inp1"), s = net("vss"), b = net("vss"), w = 150000, l = 1000, fingers = 30)
nmos("MN2", "thick_oxide", d = net("outp1"), g = net("inn1"), s = net("vss"), b = net("vss"), w = 150000, l = 1000, fingers = 30)
nmos("MN3", "core", d = net("y3"), g = net("a3"), s = net("vss"), b = net("vss"), w = 400000, l = 280, fingers = 80)

intents([symmetric(part("MN1"), part("MN2")), parasitic_symmetry()])
