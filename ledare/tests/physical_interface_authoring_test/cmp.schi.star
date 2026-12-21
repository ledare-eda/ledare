# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked two-frame comparator-style schematic placing two checked buffers."""

ports([inp("al"), inp("ar"), out("yl"), out("yr"), supply("vdd"), ground("vss")])

instance("XL", child("buf"), a = "al", y = "yl", vdd = "vdd", vss = "vss")
instance("XR", child("buf"), a = "ar", y = "yr", vdd = "vdd", vss = "vss")
