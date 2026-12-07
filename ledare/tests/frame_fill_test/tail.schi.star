# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A differential pair on its tail: M1 and M2, each other's images under the
circuit's symmetry, their gates on inp and inn, their drains on outn and outp,
their sources on tail and their bulks on vss; and the tail M0, of no pair,
from tail to vss, its gate on bias; their parasitics mirrored. The frame fill
fixture whose tail's frame states its wiring mirrored though it holds no pair
of devices (wiring_mirrored.stk)."""

ports([
    inp("inp"),
    inp("inn"),
    out("outn"),
    out("outp"),
    inp("bias"),
    ground("vss"),
])

nmos("M1", "core", d = "outn", g = "inp", s = "tail", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M2", "core", d = "outp", g = "inn", s = "tail", b = "vss", w = 40000, l = 1000, fingers = 8)
nmos("M0", "core", d = "tail", g = "bias", s = "vss", b = "vss", w = 40000, l = 1000, fingers = 8)

intents([symmetric("M1", "M2"), parasitic_symmetry()])
