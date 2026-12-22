# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two RCs in a chain, X1's b driving X2's a through n, each a block: a
parent's tracks over blocks with capacitors. Its layout is its stick diagram,
two_rc.stk."""

ports([inout("a"), inout("y"), ground("vss")])

instance("X1", child("first"), a = net("a"), b = net("n"), vss = net("vss"))
instance("X2", child("second"), a = net("n"), b = net("y"), vss = net("vss"))
