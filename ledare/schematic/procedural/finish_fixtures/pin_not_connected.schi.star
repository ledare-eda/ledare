# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A resistor with a pin on no net and a pin left out, which the host refuses."""

ports([inout("a"), inout("b"), ground("vss")])

resistor("R1", "poly_high", a = net(""), b = net("b"), l = 4000)
