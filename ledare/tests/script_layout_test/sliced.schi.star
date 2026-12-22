# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block of three transistors drawn from a script whose subcells are calls
of functions with arguments, sliced.stk.star (procedural_layouts.md,
"Subcells"): `slice(i)`, placed three times by the block's own layout, the
middle one mirrored, each placing `unit(i)`, which draws Mi over its tap, so
that its build draws two levels of subcells, three calls at each, the
block's `subcell_depth`. Each transistor has its own gate and drain, its
source and body the ground. Its size is drawn's transistors'. It has no
layout code of its own."""

ports(
    [inp("g%d" % i) for i in range(3)] +
    [inout("d%d" % i) for i in range(3)] +
    [ground("vss")],
)

unit = dict(w = p().w, l = p().l, fingers = p().fingers)
for i in range(3):
    nmos("M%d" % i, "core", d = net("d%d" % i), g = net("g%d" % i), s = net("vss"), b = net("vss"), **unit)
