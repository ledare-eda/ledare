# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A net that is no port on one connection, more than two edits from every net of
the module: its error names no nearest net."""

ports([inp("a"), out("b")])
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("substrate"), l = 2000)
