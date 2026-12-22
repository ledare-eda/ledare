# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`ports` called a second time."""

ports([inp("a"), out("b")])
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 2000)
ports([inp("c")])
