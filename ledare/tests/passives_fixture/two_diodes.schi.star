# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two diodes on g, each a block of its own: a parent's tracks join the
children's diodes, which LVS finds and the extraction names. Its layout is its
stick diagram, two_diodes.stk."""

ports([inout("g"), ground("vss")])

instance("X1", child("first"), g = net("g"), vss = net("vss"))
instance("X2", child("second"), g = net("g"), vss = net("vss"))
