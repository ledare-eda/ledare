# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A resistor placed twice under one name, which the host refuses."""

ports([inout("a"), inout("b"), ground("vss")])

resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("vss"), l = 4000)
resistor("R1", "poly_high", a = net("b"), b = net("a"), body = net("vss"), l = 4000)
