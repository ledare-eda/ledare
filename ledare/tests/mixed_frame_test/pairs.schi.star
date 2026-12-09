# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A differential pair of gf180mcuD's 6 V devices (`thick_oxide`), MN1 and
MN2, and one of its 3.3 V devices (`core`), MN3 and MN4, each half the
other's image under the circuit's symmetry, their parasitics mirrored, in one
mirrored frame (fill_mirrored.stk)."""

ports([
    inp("inp1"),
    inp("inn1"),
    inp("inp2"),
    inp("inn2"),
    out("outn1"),
    out("outp1"),
    out("outn2"),
    out("outp2"),
    ground("vss"),
])

nmos("MN1", "thick_oxide", d = "outn1", g = "inp1", s = "vss", b = "vss", w = 150000, l = 1000, fingers = 30)
nmos("MN2", "thick_oxide", d = "outp1", g = "inn1", s = "vss", b = "vss", w = 150000, l = 1000, fingers = 30)
nmos("MN3", "core", d = "outn2", g = "inp2", s = "vss", b = "vss", w = 150000, l = 280, fingers = 30)
nmos("MN4", "core", d = "outp2", g = "inn2", s = "vss", b = "vss", w = 150000, l = 280, fingers = 30)
intents([symmetric("MN1", "MN2"), symmetric("MN3", "MN4"), parasitic_symmetry()])
