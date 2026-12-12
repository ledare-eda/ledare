# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Symmetric differential pairs M1+M2, L1+L2, R1+R2 of equal size plus bias M5
for `subcell_mirror_y_equivalent_diffusion.stk`: `L1 . M1 . R1` over `L2 M2 R2`
produces identical reflected MOSFET geometry on both PDKs despite differing
syntactic diffusion marks (`.` vs space), so placed-geometry verification
accepts the subcell."""

ports([
    inp("inp"),
    inp("inn"),
    out("outn"),
    out("outp"),
    inp("bias"),
    ground("vss"),
])

nmos("M1", "core", d = "outn", g = "inp", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M2", "core", d = "outp", g = "inn", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M5", "core", d = "bias", g = "bias", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)

nmos("L1", "core", d = "outn", g = "vss", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("R1", "core", d = "vss", g = "inp", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("L2", "core", d = "outp", g = "vss", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("R2", "core", d = "vss", g = "inn", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)

intents([
    symmetric("M1", "M2"),
    symmetric("L1", "L2"),
    symmetric("R1", "R2"),
    parasitic_symmetry(),
])
