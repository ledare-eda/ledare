# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two NMOS of gf180mcuD's 6 V devices (`thick_oxide`), 1 and 0.9 um wide,
their sources on vss: a stepped shared region (stepped.stk)."""

ports([inp("g1"), inp("g2"), out("d1"), out("d2"), ground("vss")])

nmos("M1", "thick_oxide", d = "d1", g = "g1", s = "vss", b = "vss", w = 1000, l = 700)
nmos("M2", "thick_oxide", d = "d2", g = "g2", s = "vss", b = "vss", w = 900, l = 700)
