# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An NMOS of gf180mcuD's 6 V devices (`thick_oxide`), MN1, its source on
s1, off its body, and a PMOS of its 3.3 V ones (`core`), MP2, each at its
class's least length: one device of each class, each in a cell or a frame
of its own, beside each other (cells_beside.stk, child_seam.stk)."""

ports([
    inp("a1"),
    inp("a2"),
    inout("s1"),
    out("y1"),
    out("y2"),
    supply("vdd"),
    ground("vss"),
])

nmos("MN1", "thick_oxide", d = net("y1"), g = net("a1"), s = net("s1"), b = net("vss"), w = 1000, l = 700)
pmos("MP2", "core", d = net("y2"), g = net("a2"), s = net("vdd"), b = net("vdd"), w = 2000, l = 280)
