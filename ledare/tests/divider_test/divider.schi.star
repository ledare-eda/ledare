# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two poly resistors in series, a from a to m and m to b, each 10 um long, of
its class's least width, on gf180mcuD, whose models draw no mismatch of its poly
resistors, so that Ledare's estimate (the PDK's estimates file) deals each its
own: a block of exactly two devices that vary, R1 and R2, for a look's
populations that say which devices draw mismatch
(ledare/tests/look_test:masked). Its spec is divider.spec."""

ports([inout("a"), inout("m"), ground("b")])

resistor("R1", "poly_high", a = net("a"), b = net("m"), body = net("b"), l = 10000)
resistor("R2", "poly_high", a = net("m"), b = net("b"), body = net("b"), l = 10000)
