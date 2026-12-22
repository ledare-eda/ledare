# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent illegally leaving `X1.yl` (`can_leave_open = False`) open via `no_connect()`."""

ports([inp("al"), out("yr"), supply("vdd"), ground("vss")])

instance("X1", child("split"), al = net("al"), yl = no_connect("open_yl"), yr = net("yr"), vdd = net("vdd"), vss = net("vss"))
