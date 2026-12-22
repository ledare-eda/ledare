# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block of one N+ diode drawn from a script, diode_row.stk.star
(procedural_layouts.md, "The rows"): D0, 1 um square, from vss, the
substrate, to bias, a row of a diode of its own, its contact on bias
landed up to m3 and taken to the cell's top edge, and its tap's rail, its
anode's, its body, each the block's pin. It has no layout code of its
own; its parameters are drawn's, which it reads none of."""

ports([inout("bias"), ground("vss")])

diode("D0", "ndiode", a = net("vss"), c = net("bias"), w = 1000, l = 1000)
