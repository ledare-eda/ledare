# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layoutless 3-level parent chaining `buffer` (`XBUF`) into `inverter` (`XINV`)."""

ports([inp("a"), out("y"), supply("vdd"), ground("vss")])

instance("XBUF", child("buffer"), a = net("a"), y = net("n1"), vdd = net("vdd"), vss = net("vss"))
instance("XINV", child("inverter"), a = net("n1"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
