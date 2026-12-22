# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An argument of another wrong type: a str where a list is."""

ports([inp("a"), out("b")])
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 2000)
resistor("R2", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 2000)
intents([precise_match("R1, R2")])
