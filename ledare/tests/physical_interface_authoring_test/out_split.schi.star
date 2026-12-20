# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Cascaded dual-output stage whose `yl` net loads only `XL.y:left` locally while
forwarding both `left` and `right` under `all_of`, deriving `yl.can_leave_open = False`."""

ports([inp("al"), out("yl"), out("yr"), supply("vdd"), ground("vss")])

instance("XL", child("buf"), a = "al", y = "yl", vdd = "vdd", vss = "vss")
instance("XR", child("buf"), a = "yl", y = "yr", vdd = "vdd", vss = "vss")
