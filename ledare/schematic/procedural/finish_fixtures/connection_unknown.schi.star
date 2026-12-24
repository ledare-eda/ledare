# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A resistor with connections that resistors lack, which the host refuses."""

ports([inout("a"), inout("b"), ground("vss")])

resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("vss"), d = "b", c = "a", l = 4000)
