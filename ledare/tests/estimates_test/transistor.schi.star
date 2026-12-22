# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A transistor on sky130A, whose sign-off checks hold Ledare's estimates of
what SkyWater doesn't publish, for the estimates' tests of a check's figures:
one NMOS, its source, drain and body on its substrate tap, so that its body is
on a ground port's net, as the well bias asks, and its substrate has a channel
and contacts, which the tap contacts hold. Its target declines the one and
gives its own figure for the other. Its layout is its stick diagram,
transistor.stk."""

ports([ground("b"), inp("g")])

nmos("M1", "core", d = net("b"), g = net("g"), s = net("b"), b = net("b"), w = p().w, l = p().l)
