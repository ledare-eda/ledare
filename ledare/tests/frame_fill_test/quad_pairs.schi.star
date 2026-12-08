# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two differential pairs of one size, M1 and M2 and M3 and M4, each pair's
halves each other's images under the circuit's symmetry, their gates on inp1
and inn1 and on inp2 and inn2, their drains on outn1 and outp1 and on outn2
and outp2, their sources and bulks on vss, and their parasitics mirrored; and a bias device of no pair, M5, its drain and
gate on bias. The frame fill fixture of a frame that relies on its subcell's
own axis height, the subcell the two pairs, one over the other, its own image
top to bottom (cells_axis.stk)."""

ports([
    inp("inp1"),
    inp("inn1"),
    inp("inp2"),
    inp("inn2"),
    out("outn1"),
    out("outp1"),
    out("outn2"),
    out("outp2"),
    inp("bias"),
    ground("vss"),
])

nmos("M1", "core", d = "outn1", g = "inp1", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M2", "core", d = "outp1", g = "inn1", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M3", "core", d = "outn2", g = "inp2", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M4", "core", d = "outp2", g = "inn2", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M5", "core", d = "bias", g = "bias", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)

intents([symmetric("M1", "M2"), symmetric("M3", "M4"), parasitic_symmetry()])
