# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Symmetric capacitor-pair subcell beside an unpaired capacitor for subcell axis authoring tests."""

ports([
    inout("com"),
    out("outn"),
    out("outp"),
    inout("cb_a"),
    inout("cb_b"),
    ground("vss", no_connect = True),
])

capacitor("C1", "mim", a = "outn", b = "com", w = 5000, l = 5000)
capacitor("C2", "mim", a = "outp", b = "com", w = 5000, l = 5000)
capacitor("CB", "mim", a = "cb_a", b = "cb_b", w = 5000, l = 5000)

intents([symmetric("C1", "C2"), parasitic_symmetry()])
