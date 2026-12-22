# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block of three transistors and an instance of drawn's, drawn from a
script whose subcells stand side by side in one row of cells beside the
instance, sliced_row.stk.star (procedural_layouts.md, "Subcells"):
`slice(i)`, as sliced.stk.star's, placed three times, the middle one
mirrored, and X3, the block drawn from its own script, which the build
fills in from its target. Each transistor has its own gate and drain, its
source and body the ground; X3's nets are the block's ports. Its
transistors' size is X3's. It has no layout code of its own."""

ports(
    [inp("g%d" % i) for i in range(3)] +
    [inout("d%d" % i) for i in range(3)] +
    [inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")],
)

unit = dict(w = p().drawn.w, l = p().drawn.l, fingers = p().drawn.fingers)
for i in range(3):
    nmos("M%d" % i, "core", d = net("d%d" % i), g = net("g%d" % i), s = net("vss"), b = net("vss"), **unit)

instance("X3", child("drawn"), inp = net("inp"), inn = net("inn"), outp = net("outp"), outn = net("outn"), vss = net("vss"))
