# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A net's name of the wrong form, on a connection."""

ports([inp("a"), out("b")])
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("b-1"), l = 2000)
