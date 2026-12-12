# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symmetric pair of NMOS transistors M1+M2 on vss beside three MIM
capacitors: symmetric pair C1+C2 straddling a self-image capacitor C3 on the
axis (proposals/done/frame_fill.md, step 11)."""

ports([
    inp("inp"),
    inp("inn"),
    out("outp"),
    out("outn"),
    out("mid"),
    ground("vss"),
])

nmos("M1", "core", d = "outn", g = "inp", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M2", "core", d = "outp", g = "inn", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
capacitor("C1", "mim", a = "outn", b = "vss", w = 5000, l = 5000)
capacitor("C2", "mim", a = "outp", b = "vss", w = 5000, l = 5000)
capacitor("C3", "mim", a = "mid", b = "vss", w = 5000, l = 5000)

intents([symmetric("M1", "M2"), symmetric("C1", "C2"), parasitic_symmetry()])
