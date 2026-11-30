# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A net's name of the wrong form, on a pin."""

ports([inp("a"), out("b")])
resistor("R1", "poly_high", a = "a", b = "b", body = "b-1", l = 2000)
