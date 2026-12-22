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

nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M5", "core", d = net("bias"), g = net("bias"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)

nmos("L1", "core", d = net("outn"), g = net("vss"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("R1", "core", d = net("vss"), g = net("inp"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("L2", "core", d = net("outp"), g = net("vss"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("R2", "core", d = net("vss"), g = net("inn"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)

intents([
    symmetric(part("M1"), part("M2")),
    symmetric(part("L1"), part("L2")),
    symmetric(part("R1"), part("R2")),
    parasitic_symmetry(),
])
