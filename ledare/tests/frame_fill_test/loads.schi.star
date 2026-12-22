# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A differential pair, M1 and M2, each other's images under the circuit's
symmetry, their gates on inp and inn, their drains on outn and outp, their
sources and bulks on vss, their parasitics mirrored; and two bias devices of
no pair and of two sizes, M5 of two fingers and M6 of four, each from its own
bias net, its drain and gate on it, to vss. The frame fill fixture whose bias
frame's axis a rail alone establishes, as its statement pairs none of its
devices' contacts, which stand at no mirror places (rail_axis.stk)."""

ports([
    inp("inp"),
    inp("inn"),
    out("outn"),
    out("outp"),
    inp("bias1"),
    inp("bias2"),
    ground("vss"),
])

nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M5", "core", d = net("bias1"), g = net("bias1"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 8)
nmos("M6", "core", d = net("bias2"), g = net("bias2"), s = net("vss"), b = net("vss"), w = 40000, l = 1000, fingers = 10)

intents([symmetric(part("M1"), part("M2")), parasitic_symmetry()])
