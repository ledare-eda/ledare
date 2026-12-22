# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symmetric pair of capacitors on a symmetric pair of transistors, as
capacitor_pairs_test's pairs.schi.star draws it: two
NMOS of one size, M1 and M2, gates inp and inn, drains outn and outp, their
sources and bulks vss, and a MIM capacitor 5 um square on each drain to vss,
C1 on outn and C2 on outp, both pairs symmetric and their parasitics
mirrored. Its layouts draw the capacitors in rows that a symmetry statement
of their frame makes each other's images (decisions/rows.md, "A row's axis
mirrors the schematic's pairs.")."""

ports([inp("inp"), inp("inn"), out("outp"), out("outn"), ground("vss")])

nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2)
nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2)
capacitor("C1", "mim", a = net("outn"), b = net("vss"), w = 5000, l = 5000)
capacitor("C2", "mim", a = net("outp"), b = net("vss"), w = 5000, l = 5000)

intents([symmetric(part("M1"), part("M2")), symmetric(part("C1"), part("C2")), parasitic_symmetry()])
