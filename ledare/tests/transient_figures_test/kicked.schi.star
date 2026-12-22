# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A transistor on sky130A whose activity's bench drives its gate past the
supply, for the tests of a block's own figure for its transients: one NMOS, its
source, drain and body on its substrate tap, drawn from its stick diagram,
kicked.stk, as the estimates' tests' transistor is
(ledare/tests/estimates_test/transistor.stk), so that its gate is the one node
that the activity kicks past a rail."""

ports([ground("b"), inp("g")])

nmos("M1", "core", d = net("b"), g = net("g"), s = net("b"), b = net("b"), w = p().w, l = p().l)
