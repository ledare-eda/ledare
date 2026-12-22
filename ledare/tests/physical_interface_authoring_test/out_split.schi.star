# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Cascaded dual-output stage whose `yl` net loads only `XL.y:left` locally while
forwarding both `left` and `right` under `all_of`, deriving `yl.can_leave_open = False`."""

ports([inp("al"), out("yl"), out("yr"), supply("vdd"), ground("vss")])

instance("XL", child("buf"), a = net("al"), y = net("yl"), vdd = net("vdd"), vss = net("vss"))
instance("XR", child("buf"), a = net("yl"), y = net("yr"), vdd = net("vdd"), vss = net("vss"))
