# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A syntax error."""

ports([inp("a"), out("b")]
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 2000)
