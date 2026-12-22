# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A script that states no ports, which fails at the end of its text."""

resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("a"), l = 2000)
resistor("R2", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 2000)
