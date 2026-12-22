# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block that places the resistor that gives its own figure in place of
Ledare's estimate of its mismatch (`resistor_overridden` in BUILD.bazel), whose
own Monte Carlo samples deal the resistor's units by Ledare's estimate all the
same: a parent's spec follows its own declines and overrides, never its
children's (proposals/done/estimates.md, decision 6). Its spec is the
resistor's, resistor.spec."""

ports([inout("a"), ground("b")])

instance("X1", child("resistor"), a = net("a"), b = net("b"))
