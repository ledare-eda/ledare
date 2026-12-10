# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An NMOS pair M1/M2 on vss beside a taller PMOS pair M3/M4 on vdd driving
shared differential outputs outn and outp, each mirrored top to bottom about a
substrate/well tie of a different net. Used to test `align_axes` aligning
different-net axis rails without a strap and mirrored differential signal
wiring between frames with `mirror_y(columns = {...})` (proposals/done/frame_fill.md,
step 11)."""

ports([
    inp("inp1"),
    inp("inn1"),
    inp("inp2"),
    inp("inn2"),
    out("outn"),
    out("outp"),
    supply("vdd"),
    ground("vss"),
])

nmos("M1", "core", d = "outn", g = "inp1", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M2", "core", d = "outp", g = "inn1", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)
pmos("M3", "core", d = "outn", g = "inp2", s = "vdd", b = "vdd", w = 60000, l = 1000, fingers = 8)
pmos("M4", "core", d = "outp", g = "inn2", s = "vdd", b = "vdd", w = 60000, l = 1000, fingers = 8)

intents([symmetric("M1", "M2"), symmetric("M3", "M4"), parasitic_symmetry()])
