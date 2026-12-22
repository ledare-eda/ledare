# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A statistic of resistors alone, on gf180mcuD, whose models draw no mismatch
of its poly resistor: its samples spread by Ledare's estimate
(the PDK's estimates file), which its report names, where without
the estimate they wouldn't spread, and the statistic would be refused
(decisions/specs.md, "A statistic of samples that don't spread is refused").
Its spec, resistor.spec, holds the resistance's spread."""

ports([inout("a"), ground("b")])

# 10 um long, of its class's least width, as the conformance test's
# (ledare/pdk/conformance_test.py).
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 10000)
