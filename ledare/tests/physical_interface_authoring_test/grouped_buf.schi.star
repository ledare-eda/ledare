# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked two-stage buffer schematic grouping `a` and `y` in port group `io`."""

ports([
    port_group("io", [inp("a"), out("y")]),
    supply("vdd"),
    ground("vss"),
])

instance("X1", child("inv"), a = net("a"), y = net("mid"), vdd = net("vdd"), vss = net("vss"))
instance("X2", child("inv"), a = net("mid"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
