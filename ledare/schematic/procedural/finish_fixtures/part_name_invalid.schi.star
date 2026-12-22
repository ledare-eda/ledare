# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A part whose name is no SPICE name, which the host refuses."""

ports([inout("a"), inout("b"), ground("vss")])

resistor("R-1", "poly_high", a = net("a"), b = net("b"), body = net("vss"), l = 4000)
