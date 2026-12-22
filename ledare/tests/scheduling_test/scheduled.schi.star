# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A small block for exercising shared populations, CPU budgets and
whole-target condition sharding: a poly resistor 10 um long, of its class's
least width, on gf180mcuD, whose models draw no mismatch of its poly resistor,
so that its spec's Monte Carlo samples spread by Ledare's estimate
(the PDK's estimates file). Its spec is scheduled.spec."""

ports([inout("a"), ground("b")])

resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 10000)
