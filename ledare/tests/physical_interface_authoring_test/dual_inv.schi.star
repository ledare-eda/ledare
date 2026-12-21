# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked mirrored inverter pair schematic for nonrectangular symmetry tests."""

ports([inp("al"), inp("ar"), out("yl"), out("yr"), supply("vdd"), ground("vss")])

instance("XL", child("inv"), a = "al", y = "yl", vdd = "vdd", vss = "vss")
instance("XR", child("inv"), a = "ar", y = "yr", vdd = "vdd", vss = "vss")

intents([
    symmetric("XL", "XR"),
])
