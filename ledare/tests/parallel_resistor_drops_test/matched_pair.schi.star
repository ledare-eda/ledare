# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two poly_high resistors of one size in parallel from a to b, as a resistor
drawn in two halves, one group asking for the same drops: the symmetry test
reads each one's own card, which the layout's cells tell apart by the strip
that holds the card's point."""

ports([
    inout("a"),
    inout("b"),
    ground("vss"),
])

unit = dict(w = p().w, l = p().l)
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("vss"), **unit)
resistor("R2", "poly_high", a = net("a"), b = net("b"), body = net("vss"), **unit)

intents([wiring_drop_match([part("R1"), part("R2")])])
