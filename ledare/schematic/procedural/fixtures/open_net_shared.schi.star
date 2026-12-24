# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A net left open that another connection is on, and one that is a port."""

ports([inp("a"), out("b"), ground("vss")])
resistor("R1", "poly_high", a = net("a"), b = net("spare"), body = net("vss"), l = 2000)
diode("D1", "ndiode", a = net("b"), c = no_connect("spare"), w = 500, l = 500)
diode("D2", "ndiode", a = net("b"), c = no_connect("vss"), w = 500, l = 500)
