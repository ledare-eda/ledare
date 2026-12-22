# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A port that its word gives and no `ports` takes, which fails at its
word's call after the run."""

spare = inp("spare")
ports([inp("a"), out("b")])
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 2000)
