# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An NMOS of gf180mcuD's 6 V devices (`thick_oxide`), MN1, and one of its
3.3 V devices (`core`), MN2, each in a frame of its own with room for the
foundry's fill (fill_plain.stk)."""

ports([inp("a1"), inp("a2"), out("y1"), out("y2"), ground("vss")])

nmos("MN1", "thick_oxide", d = net("y1"), g = net("a1"), s = net("vss"), b = net("vss"), w = 200000, l = 700, fingers = 40)
nmos("MN2", "core", d = net("y2"), g = net("a2"), s = net("vss"), b = net("vss"), w = 400000, l = 280, fingers = 80)
