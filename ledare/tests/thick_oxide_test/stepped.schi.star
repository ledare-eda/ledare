# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two NMOS of gf180mcuD's 6 V devices (`thick_oxide`), 1 and 0.9 um wide,
their sources on vss: a stepped shared region (stepped.stk)."""

ports([inp("g1"), inp("g2"), out("d1"), out("d2"), ground("vss")])

nmos("M1", "thick_oxide", d = net("d1"), g = net("g1"), s = net("vss"), b = net("vss"), w = 1000, l = 700)
nmos("M2", "thick_oxide", d = net("d2"), g = net("g2"), s = net("vss"), b = net("vss"), w = 900, l = 700)
