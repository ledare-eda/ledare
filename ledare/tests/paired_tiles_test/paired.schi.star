# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symmetric pair of MIM capacitors, C1 and C2, of two units each, their top
plates on `top` and their bottom plates on `bn` and `bp`, with `vss` for the
substrate tie (`no_connect`), declaring `symmetric(part("C1"), part("C2"))` and
`parasitic_symmetry()`. Its layout, paired.stk.star, draws the pair in two
tiles, each a subcell that draws one unit of each about its axis (parallel
passives, step 3b)."""

ports([inout("top"), inout("bn"), inout("bp"), ground("vss", no_connect = True)])

unit = dict(l = p().unit_length, w = p().unit_width)
capacitor("C1", "mim", a = net("top"), b = net("bn"), multiplier = 2, **unit)
capacitor("C2", "mim", a = net("top"), b = net("bp"), multiplier = 2, **unit)

intents([symmetric(part("C1"), part("C2")), parasitic_symmetry()])
