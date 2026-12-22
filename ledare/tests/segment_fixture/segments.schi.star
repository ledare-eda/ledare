# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Three resistors whose terminals a are one net, link, drawn from a stick
diagram, segments.stk, whose route of link takes each of the routing's
shapes: a branch, bends, a change of layer and a dogleg. Each resistor is
6 um of poly_high, its terminal b a port of its own and its body vss."""

ports([inout("link"), ground("vss"), inout("b0"), inout("b1"), inout("b2")])

resistor("R0", "poly_high", a = net("link"), b = net("b0"), body = net("vss"), l = 6000)
resistor("R1", "poly_high", a = net("link"), b = net("b1"), body = net("vss"), l = 6000)
resistor("R2", "poly_high", a = net("link"), b = net("b2"), body = net("vss"), l = 6000)
