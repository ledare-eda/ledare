# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A wide NMOS of gf180mcuD's 6 V devices (`thick_oxide`), MN1, and one of
its 3.3 V devices (`core`), MN2, in one frame with room for the foundry's
fill inside the band and beside it (fill_plain.stk)."""

ports([inp("a1"), inp("a2"), out("y1"), out("y2"), ground("vss")])

nmos("MN1", "thick_oxide", d = net("y1"), g = net("a1"), s = net("vss"), b = net("vss"), w = 400000, l = 700, fingers = 80)
nmos("MN2", "core", d = net("y2"), g = net("a2"), s = net("vss"), b = net("vss"), w = 800000, l = 280, fingers = 160)
