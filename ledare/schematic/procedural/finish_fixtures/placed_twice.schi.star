# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A resistor placed twice under one name, which the host refuses."""

ports([inout("a"), inout("b"), ground("vss")])

resistor("R1", "poly_high", a = "a", b = "b", body = "vss", l = 4000)
resistor("R1", "poly_high", a = "b", b = "a", body = "vss", l = 4000)
