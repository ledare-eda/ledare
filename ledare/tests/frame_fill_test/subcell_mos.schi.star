# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symmetric differential pair M1 and M2 of one size, gates inp and inn,
drains outn and outp, sources and bulks on vss, with parasitic symmetry; and
an unpaired bias device M5, drain and gate on bias. The Step 9 frame fill
fixture draws M1 and M2 in a mirror_y-only subcell (no `|`) beside M5's
unmirrored bias frame (`subcell_mirror_y_mos.stk`)."""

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

intents([symmetric(part("M1"), part("M2")), parasitic_symmetry()])
