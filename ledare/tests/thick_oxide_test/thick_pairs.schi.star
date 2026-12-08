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

nmos("MN1", "thick_oxide", d = "outn1", g = "inp1", s = "vss", b = "vss", w = 150000, l = 1000, fingers = 30)
nmos("MN2", "thick_oxide", d = "outp1", g = "inn1", s = "vss", b = "vss", w = 150000, l = 1000, fingers = 30)
nmos("MN3", "thick_oxide", d = "outn2", g = "inp2", s = "vss", b = "vss", w = 120000, l = 1000, fingers = 24)
nmos("MN4", "thick_oxide", d = "outp2", g = "inn2", s = "vss", b = "vss", w = 120000, l = 1000, fingers = 24)
nmos("MN5", "core", d = "outn3", g = "inp3", s = "vss", b = "vss", w = 275000, l = 280, fingers = 55)
nmos("MN6", "core", d = "outp3", g = "inn3", s = "vss", b = "vss", w = 275000, l = 280, fingers = 55)

intents([symmetric("MN1", "MN2"), symmetric("MN3", "MN4"), symmetric("MN5", "MN6"), parasitic_symmetry()])
