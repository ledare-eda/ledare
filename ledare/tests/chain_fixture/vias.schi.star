# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The schematic of the shared fixture's via stacks: a stage placed by a
parent, which joins its ports by stacks of vias up to m5. Its layout is its
stick diagram, vias.stk: the stage's ground rail continued on m1 out beside
it to a stack up to an m5 column, its output's pin continued on m3 up above
it to a stack up to an m5 wire, and its input's pin passed through."""

ports([inp("a"), out("y"), ground("vss")])

instance("X1", child("stage"), a = net("a"), y = net("y"), vss = net("vss"))
