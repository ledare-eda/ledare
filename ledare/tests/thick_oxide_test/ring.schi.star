# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An NMOS of gf180mcuD's 6 V devices (`thick_oxide`) in a guard ring of
its substrate's taps (ring.stk)."""

ports([inp("g"), out("d"), ground("vss")])

nmos("M1", "thick_oxide", d = "d", g = "g", s = "vss", b = "vss", w = 1000, l = 700)
