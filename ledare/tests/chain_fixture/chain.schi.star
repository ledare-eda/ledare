# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The schematic of Ledare's shared chain fixture: two stages, X1 driving
X2 through mid, each placed at the parameters of its target. Its layout is
its stick diagram, chain.stk: a row of the two stages' cells, the second
mirrored, its ground their rails continued on m1, and its other nets
tracks on m4 over them, mid's where X1's output's pin and X2's input's
overlap."""

ports([inp("a"), out("y"), ground("vss")])

instance("X1", child("first"), a = net("a"), y = net("mid"), vss = net("vss"))
instance("X2", child("second"), a = net("mid"), y = net("y"), vss = net("vss"))
