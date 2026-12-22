# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked two-frame comparator-style schematic placing two checked buffers."""

ports([inp("al"), inp("ar"), out("yl"), out("yr"), supply("vdd"), ground("vss")])

instance("XL", child("buf"), a = net("al"), y = net("yl"), vdd = net("vdd"), vss = net("vss"))
instance("XR", child("buf"), a = net("ar"), y = net("yr"), vdd = net("vdd"), vss = net("vss"))
