# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A differential pair drawn top to bottom, M1 and M2, each other's images
under the circuit's symmetry, their gates on inp and inn, their drains on
outp and outn, their sources and bulks on vss, and their parasitics
mirrored: the drawn two-PDK fixture for `mirror_y(columns = {op_c: on_c})`
(proposals/done/frame_fill.md, step 7)."""

ports([
    inp("inp"),
    inp("inn"),
    out("outp"),
    out("outn"),
    ground("vss"),
])

nmos("M1", "core", d = net("outp"), g = net("inp"), s = net("vss"), b = net("vss"), w = 80 * p().l, l = 4 * p().l, fingers = 8)
nmos("M2", "core", d = net("outn"), g = net("inn"), s = net("vss"), b = net("vss"), w = 80 * p().l, l = 4 * p().l, fingers = 8)

intents([symmetric(part("M1"), part("M2")), parasitic_symmetry()])
