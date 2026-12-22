# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, cut_turned_passives.stk, whose
passives stand in subcells turned a quarter (stick_format.md, "Subcells"):
`upper`, mirrored and turned 90, draws C1, from out1 to the ground,
upright in its own frame, so that it stands turned a quarter and mirrored
in the block, and R1, from out1 to in1, turned 180 in its own row, its a at
the bottom, so that its turn and its subcell's compose too; and `wrap`, turned
270, places `capped`, which draws C2, from in2 to out2, turned 90 in its own
row, so that it stands upright in the block, the two turns composed. Its
capacitors' width and length are unlike, so that Magic reads C1's swapped and
C2's not: LVS's reference states them so and the extraction gives each its own
back (layout/devices/turned.rs). The two subcells share no net, so the block passes
their pins through. It has no layout code of its own."""

ports([inout("in1"), inout("out1"), inout("in2"), inout("out2"), ground("vss")])

resistor("R1", "poly_high", a = net("out1"), b = net("in1"), body = net("vss"), l = p().r_length)
capacitor("C1", "mim", a = net("out1"), b = net("vss"), w = p().c_width, l = p().c_length)
capacitor("C2", "mim", a = net("in2"), b = net("out2"), w = p().c_width, l = p().c_length)
