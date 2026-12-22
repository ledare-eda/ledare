# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two NMOS of gf180mcuD's 6 V devices (`thick_oxide`) in series through
`mid`, which nothing else joins (series.stk)."""

ports([inp("g1"), inp("g2"), out("d"), ground("vss")])

nmos("M1", "thick_oxide", d = net("d"), g = net("g1"), s = net("mid"), b = net("vss"), w = 1000, l = 700)
nmos("M2", "thick_oxide", d = net("mid"), g = net("g2"), s = net("vss"), b = net("vss"), w = 1000, l = 700)
