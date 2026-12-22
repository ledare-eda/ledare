# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two dual-axis symmetric quads, M1+M2 over M3+M4 and M5+M6 over M7+M8,
plus a bias device M9 on bias and vss. Used to test aligning two subcells
of different heights at their horizontal axes via `align_axes` and procedural
`align` beside an unmirrored bias frame (proposals/done/frame_fill.md, step 11)."""

ports([
    inp("inp1"),
    inp("inn1"),
    inp("inp2"),
    inp("inn2"),
    out("outn1"),
    out("outp1"),
    out("outn2"),
    out("outp2"),
    inp("inp3"),
    inp("inn3"),
    inp("inp4"),
    inp("inn4"),
    out("outn3"),
    out("outp3"),
    out("outn4"),
    out("outp4"),
    inp("bias"),
    ground("vss"),
])

nmos("M1", "core", d = net("outn1"), g = net("inp1"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M2", "core", d = net("outp1"), g = net("inn1"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M3", "core", d = net("outn2"), g = net("inp2"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M4", "core", d = net("outp2"), g = net("inn2"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M5", "core", d = net("outn3"), g = net("inp3"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M6", "core", d = net("outp3"), g = net("inn3"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M7", "core", d = net("outn4"), g = net("inp4"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M8", "core", d = net("outp4"), g = net("inn4"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M9", "core", d = net("bias"), g = net("bias"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)

intents([
    symmetric(part("M1"), part("M2")),
    symmetric(part("M3"), part("M4")),
    symmetric(part("M5"), part("M6")),
    symmetric(part("M7"), part("M8")),
    parasitic_symmetry(),
])
