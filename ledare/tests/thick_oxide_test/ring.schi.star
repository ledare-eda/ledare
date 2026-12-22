# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An NMOS of gf180mcuD's 6 V devices (`thick_oxide`) in a guard ring of
its substrate's taps, its source on sx, off its body (ring.stk)."""

ports([inp("g"), out("d"), inout("sx"), ground("vss")])

nmos("M1", "thick_oxide", d = net("d"), g = net("g"), s = net("sx"), b = net("vss"), w = 1000, l = 700)
