# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layoutless 3-level parent chaining `buffer` (`XBUF`) into `inverter` (`XINV`)."""

ports([inp("a"), out("y"), supply("vdd"), ground("vss")])

instance("XBUF", child("buffer"), a = "a", y = "n1", vdd = "vdd", vss = "vss")
instance("XINV", child("inverter"), a = "n1", y = "y", vdd = "vdd", vss = "vss")
