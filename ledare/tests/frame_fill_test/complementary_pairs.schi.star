# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An NMOS pair M1/M2 on vss beside a taller PMOS pair M3/M4 on vdd, each
mirrored top to bottom about a substrate/well tie of a different net.
Used to test `align_axes` aligning different-net axis rails without a strap
(proposals/frame_fill.md, step 11)."""

ports([
    inp("inp1"),
    inp("inn1"),
    out("outn1"),
    out("outp1"),
    inp("inp2"),
    inp("inn2"),
    out("outn2"),
    out("outp2"),
    supply("vdd"),
    ground("vss"),
])

nmos("M1", "core", d = "outn1", g = "inp1", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M2", "core", d = "outp1", g = "inn1", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
pmos("M3", "core", d = "outn2", g = "inp2", s = "vdd", b = "vdd", w = 60000, l = 1000, fingers = 8)
pmos("M4", "core", d = "outp2", g = "inn2", s = "vdd", b = "vdd", w = 60000, l = 1000, fingers = 8)

intents([symmetric("M1", "M2"), symmetric("M3", "M4"), parasitic_symmetry()])
