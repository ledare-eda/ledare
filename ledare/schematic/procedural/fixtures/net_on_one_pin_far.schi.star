# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A net that is no port on one pin, more than two edits from every net of
the module: its error names no nearest net."""

ports([inp("a"), out("b")])
resistor("R1", "poly_high", a = "a", b = "b", body = "substrate", l = 2000)
