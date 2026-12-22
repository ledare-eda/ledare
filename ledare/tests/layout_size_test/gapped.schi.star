# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""measured.schi.star's transistor, drawn from gapped.stk, which pins the gap
between its tap's rail and its row where its parameters give one, for testing
that its spec check before layout builds and passes whether or not its layout
draws."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = 2 * p().l, l = p().l)
