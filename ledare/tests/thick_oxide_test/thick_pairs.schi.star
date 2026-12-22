# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Three differential pairs, two of gf180mcuD's 6 V devices
(`thick_oxide`), MN1 and MN2 and MN3 and MN4, and one of its 3.3 V devices
(`core`), MN5 and MN6, each pair's halves each other's images under the
circuit's symmetry, their parasitics mirrored: each pair in a frame of its
own about its own axis, each 6 V pair under a band of its own
(fill_frames.stk)."""

ports([
    inp("inp1"),
    inp("inn1"),
    inp("inp2"),
    inp("inn2"),
    inp("inp3"),
    inp("inn3"),
    out("outn1"),
    out("outp1"),
    out("outn2"),
    out("outp2"),
    out("outn3"),
    out("outp3"),
    ground("vss"),
])

nmos("MN1", "thick_oxide", d = net("outn1"), g = net("inp1"), s = net("vss"), b = net("vss"), w = 150000, l = 1000, fingers = 30)
nmos("MN2", "thick_oxide", d = net("outp1"), g = net("inn1"), s = net("vss"), b = net("vss"), w = 150000, l = 1000, fingers = 30)
nmos("MN3", "thick_oxide", d = net("outn2"), g = net("inp2"), s = net("vss"), b = net("vss"), w = 120000, l = 1000, fingers = 24)
nmos("MN4", "thick_oxide", d = net("outp2"), g = net("inn2"), s = net("vss"), b = net("vss"), w = 120000, l = 1000, fingers = 24)
nmos("MN5", "core", d = net("outn3"), g = net("inp3"), s = net("vss"), b = net("vss"), w = 275000, l = 280, fingers = 55)
nmos("MN6", "core", d = net("outp3"), g = net("inn3"), s = net("vss"), b = net("vss"), w = 275000, l = 280, fingers = 55)

intents([symmetric(part("MN1"), part("MN2")), symmetric(part("MN3"), part("MN4")), symmetric(part("MN5"), part("MN6")), parasitic_symmetry()])
