# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An NMOS of gf180mcuD's 6 V devices (`thick_oxide`) of two fingers whose
sources, at both its ends, are on its body (butted.stk)."""

ports([inp("g"), out("d"), ground("vss")])

nmos("M1", "thick_oxide", d = "d", g = "g", s = "vss", b = "vss", w = 2000, l = 700, fingers = 2)
