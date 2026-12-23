# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A port that no connection is on, and that doesn't say so."""

ports([inp("a"), out("b"), ground("vss")])
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 2000)
