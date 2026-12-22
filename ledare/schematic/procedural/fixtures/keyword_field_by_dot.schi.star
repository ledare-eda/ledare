# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A field named as a keyword of Starlark's, `load`, which `p().load` can't
read: it doesn't parse."""

ports([inp("a"), out("b"), ground("vss")])
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("vss"), l = 1000, multiplier = p().load)
