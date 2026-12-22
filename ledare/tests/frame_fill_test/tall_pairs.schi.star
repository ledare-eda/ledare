# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two differential pairs drawn top to bottom, M1 and M2 and, twice as wide,
M3 and M4, each pair's halves each other's images under the circuit's
symmetry, their gates on inp1 and inn1 and on inp2 and inn2, their drains on
outn1 and outp1 and on outn2 and outp2, their sources and bulks on vss, and
their parasitics mirrored: the frame fill fixture's two frames of different
heights, each mirrored about its own axis (heights.stk)."""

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

nmos("M1", "core", d = net("outn1"), g = net("inp1"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M2", "core", d = net("outp1"), g = net("inn1"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M3", "core", d = net("outn2"), g = net("inp2"), s = net("vss"), b = net("vss"), w = 60000, l = 1000, fingers = 8)
nmos("M4", "core", d = net("outp2"), g = net("inn2"), s = net("vss"), b = net("vss"), w = 60000, l = 1000, fingers = 8)

intents([symmetric(part("M1"), part("M2")), symmetric(part("M3"), part("M4")), parasitic_symmetry()])
