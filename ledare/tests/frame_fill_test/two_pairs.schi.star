# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two differential pairs, MN1 and MN2 and MN3 and MN4, each pair's halves
each other's images under the circuit's symmetry, their gates on inp1 and
inn1 and on inp2 and inn2, their drains on outn1 and outp1 and on outn2 and
outp2, their sources and
bulks on vss, and their parasitics mirrored: the frame fill fixtures' pairs
side by side, each in a frame of its own about its own axis
(pairs_beside.stk)."""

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

nmos("MN1", "core", d = net("outn1"), g = net("inp1"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("MN2", "core", d = net("outp1"), g = net("inn1"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("MN3", "core", d = net("outn2"), g = net("inp2"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("MN4", "core", d = net("outp2"), g = net("inn2"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)

intents([symmetric(part("MN1"), part("MN2")), symmetric(part("MN3"), part("MN4")), parasitic_symmetry()])
