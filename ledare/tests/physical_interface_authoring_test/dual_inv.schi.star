# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked mirrored inverter pair schematic for nonrectangular symmetry tests."""

ports([inp("al"), inp("ar"), out("yl"), out("yr"), supply("vdd"), ground("vss")])

instance("XL", child("inv"), a = net("al"), y = net("yl"), vdd = net("vdd"), vss = net("vss"))
instance("XR", child("inv"), a = net("ar"), y = net("yr"), vdd = net("vdd"), vss = net("vss"))

intents([
    symmetric(part("XL"), part("XR")),
])
