# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A part's name of the wrong form."""

ports([inp("a"), out("b")])
resistor("3a", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 2000)
