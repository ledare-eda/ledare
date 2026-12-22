# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A poly resistor 10 um long, of its class's least width, the block that
wrapped.bzl's macro makes from the public API alone. Its spec is
wrapped.spec."""

ports([inout("a"), ground("b")])

resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 10000)
