# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A single poly_high resistor leaf cell, instantiated twice at different
lengths in its parent to put two unlike resistors in parallel on flat nets."""

ports([
    inout("a"),
    inout("b"),
    ground("vss"),
])

resistor("R", "poly_high", a = net("a"), b = net("b"), body = net("vss"), w = p().w, l = p().l)
